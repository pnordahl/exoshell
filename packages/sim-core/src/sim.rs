//! Deterministic 60 FPS simulation step function (zero floats, zero heap allocations).

use crate::fixed::{vec2_add, vec2_clamp};
use crate::state::{GRAVITY_FIXED, GameState, JUMP_VELOCITY_Y_FIXED, STAGE_HALF_WIDTH_FIXED};
use penance_contracts::{
    CameraImpulse, FacingDirection, FrameSnapshot, INPUT_BUFFER_FRAMES, InputPacket,
    KINETIC_GUARD_BASE_DRAIN_PER_FRAME, MAX_FIGHTERS, MELTDOWN_DURATION_FRAMES,
    OVERCLOCK_CELL_MILLI, OVERCLOCK_MAX_MILLICELLS, SfxCueId, SfxEvent, Vec2Fixed, VfxEffectId,
    VfxEvent, input_bits, universal_action,
};

/// Advance `state` by exactly one 60 FPS deterministic tick given `[P1, P2]` inputs.
pub fn step(state: &mut GameState, raw_inputs: [InputPacket; MAX_FIGHTERS]) -> FrameSnapshot {
    // Reset per-tick event buffers without any heap activity.
    state.vfx_event_count = 0;
    state.sfx_event_count = 0;
    state.camera_impulse_count = 0;

    state.frame_number = state.frame_number.saturating_add(1);
    if state.round_timer_frames > 0 {
        state.round_timer_frames -= 1;
    }

    // Record SOCD-cleaned inputs into the fixed 4-frame input buffer ring.
    let cursor = state.input_cursor as usize;
    let mut cleaned = [0u16; MAX_FIGHTERS];
    for i in 0..MAX_FIGHTERS {
        let mut pkt = raw_inputs[i];
        pkt.frame_number = state.frame_number;
        pkt.player_index = i as u8;
        pkt.buttons = InputPacket::clean_socd(pkt.buttons);
        state.input_buffer[i][cursor] = pkt;
        cleaned[i] = pkt.buttons;
    }
    state.input_cursor = ((cursor + 1) % INPUT_BUFFER_FRAMES) as u8;

    // Step each fighter deterministically.
    for (i, &buttons) in cleaned.iter().enumerate() {
        step_fighter(state, i, buttons);
    }

    // Resolve pushbox overlap and grounded auto-facing.
    resolve_pushboxes_and_facing(state);

    // Refresh bounding boxes after final displacement.
    for fighter in &mut state.fighters {
        fighter.refresh_boxes();
    }

    // Compute rolling FNV-1a checksum over the new post-tick state.
    state.checksum = state.compute_checksum();
    state.to_snapshot()
}

fn step_fighter(state: &mut GameState, idx: usize, buttons: u16) {
    // Handle active hit-stop freeze first.
    if state.fighters[idx].hitstop_remaining > 0 {
        state.fighters[idx].hitstop_remaining -= 1;
        return;
    }

    // Tick Thermal Meltdown recovery countdown (10s = 600 frames).
    if state.fighters[idx].in_meltdown != 0 {
        if state.fighters[idx].meltdown_timer > 0 {
            state.fighters[idx].meltdown_timer -= 1;
        }
        if state.fighters[idx].meltdown_timer == 0 {
            state.fighters[idx].in_meltdown = 0;
            state.fighters[idx].overclock_millicells = OVERCLOCK_MAX_MILLICELLS;
        }
    }

    let grounded = state.fighters[idx].position.y <= 0;
    let facing_right = state.fighters[idx].facing == FacingDirection::FacingRight;
    let holding_parry = (buttons & input_bits::MACRO_PARRY) != 0
        || ((buttons & input_bits::MP) != 0 && (buttons & input_bits::MK) != 0);
    let pressing_breach = (buttons & input_bits::MACRO_BREACH) != 0
        || ((buttons & input_bits::HP) != 0 && (buttons & input_bits::HK) != 0);
    let pressing_dash = (buttons & input_bits::MACRO_DASH) != 0;

    let mut triggered_meltdown = false;
    let mut emitted_breach = false;
    let mut emitted_dash = false;

    if grounded {
        if holding_parry && state.fighters[idx].in_meltdown == 0 {
            // Kinetic Guard drains exact 0.5 cells/sec = 500 milli-cells per 60 frames:
            // 8 milli-cells/frame + 1 extra milli-cell every 3rd Kinetic Guard frame.
            let extra = u16::from(state.fighters[idx].kinetic_guard_subtick == 2);
            let drain = KINETIC_GUARD_BASE_DRAIN_PER_FRAME + extra;
            state.fighters[idx].kinetic_guard_subtick =
                (state.fighters[idx].kinetic_guard_subtick + 1) % 3;
            state.fighters[idx].velocity = Vec2Fixed::ZERO;
            set_action(&mut state.fighters[idx], universal_action::KINETIC_GUARD);
            triggered_meltdown = spend_overclock(&mut state.fighters[idx], drain);
        } else if pressing_breach
            && state.fighters[idx].in_meltdown == 0
            && state.fighters[idx].action_id != universal_action::BREACH_IMPACT
        {
            state.fighters[idx].velocity = Vec2Fixed::ZERO;
            set_action(&mut state.fighters[idx], universal_action::BREACH_IMPACT);
            triggered_meltdown = spend_overclock(&mut state.fighters[idx], OVERCLOCK_CELL_MILLI);
            emitted_breach = true;
        } else if pressing_dash
            && state.fighters[idx].in_meltdown == 0
            && state.fighters[idx].action_id != universal_action::SURGE_DASH
        {
            let dash_speed = state.fighters[idx].forward_walk_speed.saturating_mul(2);
            state.fighters[idx].velocity.x = if facing_right {
                dash_speed
            } else {
                -dash_speed
            };
            state.fighters[idx].velocity.y = 0;
            set_action(&mut state.fighters[idx], universal_action::SURGE_DASH);
            triggered_meltdown = spend_overclock(&mut state.fighters[idx], OVERCLOCK_CELL_MILLI);
            emitted_dash = true;
        } else if (buttons & input_bits::UP) != 0 {
            let mut vx = 0;
            if (buttons & input_bits::RIGHT) != 0 {
                vx = state.fighters[idx].forward_walk_speed;
            } else if (buttons & input_bits::LEFT) != 0 {
                vx = -state.fighters[idx].forward_walk_speed;
            }
            state.fighters[idx].velocity = Vec2Fixed::from_raw(vx, JUMP_VELOCITY_Y_FIXED);
            let jump_act = if vx == 0 {
                universal_action::JUMP_NEUTRAL
            } else if (vx > 0) == facing_right {
                universal_action::JUMP_FORWARD
            } else {
                universal_action::JUMP_BACK
            };
            set_action(&mut state.fighters[idx], jump_act);
        } else if (buttons & input_bits::DOWN) != 0 {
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
        } else {
            state.fighters[idx].velocity = Vec2Fixed::ZERO;
            set_action(&mut state.fighters[idx], universal_action::IDLE);
        }
    } else {
        // Airborne deterministic gravity integration.
        state.fighters[idx].velocity.y =
            state.fighters[idx].velocity.y.saturating_add(GRAVITY_FIXED);
        state.fighters[idx].action_frame = state.fighters[idx].action_frame.saturating_add(1);
    }

    // Integrate position and clamp to stage floor/walls.
    let next_pos = vec2_add(state.fighters[idx].position, state.fighters[idx].velocity);
    state.fighters[idx].position = vec2_clamp(
        next_pos,
        -STAGE_HALF_WIDTH_FIXED,
        STAGE_HALF_WIDTH_FIXED,
        0,
        STAGE_HALF_WIDTH_FIXED,
    );
    if state.fighters[idx].position.y == 0 && state.fighters[idx].velocity.y < 0 {
        state.fighters[idx].velocity.y = 0;
        set_action(&mut state.fighters[idx], universal_action::IDLE);
    }

    let loc = state.fighters[idx].position;
    let mirror = u8::from(state.fighters[idx].facing == FacingDirection::FacingLeft);

    if emitted_breach {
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
    }

    if emitted_dash {
        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::OverclockFlash as u16,
            severity: 5_000,
            location: loc,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::SurgeDashBurst as u16,
            intensity_bps: 7_500,
            location: loc,
        });
    }

    if triggered_meltdown {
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
            direction: Vec2Fixed::from_raw(0, penance_contracts::FIXED_ONE),
        });
    }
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
    if fighter.overclock_millicells == 0 && fighter.in_meltdown == 0 {
        fighter.in_meltdown = 1;
        fighter.meltdown_timer = MELTDOWN_DURATION_FRAMES;
        return true;
    }
    false
}

fn resolve_pushboxes_and_facing(state: &mut GameState) {
    // Enforce minimum horizontal separation when both fighters are near ground height.
    let min_sep = 52_428; // 0.80 world units in Q16.16
    let dx = state.fighters[1]
        .position
        .x
        .saturating_sub(state.fighters[0].position.x);
    let dy = state.fighters[1]
        .position
        .y
        .saturating_sub(state.fighters[0].position.y)
        .abs();

    if dy < 117_965 && dx.abs() < min_sep {
        let overlap = min_sep - dx.abs();
        let half = overlap / 2;
        if dx >= 0 {
            state.fighters[0].position.x = (state.fighters[0].position.x - half)
                .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
            state.fighters[1].position.x = (state.fighters[1].position.x + (overlap - half))
                .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
        } else {
            state.fighters[0].position.x = (state.fighters[0].position.x + half)
                .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
            state.fighters[1].position.x = (state.fighters[1].position.x - (overlap - half))
                .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
        }
    }

    // Update grounded auto-facing when players cross up.
    if state.fighters[0].position.y == 0 && state.fighters[1].position.y == 0 {
        if state.fighters[0].position.x <= state.fighters[1].position.x {
            state.fighters[0].facing = FacingDirection::FacingRight;
            state.fighters[1].facing = FacingDirection::FacingLeft;
        } else {
            state.fighters[0].facing = FacingDirection::FacingLeft;
            state.fighters[1].facing = FacingDirection::FacingRight;
        }
    }
}
