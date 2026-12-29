//! Deterministic 60 FPS simulation step function (zero floats, zero heap allocations).

use crate::combat::{
    finalize_throw_connect, populate_all_boxes, resolve_combat_collisions, resolve_pushboxes,
    trigger_throw_tech, update_auto_facing,
};
use crate::fixed::{apply_friction, jump_launch_velocity, vec2_add, vec2_clamp};
use crate::input::{
    buffered_newly_pressed, buttons_to_numpad, detect_double_tap_dash, is_parry_held,
    is_throw_pressed, resolve_cancel_target, resolve_requested_move,
    resolve_requested_move_with_air_gate,
};
use crate::moves::{
    AirMoveBehavior, FighterMoveset, InputMotion, MoveCategory, MoveDef, NO_MOVE_INDEX,
    default_moveset,
};
use crate::projectile::step_projectiles;
use crate::state::{
    AIR_SPECIAL_LANDING_CONNECT_FRAMES, AIR_SPECIAL_LANDING_WHIFF_FRAMES,
    AIR_SPECIAL_MIN_HEIGHT_FIXED, BACK_DASH_FRAMES, DIVE_EX_SPEED_FIXED, DIVE_SPEED_FIXED,
    FORWARD_DASH_FRAMES, GRAVITY_FIXED, GROUND_FRICTION_FIXED, GameState, JUMP_LANDING_FRAMES,
    JUMP_SQUAT_FRAMES, STAGE_HALF_WIDTH_FIXED, SUPER_FREEZE_CRITICAL_RITE_FRAMES,
    SUPER_FREEZE_L1_FRAMES, SUPER_FREEZE_L2_FRAMES, SUPER_FREEZE_L3_FRAMES,
    SUPER_FREEZE_SEVERITY_CRITICAL, SUPER_FREEZE_SEVERITY_L1, SUPER_FREEZE_SEVERITY_L2,
    SUPER_FREEZE_SEVERITY_L3, SURGE_DASH_FRAMES, SuperFreezeCameraHook, SuperFreezeTier,
    THROW_INVULN_GRACE_FRAMES, sim_action,
};
use exoshell_contracts::{
    CameraImpulse, FIXED_ONE, FacingDirection, FrameSnapshot, INPUT_BUFFER_FRAMES, InputPacket,
    KINETIC_GUARD_BASE_DRAIN_PER_FRAME, MAX_FIGHTERS, MELTDOWN_DURATION_FRAMES,
    OVERCLOCK_CELL_MILLI, OVERCLOCK_MAX_MILLICELLS, SfxCueId, SfxEvent, Vec2Fixed, VfxEffectId,
    VfxEvent, input_bits, universal_action,
};

/// Advance `state` by exactly one 60 FPS deterministic tick given `[P1, P2]` inputs,
/// using the built-in static roster matched to `state.fighters[i].fighter_id`.
pub fn step(state: &mut GameState, raw_inputs: [InputPacket; MAX_FIGHTERS]) -> FrameSnapshot {
    let m0 = default_moveset(state.fighters[0].fighter_id);
    let m1 = default_moveset(state.fighters[1].fighter_id);
    step_with_movesets(state, raw_inputs, [m0, m1])
}

/// Advance `state` by exactly one 60 FPS deterministic tick given `[P1, P2]` inputs
/// and explicit caller-loaded `FighterMoveset` references (strictly zero heap allocations).
pub fn step_with_movesets(
    state: &mut GameState,
    raw_inputs: [InputPacket; MAX_FIGHTERS],
    movesets: [&FighterMoveset; MAX_FIGHTERS],
) -> FrameSnapshot {
    // Reset per-tick event buffers without any heap activity.
    state.vfx_event_count = 0;
    state.sfx_event_count = 0;
    state.camera_impulse_count = 0;

    // Advance L1-L3 super-freeze camera hook countdown before stepping fighters.
    state.super_freeze.just_triggered = 0;
    if state.super_freeze.remaining_freeze_frames > 0 {
        state.super_freeze.remaining_freeze_frames -= 1;
        if state.super_freeze.remaining_freeze_frames == 0 {
            state.super_freeze = SuperFreezeCameraHook::INACTIVE;
        }
    }

    state.frame_number = state.frame_number.saturating_add(1);
    if state.frame_number == 1 {
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::RoundAnnounce as u16,
            intensity_bps: 8_500,
            location: Vec2Fixed::ZERO,
        });
    }

    if state.round_timer_frames > 0 {
        state.round_timer_frames -= 1;
    }

    // Record SOCD-cleaned inputs into the fixed 4-frame input buffer ring and 24f dir history.
    let cursor = state.input_cursor as usize;
    let mut cleaned = [0u16; MAX_FIGHTERS];
    let mut fresh_now = [0u16; MAX_FIGHTERS];
    for i in 0..MAX_FIGHTERS {
        let mut pkt = raw_inputs[i];
        pkt.frame_number = state.frame_number;
        pkt.player_index = i as u8;
        pkt.buttons = InputPacket::clean_socd(pkt.buttons);
        state.input_buffer[i][cursor] = pkt;
        cleaned[i] = pkt.buttons;
        fresh_now[i] = pkt.buttons & !state.fighters[i].prev_buttons;
        let dir = buttons_to_numpad(pkt.buttons, state.fighters[i].facing);
        state.fighters[i].push_direction(dir);
    }
    state.input_cursor = ((cursor + 1) % INPUT_BUFFER_FRAMES) as u8;

    // Resolve active 9-frame Throw Tech windows before normal fighter stepping.
    resolve_throw_tech_windows(state, cleaned, fresh_now);

    // Step each fighter deterministically.
    for i in 0..MAX_FIGHTERS {
        step_fighter(state, i, movesets[i], cleaned[i], fresh_now[i]);
    }

    // Apply grounded pushback with corner pushback transfer.
    apply_pushback_and_friction(state);

    // Resolve pushbox overlap and grounded auto-facing.
    resolve_pushboxes(state, movesets);
    update_auto_facing(state);

    // Populate active hitboxes, hurtboxes, and pushboxes from current move keyframes.
    let local_hits = populate_all_boxes(state, movesets);

    // Resolve hitbox-vs-hurtbox collisions, guard, deflect, armor, throws, and combos.
    resolve_combat_collisions(state, movesets, &local_hits, cleaned);

    // Spawn & step fixed-capacity POD projectiles, ground fire hazards, scanlines, and traps.
    step_projectiles(state, movesets, cleaned);

    // Refresh final boxes & compute Training Mode Frame Advantage telemetry.
    let _ = populate_all_boxes(state, movesets);
    update_frame_advantage(state, movesets);

    // Save previous buttons for next-frame edge detection.
    for (i, &btn) in cleaned.iter().enumerate() {
        state.fighters[i].prev_buttons = btn;
    }

    // Compute rolling FNV-1a checksum over the new post-tick state.
    state.checksum = state.compute_checksum();
    state.to_snapshot()
}

fn resolve_throw_tech_windows(
    state: &mut GameState,
    cleaned: [u16; MAX_FIGHTERS],
    fresh_now: [u16; MAX_FIGHTERS],
) {
    for def_idx in 0..MAX_FIGHTERS {
        if state.fighters[def_idx].throw_tech_timer == 0 {
            continue;
        }
        let atk_idx = 1 - def_idx;
        if is_throw_pressed(cleaned[def_idx], fresh_now[def_idx]) {
            let contact = state.fighters[def_idx].position;
            trigger_throw_tech(state, contact);
            return;
        }
        state.fighters[def_idx].throw_tech_timer -= 1;
        state.fighters[def_idx].action_frame =
            state.fighters[def_idx].action_frame.saturating_add(1);
        if state.fighters[atk_idx].throw_hold_timer > 0 {
            state.fighters[atk_idx].throw_hold_timer -= 1;
            state.fighters[atk_idx].action_frame =
                state.fighters[atk_idx].action_frame.saturating_add(1);
        }
        if state.fighters[def_idx].throw_tech_timer == 0 {
            finalize_throw_connect(state, atk_idx, def_idx);
            return;
        }
    }
}

fn step_fighter(
    state: &mut GameState,
    idx: usize,
    moveset: &FighterMoveset,
    buttons: u16,
    fresh_now: u16,
) {
    // 1. Active hit-stop freeze pauses fighter progression while inputs remain buffered.
    if state.fighters[idx].hitstop_remaining > 0 {
        state.fighters[idx].hitstop_remaining -= 1;
        return;
    }

    // 2. Skip normal stepping while locked in active throw hold/thrown grapple.
    if state.fighters[idx].action_id == sim_action::THROW_HOLD
        || state.fighters[idx].action_id == sim_action::THROWN
    {
        return;
    }
    if state.fighters[idx].action_id == sim_action::KO {
        step_airborne_stun_gravity(state, idx);
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
        return;
    }

    // 3. Decrement throw invulnerability timer.
    if state.fighters[idx].throw_invuln_frames > 0 {
        state.fighters[idx].throw_invuln_frames -= 1;
    }

    // 4. Tick Thermal Meltdown recovery countdown (10s = 600 frames) or regen cooldown.
    if state.fighters[idx].in_meltdown != 0 {
        if state.fighters[idx].meltdown_timer > 0 {
            state.fighters[idx].meltdown_timer -= 1;
        }
        if state.fighters[idx].meltdown_timer == 0 {
            state.fighters[idx].in_meltdown = 0;
            state.fighters[idx].overclock_millicells = OVERCLOCK_MAX_MILLICELLS;
        }
    } else if state.fighters[idx].overclock_regen_cooldown > 0 {
        state.fighters[idx].overclock_regen_cooldown -= 1;
    }

    // 5. Handle Hitstun / Blockstun / Knockdown / System Lockout / Throw Tech recoil.
    if state.fighters[idx].stun_remaining > 0 {
        state.fighters[idx].stun_remaining -= 1;
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
        step_airborne_stun_gravity(state, idx);
        if state.fighters[idx].stun_remaining == 0 {
            let prev_action = state.fighters[idx].action_id;
            // Leaving stun -> reset opponent's combo counter & grant wakeup/post-stun throw invuln.
            state.fighters[idx].combo_hits_taken = 0;
            state.fighters[1 - idx].combo_count = 0;
            if matches!(
                prev_action,
                universal_action::KNOCKDOWN
                    | universal_action::BLOCK_HIGH
                    | universal_action::BLOCK_LOW
                    | universal_action::HITSTUN
            ) {
                state.fighters[idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
            }
            if prev_action == universal_action::SYSTEM_LOCKOUT {
                // Recovering from 82f System Lockout clears Meltdown and restores Overclock Core.
                state.fighters[idx].in_meltdown = 0;
                state.fighters[idx].meltdown_timer = 0;
                state.fighters[idx].overclock_millicells = OVERCLOCK_MAX_MILLICELLS;
            }
            state.fighters[idx].action_id = if state.fighters[idx].position.y > 0 {
                universal_action::JUMP_NEUTRAL
            } else {
                universal_action::IDLE
            };
            state.fighters[idx].action_frame = 1;
        }
        return;
    }

    // 6. Compute buffered button presses from the 4-frame input buffer window.
    let (buffered_fresh, newest_buf_frame) = buffered_newly_pressed(
        &state.input_buffer[idx],
        state.frame_number,
        state.fighters[idx].consumed_buffer_frame,
    );
    let effective_fresh = fresh_now | buffered_fresh;

    // 7. Handle active Jump Squat (pre-jump frames 1..=4).
    if state.fighters[idx].prejump_frames > 0 {
        state.fighters[idx].prejump_frames -= 1;
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
        if state.fighters[idx].prejump_frames == 0 {
            // Frame 4 complete -> next frame launches into the air!
            // Store takeoff velocity now; position integrates on next tick (tick 5).
            let launch_vy = jump_launch_velocity(
                state.fighters[idx].jump_arc_frames,
                GRAVITY_FIXED,
                JUMP_SQUAT_FRAMES,
                JUMP_LANDING_FRAMES,
            );
            let facing_right = state.fighters[idx].facing == FacingDirection::FacingRight;
            let vx = match state.fighters[idx].action_id {
                universal_action::JUMP_FORWARD => {
                    let s = state.fighters[idx].forward_walk_speed.saturating_mul(5) / 4;
                    if facing_right { s } else { -s }
                }
                universal_action::JUMP_BACK => {
                    let s = state.fighters[idx].back_walk_speed.saturating_mul(5) / 4;
                    if facing_right { -s } else { s }
                }
                _ => 0,
            };
            state.fighters[idx].velocity = Vec2Fixed::from_raw(vx, launch_vy);
        }
        return;
    }

    // 8. Handle Landing Recovery (3 frames grounded).
    if state.fighters[idx].landing_frames > 0 {
        state.fighters[idx].landing_frames -= 1;
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        if state.fighters[idx].landing_frames == 0 {
            state.fighters[idx].air_special_used = 0;
            state.fighters[idx].action_id = universal_action::IDLE;
            state.fighters[idx].action_frame = 1;
        }
        return;
    }

    // 9. Handle Active Move Execution (and Cancel Windows / Surge Dash Cancel).
    if state.fighters[idx].current_move_index != NO_MOVE_INDEX {
        let cur_idx = state.fighters[idx].current_move_index;
        if let Some(cur_mv) = moveset.get_move(cur_idx).copied() {
            let grounded = state.fighters[idx].position.y <= 0;
            let can_air_special = state.fighters[idx].air_special_used == 0
                && state.fighters[idx].position.y >= AIR_SPECIAL_MIN_HEIGHT_FIXED;

            // Check Surge Dash Cancel (3 cells) on hit/block of a normal move.
            let dash_cancel_req = (effective_fresh & input_bits::MACRO_DASH) != 0
                || detect_double_tap_dash(
                    &state.fighters[idx].dir_history,
                    state.fighters[idx].dir_cursor,
                    6,
                );
            if grounded
                && dash_cancel_req
                && state.fighters[idx].in_meltdown == 0
                && cur_mv.can_surge_dash_cancel(
                    state.fighters[idx].action_frame,
                    state.fighters[idx].move_hit_state,
                )
            {
                state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
                start_surge_dash(state, idx, 3 * OVERCLOCK_CELL_MILLI);
                return;
            }

            // Check Move-to-Move Cancel Windows (normal -> special/super, air normal -> air special,
            // or multi-stage rekkas sharing an input motion).
            let cancel_req = resolve_cancel_target(
                moveset,
                &cur_mv,
                state.fighters[idx].action_frame,
                state.fighters[idx].move_hit_state,
                &state.fighters[idx].dir_history,
                state.fighters[idx].dir_cursor,
                buttons,
                effective_fresh,
                grounded,
                state.fighters[idx].in_meltdown != 0,
                state.fighters[idx].override_millistocks,
                can_air_special,
            )
            .or_else(|| {
                let req = resolve_requested_move_with_air_gate(
                    moveset,
                    &state.fighters[idx].dir_history,
                    state.fighters[idx].dir_cursor,
                    buttons,
                    effective_fresh,
                    grounded,
                    state.fighters[idx].in_meltdown != 0,
                    state.fighters[idx].override_millistocks,
                    can_air_special,
                )?;
                if cur_mv.can_cancel_into(
                    state.fighters[idx].action_frame,
                    state.fighters[idx].move_hit_state,
                    req,
                ) {
                    Some(req)
                } else {
                    None
                }
            });

            if let Some(req_idx) = cancel_req {
                state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
                if start_move(state, idx, moveset, req_idx) {
                    if !grounded && let Some(next_mv) = moveset.get_move(req_idx).copied() {
                        step_airborne_move(state, idx, &next_mv);
                    }
                    return;
                }
            }

            // Advance move frame; apply forward momentum during active frames.
            state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
            if grounded {
                if cur_mv.forward_velocity != 0
                    && state.fighters[idx].action_frame
                        <= (cur_mv.startup_frames + cur_mv.active_frames) as u32
                {
                    let vx = if state.fighters[idx].facing == FacingDirection::FacingRight {
                        cur_mv.forward_velocity
                    } else {
                        -cur_mv.forward_velocity
                    };
                    state.fighters[idx].velocity = Vec2Fixed::from_raw(vx, 0);
                } else {
                    state.fighters[idx].velocity = Vec2Fixed::ZERO;
                }
                integrate_position(state, idx);
            } else {
                // Airborne move follows its air momentum/gravity rule and lands cleanly on touchdown.
                step_airborne_move(state, idx, &cur_mv);
                if state.fighters[idx].position.y == 0 {
                    state.fighters[idx].current_move_index = NO_MOVE_INDEX;
                    state.fighters[idx].armor_remaining = 0;
                    state.fighters[idx].move_hit_state = 0;
                    state.fighters[idx].move_spawned_projectile = 0;
                    return;
                }
            }

            if state.fighters[idx].action_frame > cur_mv.total_frames as u32 {
                state.fighters[idx].current_move_index = NO_MOVE_INDEX;
                state.fighters[idx].armor_remaining = 0;
                state.fighters[idx].move_hit_state = 0;
                state.fighters[idx].move_spawned_projectile = 0;
                state.fighters[idx].surge_dash_buff = 0;
                if state.fighters[idx].position.y <= 0 {
                    state.fighters[idx].air_special_used = 0;
                    state.fighters[idx].action_id = universal_action::IDLE;
                    state.fighters[idx].action_frame = 1;
                    state.fighters[idx].velocity = Vec2Fixed::ZERO;
                } else {
                    state.fighters[idx].action_id = universal_action::JUMP_NEUTRAL;
                }
            }
            return;
        } else {
            state.fighters[idx].current_move_index = NO_MOVE_INDEX;
        }
    }

    // 10. Handle Active Dash (Forward Dash, Backdash, or Surge Dash).
    if state.fighters[idx].dash_timer > 0 {
        // Surge Dash allows early cancel into a grounded normal after frame 6 (with +4 advantage buff!).
        if state.fighters[idx].dash_kind == 3
            && state.fighters[idx].action_frame >= 6
            && let Some(req_idx) = resolve_requested_move(
                moveset,
                &state.fighters[idx].dir_history,
                state.fighters[idx].dir_cursor,
                buttons,
                effective_fresh,
                true,
                state.fighters[idx].in_meltdown != 0,
                state.fighters[idx].override_millistocks,
            )
        {
            state.fighters[idx].dash_timer = 0;
            state.fighters[idx].dash_kind = 0;
            state.fighters[idx].surge_dash_buff = 1;
            state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
            if start_move(state, idx, moveset, req_idx) {
                return;
            }
        }

        state.fighters[idx].dash_timer -= 1;
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
        integrate_position(state, idx);
        // Apply light deceleration on final frames of dash.
        if state.fighters[idx].dash_timer < 4 {
            state.fighters[idx].velocity.x =
                apply_friction(state.fighters[idx].velocity.x, GROUND_FRICTION_FIXED);
        }
        if state.fighters[idx].dash_timer == 0 {
            state.fighters[idx].dash_kind = 0;
            state.fighters[idx].surge_dash_buff = 0;
            state.fighters[idx].velocity = Vec2Fixed::ZERO;
            state.fighters[idx].action_id = universal_action::IDLE;
            state.fighters[idx].action_frame = 1;
        }
        return;
    }

    // 11. Airborne Physics, Air Normals & Air Specials.
    let grounded = state.fighters[idx].position.y <= 0 && state.fighters[idx].velocity.y == 0;
    if !grounded {
        let can_air_special = state.fighters[idx].air_special_used == 0
            && state.fighters[idx].position.y >= AIR_SPECIAL_MIN_HEIGHT_FIXED;
        // Allow initiating an air normal or air special while airborne.
        if let Some(req_idx) = resolve_requested_move_with_air_gate(
            moveset,
            &state.fighters[idx].dir_history,
            state.fighters[idx].dir_cursor,
            buttons,
            effective_fresh,
            false,
            state.fighters[idx].in_meltdown != 0,
            state.fighters[idx].override_millistocks,
            can_air_special,
        ) {
            state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
            if start_move(state, idx, moveset, req_idx) {
                if let Some(started_mv) = moveset.get_move(req_idx).copied() {
                    step_airborne_move(state, idx, &started_mv);
                }
                return;
            }
        }
        step_airborne_arc(state, idx);
        return;
    }

    // Grounded neutral resets once-per-jump air special flag.
    state.fighters[idx].air_special_used = 0;

    // 12. Grounded Actionable State: Check Overclock Macros, Attacks, Dashes, Jumps, and Walk/Crouch.
    let facing_right = state.fighters[idx].facing == FacingDirection::FacingRight;
    let holding_parry = is_parry_held(buttons);
    let pressing_surge_dash = (effective_fresh & input_bits::MACRO_DASH) != 0;

    // 12a. Kinetic Guard (Hold MP + MK or MACRO_PARRY)
    if holding_parry && state.fighters[idx].in_meltdown == 0 {
        let was_parrying = state.fighters[idx].action_id == universal_action::KINETIC_GUARD;
        // Surge Dash out of Kinetic Guard via 66 or MACRO_DASH (1 cell).
        if was_parrying
            && (pressing_surge_dash
                || detect_double_tap_dash(
                    &state.fighters[idx].dir_history,
                    state.fighters[idx].dir_cursor,
                    6,
                ))
        {
            state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
            start_surge_dash(state, idx, OVERCLOCK_CELL_MILLI);
            return;
        }
        // Exact 0.5 cells/sec = 500 milli-cells per 60 frames:
        // 8 milli-cells/frame + 1 extra milli-cell every 3rd Kinetic Guard frame.
        let extra = u16::from(state.fighters[idx].kinetic_guard_subtick == 2);
        let drain = KINETIC_GUARD_BASE_DRAIN_PER_FRAME + extra;
        state.fighters[idx].kinetic_guard_subtick =
            (state.fighters[idx].kinetic_guard_subtick + 1) % 3;
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        set_action(&mut state.fighters[idx], universal_action::KINETIC_GUARD);
        if !was_parrying {
            let loc = state.fighters[idx].position;
            let mirror = u8::from(!facing_right);
            state.push_vfx(VfxEvent {
                effect_id: VfxEffectId::KineticGuardBarrier as u16,
                severity: 4_000,
                location: loc,
                mirror,
                reserved: [0; 3],
            });
            state.push_sfx(SfxEvent {
                sound_cue_id: SfxCueId::KineticGuardHum as u16,
                intensity_bps: 6_000,
                location: loc,
            });
        }
        let meltdown = spend_overclock(&mut state.fighters[idx], drain);
        if meltdown {
            emit_meltdown_events(state, idx);
        }
        return;
    }

    // 12b. Raw Surge Dash (MACRO_DASH, 1 cell = 1000 milli-cells)
    if pressing_surge_dash && state.fighters[idx].in_meltdown == 0 {
        state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
        start_surge_dash(state, idx, OVERCLOCK_CELL_MILLI);
        return;
    }

    // 12c. Combat Moves (Supers -> Command Grab -> DP -> QCF/QCB -> Breach -> Throw -> Normals)
    if let Some(req_idx) = resolve_requested_move(
        moveset,
        &state.fighters[idx].dir_history,
        state.fighters[idx].dir_cursor,
        buttons,
        effective_fresh,
        true,
        state.fighters[idx].in_meltdown != 0,
        state.fighters[idx].override_millistocks,
    ) {
        state.fighters[idx].consumed_buffer_frame = newest_buf_frame;
        if start_move(state, idx, moveset, req_idx) {
            return;
        }
    }

    // 12d. Standard Double-Tap Forward Dash (66) / Backdash (44)
    if detect_double_tap_dash(
        &state.fighters[idx].dir_history,
        state.fighters[idx].dir_cursor,
        6,
    ) {
        let speed = state.fighters[idx].forward_walk_speed.saturating_mul(2);
        state.fighters[idx].velocity =
            Vec2Fixed::from_raw(if facing_right { speed } else { -speed }, 0);
        state.fighters[idx].dash_timer = FORWARD_DASH_FRAMES;
        state.fighters[idx].dash_kind = 1;
        state.fighters[idx].action_id = sim_action::DASH_FORWARD;
        state.fighters[idx].action_frame = 1;
        integrate_position(state, idx);
        return;
    }
    if detect_double_tap_dash(
        &state.fighters[idx].dir_history,
        state.fighters[idx].dir_cursor,
        4,
    ) {
        let speed = state.fighters[idx].back_walk_speed.saturating_mul(2);
        state.fighters[idx].velocity =
            Vec2Fixed::from_raw(if facing_right { -speed } else { speed }, 0);
        state.fighters[idx].dash_timer = BACK_DASH_FRAMES;
        state.fighters[idx].dash_kind = 2;
        state.fighters[idx].throw_invuln_frames = 8;
        state.fighters[idx].action_id = sim_action::DASH_BACK;
        state.fighters[idx].action_frame = 1;
        integrate_position(state, idx);
        return;
    }

    // 12e. Jump Initiation (4f Jump Squat -> 37..38f Airborne -> 3f Landing = 44..45f exact)
    if (buttons & input_bits::UP) != 0 {
        let jump_act = if (buttons & input_bits::RIGHT) != 0 {
            if facing_right {
                universal_action::JUMP_FORWARD
            } else {
                universal_action::JUMP_BACK
            }
        } else if (buttons & input_bits::LEFT) != 0 {
            if facing_right {
                universal_action::JUMP_BACK
            } else {
                universal_action::JUMP_FORWARD
            }
        } else {
            universal_action::JUMP_NEUTRAL
        };
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        state.fighters[idx].action_id = jump_act;
        state.fighters[idx].action_frame = 1;
        state.fighters[idx].prejump_frames = (JUMP_SQUAT_FRAMES - 1) as u8;
        return;
    }

    // 12f. Crouch / Walk Forward / Walk Backward / Idle
    if (buttons & input_bits::DOWN) != 0 {
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        set_action(&mut state.fighters[idx], universal_action::CROUCH);
    } else if (buttons & input_bits::RIGHT) != 0 {
        let speed = if facing_right {
            state.fighters[idx].forward_walk_speed
        } else {
            state.fighters[idx].back_walk_speed
        };
        state.fighters[idx].velocity = Vec2Fixed::from_raw(speed, 0);
        let act = if facing_right {
            universal_action::WALK_FORWARD
        } else {
            universal_action::WALK_BACK
        };
        set_action(&mut state.fighters[idx], act);
        tick_footstep_sfx(state, idx);
    } else if (buttons & input_bits::LEFT) != 0 {
        let speed = if facing_right {
            state.fighters[idx].back_walk_speed
        } else {
            state.fighters[idx].forward_walk_speed
        };
        state.fighters[idx].velocity = Vec2Fixed::from_raw(-speed, 0);
        let act = if facing_right {
            universal_action::WALK_BACK
        } else {
            universal_action::WALK_FORWARD
        };
        set_action(&mut state.fighters[idx], act);
        tick_footstep_sfx(state, idx);
    } else {
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        set_action(&mut state.fighters[idx], universal_action::IDLE);
    }

    integrate_position(state, idx);

    // Gentle passive Overclock regeneration only in neutral idle / forward walk after cooldown.
    if state.fighters[idx].in_meltdown == 0
        && state.fighters[idx].overclock_regen_cooldown == 0
        && state.fighters[idx].overclock_millicells < OVERCLOCK_MAX_MILLICELLS
        && matches!(
            state.fighters[idx].action_id,
            universal_action::IDLE | universal_action::WALK_FORWARD
        )
    {
        state.fighters[idx].overclock_millicells = state.fighters[idx]
            .overclock_millicells
            .saturating_add(3)
            .min(OVERCLOCK_MAX_MILLICELLS);
    }
}

fn start_move(state: &mut GameState, idx: usize, moveset: &FighterMoveset, move_idx: u8) -> bool {
    let Some(mv) = moveset.get_move(move_idx).copied() else {
        return false;
    };

    // Enforce once-per-jump and minimum altitude rules for air specials.
    if mv.is_air_special()
        && (state.fighters[idx].air_special_used != 0
            || state.fighters[idx].position.y < AIR_SPECIAL_MIN_HEIGHT_FIXED)
    {
        return false;
    }

    // Check resource gating before committing to move.
    if mv.overclock_cost_millicells > 0 && state.fighters[idx].in_meltdown != 0 {
        return false;
    }
    if mv.override_cost_millistocks > state.fighters[idx].override_millistocks {
        return false;
    }

    // Spend Override super stocks.
    if mv.override_cost_millistocks > 0 {
        state.fighters[idx].override_millistocks = state.fighters[idx]
            .override_millistocks
            .saturating_sub(mv.override_cost_millistocks);
    }

    // Spend Overclock milli-cells (may trigger Thermal Meltdown).
    let mut triggered_meltdown = false;
    if mv.overclock_cost_millicells > 0 {
        triggered_meltdown =
            spend_overclock(&mut state.fighters[idx], mv.overclock_cost_millicells);
    }

    // Commit fighter to move.
    state.fighters[idx].current_move_index = move_idx;
    state.fighters[idx].action_id = match mv.input_motion {
        InputMotion::BreachImpact => universal_action::BREACH_IMPACT,
        InputMotion::Throw => universal_action::THROW_STARTUP,
        _ => mv.numeric_id,
    };
    state.fighters[idx].action_frame = 1;
    state.fighters[idx].armor_remaining = mv.armor_hits;
    state.fighters[idx].move_hit_state = 0;
    state.fighters[idx].move_spawned_projectile = 0;
    if mv.is_air_special() {
        state.fighters[idx].air_special_used = 1;
    }
    if state.fighters[idx].position.y <= 0 {
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
    } else if matches!(
        mv.air_behavior,
        AirMoveBehavior::MomentumHalt | AirMoveBehavior::DiveDescent
    ) {
        // Halt airborne momentum immediately on startup frame 1 (Vector Drop hover / Synapse Shredder windup).
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
    }

    let loc = state.fighters[idx].position;
    let mirror = u8::from(state.fighters[idx].facing == FacingDirection::FacingLeft);

    // Emit startup cues (Breach Impact charge, EX flash, Super freeze camera hook, or Attack whoosh).
    if mv.input_motion == InputMotion::BreachImpact {
        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::BreachImpactArc as u16,
            severity: 8_000,
            location: loc,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::BreachImpactCharge as u16,
            intensity_bps: 8_500,
            location: loc,
        });
    } else if matches!(
        mv.category,
        MoveCategory::SuperL1 | MoveCategory::SuperL2 | MoveCategory::SuperL3
    ) {
        let is_critical_flatline = mv.category == MoveCategory::SuperL3
            && state.fighters[idx].hp.saturating_mul(4) <= state.fighters[idx].max_hp;
        let (tier, sfx, freeze, severity, trauma, dir_scale_num) = match mv.category {
            MoveCategory::SuperL1 => (
                SuperFreezeTier::Level1Redline,
                SfxCueId::SuperActivateL1,
                SUPER_FREEZE_L1_FRAMES,
                SUPER_FREEZE_SEVERITY_L1,
                5_500u16,
                2i32,
            ),
            MoveCategory::SuperL2 => (
                SuperFreezeTier::Level2Augment,
                SfxCueId::SuperActivateL2,
                SUPER_FREEZE_L2_FRAMES,
                SUPER_FREEZE_SEVERITY_L2,
                7_000u16,
                3i32,
            ),
            _ if is_critical_flatline => (
                SuperFreezeTier::Level3CriticalFlatline,
                SfxCueId::SuperActivateL3,
                SUPER_FREEZE_CRITICAL_RITE_FRAMES,
                SUPER_FREEZE_SEVERITY_CRITICAL,
                10_000u16,
                4i32,
            ),
            _ => (
                SuperFreezeTier::Level3Flatline,
                SfxCueId::SuperActivateL3,
                SUPER_FREEZE_L3_FRAMES,
                SUPER_FREEZE_SEVERITY_L3,
                9_000u16,
                4i32,
            ),
        };
        let focus_point = Vec2Fixed::from_raw(loc.x, loc.y.saturating_add(85_197));
        let facing_sign: i32 = match state.fighters[idx].facing {
            FacingDirection::FacingRight => 1,
            FacingDirection::FacingLeft => -1,
        };

        state.fighters[idx].hitstop_remaining = freeze;
        state.fighters[1 - idx].hitstop_remaining = freeze;
        state.super_freeze = SuperFreezeCameraHook {
            tier,
            caster_slot: idx as u8,
            is_critical_flatline: u8::from(is_critical_flatline),
            just_triggered: 1,
            caster_fighter_id: state.fighters[idx].fighter_id,
            move_action_id: state.fighters[idx].action_id,
            total_freeze_frames: freeze,
            remaining_freeze_frames: freeze,
            zoom_bps: tier.zoom_bps(),
            dramatic_angle_bps: tier.dramatic_angle_bps(),
            focus_point,
            caster_facing: state.fighters[idx].facing,
            reserved: [0; 3],
        };

        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::SuperFreezeFlare as u16,
            severity,
            location: focus_point,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: sfx as u16,
            intensity_bps: 10_000,
            location: focus_point,
        });
        state.push_camera_impulse(CameraImpulse {
            trauma_bps: trauma,
            decay_frames: freeze,
            direction: Vec2Fixed::from_raw(
                facing_sign.saturating_mul((FIXED_ONE / 4).saturating_mul(dir_scale_num)),
                (FIXED_ONE / 4).saturating_mul(dir_scale_num),
            ),
        });
    } else if mv.category == MoveCategory::OverclockSpecial {
        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::OverclockFlash as u16,
            severity: 7_500,
            location: loc,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::WhooshHeavy as u16,
            intensity_bps: 8_000,
            location: loc,
        });
    } else {
        let whoosh = if mv.damage >= 850 {
            SfxCueId::WhooshHeavy
        } else if mv.damage >= 550 {
            SfxCueId::WhooshMedium
        } else {
            SfxCueId::WhooshLight
        };
        state.push_sfx(SfxEvent {
            sound_cue_id: whoosh as u16,
            intensity_bps: 5_500,
            location: loc,
        });
    }

    if triggered_meltdown {
        emit_meltdown_events(state, idx);
    }

    true
}

fn start_surge_dash(state: &mut GameState, idx: usize, cost_millicells: u16) {
    let facing_right = state.fighters[idx].facing == FacingDirection::FacingRight;
    let dash_speed = state.fighters[idx].forward_walk_speed.saturating_mul(2)
        + state.fighters[idx].forward_walk_speed / 2;
    state.fighters[idx].velocity = Vec2Fixed::from_raw(
        if facing_right {
            dash_speed
        } else {
            -dash_speed
        },
        0,
    );
    state.fighters[idx].current_move_index = NO_MOVE_INDEX;
    state.fighters[idx].armor_remaining = 0;
    state.fighters[idx].move_hit_state = 0;
    state.fighters[idx].dash_timer = SURGE_DASH_FRAMES;
    state.fighters[idx].dash_kind = 3;
    state.fighters[idx].surge_dash_buff = 1;
    state.fighters[idx].action_id = universal_action::SURGE_DASH;
    state.fighters[idx].action_frame = 1;

    let triggered_meltdown = spend_overclock(&mut state.fighters[idx], cost_millicells);
    integrate_position(state, idx);

    let loc = state.fighters[idx].position;
    let mirror = u8::from(!facing_right);
    state.push_vfx(VfxEvent {
        effect_id: VfxEffectId::OverclockFlash as u16,
        severity: 6_500,
        location: loc,
        mirror,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::SurgeDashBurst as u16,
        intensity_bps: 7_500,
        location: loc,
    });
    if triggered_meltdown {
        emit_meltdown_events(state, idx);
    }
}

/// Advance an active airborne move according to its `AirMoveBehavior` momentum rule
/// (StandardArc, 45-degree DiveDescent, or startup+active MomentumHalt).
fn step_airborne_move(state: &mut GameState, idx: usize, mv: &MoveDef) {
    let af = state.fighters[idx].action_frame;
    let landing_rec = if mv.is_air_special() {
        if state.fighters[idx].move_hit_state != 0 {
            AIR_SPECIAL_LANDING_CONNECT_FRAMES
        } else {
            AIR_SPECIAL_LANDING_WHIFF_FRAMES
        }
    } else {
        JUMP_LANDING_FRAMES as u8
    };

    match mv.air_behavior {
        AirMoveBehavior::StandardArc => {
            step_airborne_arc_with_landing(state, idx, landing_rec);
        }
        AirMoveBehavior::DiveDescent => {
            if af <= mv.startup_frames as u32 {
                // Brief midair stall during startup telegraph.
                state.fighters[idx].velocity = Vec2Fixed::ZERO;
            } else {
                // Crisp 45-degree downward dive vector toward the floor.
                let speed = if mv.category == MoveCategory::OverclockSpecial {
                    DIVE_EX_SPEED_FIXED
                } else {
                    DIVE_SPEED_FIXED
                };
                let vx = match state.fighters[idx].facing {
                    FacingDirection::FacingRight => speed,
                    FacingDirection::FacingLeft => -speed,
                };
                state.fighters[idx].velocity = Vec2Fixed::from_raw(vx, -speed);
                integrate_position(state, idx);
                if state.fighters[idx].position.y == 0 {
                    enter_landing_recovery(state, idx, landing_rec);
                }
            }
        }
        AirMoveBehavior::MomentumHalt => {
            let active_end = (mv.startup_frames + mv.active_frames) as u32;
            if af <= active_end {
                // Suspend cleanly in midair throughout startup and active frames (anti-air bait).
                state.fighters[idx].velocity = Vec2Fixed::ZERO;
            } else {
                // Resume vertical gravity during recovery frames until touchdown.
                state.fighters[idx].velocity.x = 0;
                state.fighters[idx].velocity.y =
                    state.fighters[idx].velocity.y.saturating_add(GRAVITY_FIXED);
                integrate_position(state, idx);
                if state.fighters[idx].position.y == 0 {
                    enter_landing_recovery(state, idx, landing_rec);
                }
            }
        }
    }
}

fn step_airborne_arc(state: &mut GameState, idx: usize) {
    step_airborne_arc_with_landing(state, idx, JUMP_LANDING_FRAMES as u8);
}

fn step_airborne_arc_with_landing(state: &mut GameState, idx: usize, landing_frames: u8) {
    // Integrate current velocity then apply gravity (exact closed-form 42-45f arc).
    integrate_position(state, idx);
    state.fighters[idx].velocity.y = state.fighters[idx].velocity.y.saturating_add(GRAVITY_FIXED);
    if state.fighters[idx].current_move_index == NO_MOVE_INDEX {
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
    }

    if state.fighters[idx].position.y == 0 && state.fighters[idx].velocity.y < 0 {
        enter_landing_recovery(state, idx, landing_frames);
    }
}

/// Apply gravity to an airborne fighter locked in hitstun, knockdown, system lockout, or KO
/// so they fall cleanly to the floor instead of remaining suspended in midair.
fn step_airborne_stun_gravity(state: &mut GameState, idx: usize) {
    if state.fighters[idx].position.y <= 0 && state.fighters[idx].velocity.y == 0 {
        return;
    }
    state.fighters[idx].velocity.x = 0;
    state.fighters[idx].velocity.y = state.fighters[idx].velocity.y.saturating_add(GRAVITY_FIXED);
    integrate_position(state, idx);
    if state.fighters[idx].position.y == 0 {
        state.fighters[idx].velocity = Vec2Fixed::ZERO;
        let loc = state.fighters[idx].position;
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::FootstepMetal as u16,
            intensity_bps: 5_000,
            location: loc,
        });
    }
}

fn enter_landing_recovery(state: &mut GameState, idx: usize, landing_frames: u8) {
    state.fighters[idx].current_move_index = NO_MOVE_INDEX;
    state.fighters[idx].armor_remaining = 0;
    state.fighters[idx].move_hit_state = 0;
    state.fighters[idx].move_spawned_projectile = 0;
    state.fighters[idx].surge_dash_buff = 0;
    state.fighters[idx].velocity = Vec2Fixed::ZERO;
    state.fighters[idx].action_id = sim_action::LANDING;
    state.fighters[idx].action_frame = 1;
    state.fighters[idx].landing_frames = landing_frames;
    let loc = state.fighters[idx].position;
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::FootstepMetal as u16,
        intensity_bps: 5_000,
        location: loc,
    });
}

fn integrate_position(state: &mut GameState, idx: usize) {
    let next_pos = vec2_add(state.fighters[idx].position, state.fighters[idx].velocity);
    state.fighters[idx].position = vec2_clamp(
        next_pos,
        -STAGE_HALF_WIDTH_FIXED,
        STAGE_HALF_WIDTH_FIXED,
        0,
        STAGE_HALF_WIDTH_FIXED,
    );
}

fn apply_pushback_and_friction(state: &mut GameState) {
    for i in 0..MAX_FIGHTERS {
        if state.fighters[i].hitstop_remaining > 0 {
            continue;
        }
        let pb = state.fighters[i].pushback_vx;
        if pb == 0 {
            continue;
        }
        let desired_x = state.fighters[i].position.x.saturating_add(pb);
        let clamped_x = desired_x.clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
        let overflow = desired_x.saturating_sub(clamped_x);
        state.fighters[i].position.x = clamped_x;

        // Corner pushback transfer: if defender is pinned to wall in hitstun/blockstun,
        // transfer remaining pushback to the grounded attacker in the opposite direction.
        if overflow != 0
            && state.fighters[i].position.y <= 0
            && matches!(
                state.fighters[i].action_id,
                universal_action::HITSTUN
                    | universal_action::BLOCK_HIGH
                    | universal_action::BLOCK_LOW
            )
            && state.fighters[1 - i].position.y <= 0
        {
            state.fighters[1 - i].position.x = state.fighters[1 - i]
                .position
                .x
                .saturating_sub(overflow)
                .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
        }

        state.fighters[i].pushback_vx = apply_friction(pb, GROUND_FRICTION_FIXED);
    }
}

fn update_frame_advantage(state: &mut GameState, movesets: [&FighterMoveset; MAX_FIGHTERS]) {
    let lock0 = state.fighters[0].remaining_lock_frames(movesets[0]);
    let lock1 = state.fighters[1].remaining_lock_frames(movesets[1]);
    let adv0 = (lock1 - lock0).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    state.fighters[0].frame_advantage = adv0;
    state.fighters[1].frame_advantage = adv0.saturating_neg();
}

#[inline]
fn set_action(fighter: &mut crate::state::FighterState, next_action: u32) {
    if fighter.action_id == next_action {
        fighter.action_frame = fighter.action_frame.saturating_add(1);
    } else {
        fighter.action_id = next_action;
        fighter.action_frame = 1;
    }
}

/// Spend Overclock milli-cells; returns `true` if Thermal Meltdown just triggered.
#[inline]
fn spend_overclock(fighter: &mut crate::state::FighterState, cost_millicells: u16) -> bool {
    fighter.overclock_millicells = fighter.overclock_millicells.saturating_sub(cost_millicells);
    fighter.overclock_regen_cooldown = 45;
    if fighter.overclock_millicells == 0 && fighter.in_meltdown == 0 {
        fighter.in_meltdown = 1;
        fighter.meltdown_timer = MELTDOWN_DURATION_FRAMES;
        return true;
    }
    false
}

fn emit_meltdown_events(state: &mut GameState, idx: usize) {
    let loc = state.fighters[idx].position;
    let mirror = u8::from(state.fighters[idx].facing == FacingDirection::FacingLeft);
    state.push_vfx(VfxEvent {
        effect_id: VfxEffectId::MeltdownSteamVent as u16,
        severity: 10_000,
        location: loc,
        mirror,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::MeltdownAlarm as u16,
        intensity_bps: 10_000,
        location: loc,
    });
    state.push_camera_impulse(CameraImpulse {
        trauma_bps: 4_000,
        decay_frames: 16,
        direction: Vec2Fixed::from_raw(0, exoshell_contracts::FIXED_ONE),
    });
}

fn tick_footstep_sfx(state: &mut GameState, idx: usize) {
    state.fighters[idx].walk_step_timer = state.fighters[idx].walk_step_timer.wrapping_add(1);
    if state.fighters[idx].walk_step_timer.is_multiple_of(16) {
        let loc = state.fighters[idx].position;
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::FootstepMetal as u16,
            intensity_bps: 3_500,
            location: loc,
        });
    }
}
