//! Hitbox/hurtbox/pushbox resolution, guard/deflect/armor/throw/combo/meter combat engine.

use crate::fixed::scale_bps_i32;
use crate::input::{is_holding_back, is_super_category};
use crate::moves::{
    Box2DLocal, FighterMoveset, HitHeight, InputMotion, InvulnKind, MoveCategory, MoveDef,
    NO_MOVE_INDEX,
};
use crate::state::{
    GameState, PERFECT_DEFLECT_FREEZE_FRAMES, PERFECT_DEFLECT_WINDOW_FRAMES,
    STAGE_HALF_WIDTH_FIXED, SYSTEM_LOCKOUT_FRAMES, THROW_INVULN_GRACE_FRAMES,
    THROW_TECH_WINDOW_FRAMES, sim_action,
};
use exoshell_contracts::{
    BoxBounds, CameraImpulse, FacingDirection, MAX_ACTIVE_HITBOXES, MAX_FIGHTERS,
    OVERCLOCK_MAX_MILLICELLS, OVERRIDE_MAX_MILLISTOCKS, PERFECT_DEFLECT_RESTORE_MILLICELLS,
    SfxCueId, SfxEvent, Vec2Fixed, VfxEffectId, VfxEvent, input_bits, universal_action,
};

/// Active local hitbox metadata cached per tick (stack-allocated, zero heap).
pub type ActiveLocalHitboxes = [[Box2DLocal; MAX_ACTIVE_HITBOXES]; MAX_FIGHTERS];

/// Populate `pushbox`, `active_hurtboxes`, and `active_hitboxes` for both fighters
/// based on their current action/move keyframes.
pub fn populate_all_boxes(
    state: &mut GameState,
    movesets: [&FighterMoveset; MAX_FIGHTERS],
) -> ActiveLocalHitboxes {
    let mut local_hits = [[Box2DLocal::ZERO; MAX_ACTIVE_HITBOXES]; MAX_FIGHTERS];

    for i in 0..MAX_FIGHTERS {
        let f = &mut state.fighters[i];
        let ms = movesets[i];
        f.active_hitbox_count = 0;

        // Knocked down, thrown, or KO fighters cannot be struck.
        if f.action_id == universal_action::KNOCKDOWN
            || f.action_id == sim_action::THROWN
            || f.action_id == sim_action::THROW_HOLD
            || f.action_id == sim_action::THROW_TECH
            || f.action_id == sim_action::KO
        {
            f.refresh_boxes_with_moveset(ms);
            f.active_hurtbox_count = 0;
            continue;
        }

        if let Some(mv) = ms.get_move(f.current_move_index) {
            f.pushbox = mv
                .sample_pushbox(f.action_frame, f.position, f.facing)
                .unwrap_or_else(|| ms.default_pushbox.to_world(f.position, f.facing));

            match mv.sample_hurtboxes(
                f.action_frame,
                f.position,
                f.facing,
                &mut f.active_hurtboxes,
            ) {
                Some(count) => f.active_hurtbox_count = count,
                None => {
                    f.active_hurtboxes[0] =
                        ms.default_standing_hurtbox.to_world(f.position, f.facing);
                    f.active_hurtbox_count = 1;
                }
            }

            f.active_hitbox_count = mv.sample_hitboxes(
                f.action_frame,
                f.position,
                f.facing,
                &mut f.active_hitboxes,
                &mut local_hits[i],
            );
        } else {
            f.refresh_boxes_with_moveset(ms);
        }
    }

    local_hits
}

/// Separate overlapping fighter pushboxes cleanly along X (including corner wall clamping).
pub fn resolve_pushboxes(state: &mut GameState, movesets: [&FighterMoveset; MAX_FIGHTERS]) {
    // Skip pushbox separation while locked in an active throw hold/tech animation,
    // or while either fighter is phasing through collision boxes (e.g. NULL-0 Phase Drift).
    if state.fighters[0].action_id == sim_action::THROW_HOLD
        || state.fighters[0].action_id == sim_action::THROWN
        || state.fighters[1].action_id == sim_action::THROW_HOLD
        || state.fighters[1].action_id == sim_action::THROWN
    {
        return;
    }
    for (i, ms) in movesets.iter().enumerate() {
        let f = &state.fighters[i];
        if let Some(mv) = ms.get_move(f.current_move_index)
            && mv.phase_through_pushbox
            && mv.is_active_frame(f.action_frame)
        {
            return;
        }
    }

    // Refresh pushboxes at current positions before measuring overlap.
    for (i, ms) in movesets.iter().enumerate() {
        let f = &mut state.fighters[i];
        f.pushbox = ms
            .get_move(f.current_move_index)
            .and_then(|mv| mv.sample_pushbox(f.action_frame, f.position, f.facing))
            .unwrap_or_else(|| ms.default_pushbox.to_world(f.position, f.facing));
    }

    let b0 = state.fighters[0].pushbox;
    let b1 = state.fighters[1].pushbox;
    if !b0.intersects(&b1) {
        return;
    }

    // Determine horizontal push direction deterministically (break exact tie by facing / slot).
    let p0_on_left = if state.fighters[0].position.x != state.fighters[1].position.x {
        state.fighters[0].position.x < state.fighters[1].position.x
    } else {
        state.fighters[0].facing == FacingDirection::FacingRight
    };

    let overlap = if p0_on_left {
        b0.right.saturating_sub(b1.left)
    } else {
        b1.right.saturating_sub(b0.left)
    };
    if overlap <= 0 {
        return;
    }

    let half = overlap / 2;
    let rest = overlap - half;

    let (old_x0, old_x1) = (state.fighters[0].position.x, state.fighters[1].position.x);
    let (target_x0, target_x1) = if p0_on_left {
        (old_x0.saturating_sub(half), old_x1.saturating_add(rest))
    } else {
        (old_x0.saturating_add(half), old_x1.saturating_sub(rest))
    };

    let clamped_x0 = target_x0.clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
    let clamped_x1 = target_x1.clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);

    // If one fighter hit a wall, transfer the unapplied remainder to the other fighter.
    let deficit_0 = target_x0.saturating_sub(clamped_x0);
    let deficit_1 = target_x1.saturating_sub(clamped_x1);

    state.fighters[0].position.x = clamped_x0
        .saturating_sub(deficit_1)
        .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
    state.fighters[1].position.x = clamped_x1
        .saturating_sub(deficit_0)
        .clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED);
}

/// Update grounded auto-facing when a fighter is in a turn-eligible neutral state.
pub fn update_auto_facing(state: &mut GameState) {
    let x0 = state.fighters[0].position.x;
    let x1 = state.fighters[1].position.x;
    if x0 == x1 {
        return;
    }
    let p0_should_face = if x0 < x1 {
        FacingDirection::FacingRight
    } else {
        FacingDirection::FacingLeft
    };
    let p1_should_face = if x1 < x0 {
        FacingDirection::FacingRight
    } else {
        FacingDirection::FacingLeft
    };

    if can_auto_turn(&state.fighters[0]) {
        state.fighters[0].facing = p0_should_face;
    }
    if can_auto_turn(&state.fighters[1]) {
        state.fighters[1].facing = p1_should_face;
    }
}

#[inline]
fn can_auto_turn(f: &crate::state::FighterState) -> bool {
    f.position.y <= 0
        && f.prejump_frames == 0
        && f.dash_timer == 0
        && f.current_move_index == NO_MOVE_INDEX
        && f.throw_hold_timer == 0
        && f.throw_tech_timer == 0
        && matches!(
            f.action_id,
            universal_action::IDLE
                | universal_action::WALK_FORWARD
                | universal_action::WALK_BACK
                | universal_action::CROUCH
                | universal_action::BLOCK_HIGH
                | universal_action::BLOCK_LOW
                | sim_action::LANDING
        )
}

#[derive(Copy, Clone)]
struct PendingHit {
    move_def: MoveDef,
    contact_point: Vec2Fixed,
    is_throw: bool,
}

/// Evaluate symmetric hitbox-vs-hurtbox collisions for both fighters and apply trade/priority rules.
pub fn resolve_combat_collisions(
    state: &mut GameState,
    movesets: [&FighterMoveset; MAX_FIGHTERS],
    local_hits: &ActiveLocalHitboxes,
    cleaned_buttons: [u16; MAX_FIGHTERS],
) {
    // Both fighters are frozen in hitstop -> skip new collision detection.
    if state.fighters[0].hitstop_remaining > 0 && state.fighters[1].hitstop_remaining > 0 {
        return;
    }

    let hit_0_on_1 = detect_hit(state, movesets, local_hits, 0, 1);
    let hit_1_on_0 = detect_hit(state, movesets, local_hits, 1, 0);

    match (hit_0_on_1, hit_1_on_0) {
        (None, None) => {}
        (Some(h0), None) => apply_connection(state, 0, 1, h0, cleaned_buttons[1]),
        (None, Some(h1)) => apply_connection(state, 1, 0, h1, cleaned_buttons[0]),
        (Some(h0), Some(h1)) => {
            // Symmetric priority & trade resolution:
            // 1. Throw vs Throw -> instant Throw Tech
            // 2. Strike vs Throw -> Strike wins
            // 3. Strike vs Strike -> simultaneous Trade (subject to armor)
            if h0.is_throw && h1.is_throw {
                trigger_throw_tech(state, h0.contact_point);
            } else if h0.is_throw && !h1.is_throw {
                apply_connection(state, 1, 0, h1, cleaned_buttons[0]);
            } else if !h0.is_throw && h1.is_throw {
                apply_connection(state, 0, 1, h0, cleaned_buttons[1]);
            } else {
                // Both strikes connect simultaneously (trade).
                apply_connection(state, 0, 1, h0, cleaned_buttons[1]);
                apply_connection(state, 1, 0, h1, cleaned_buttons[0]);
            }
        }
    }
}

fn detect_hit(
    state: &GameState,
    movesets: [&FighterMoveset; MAX_FIGHTERS],
    local_hits: &ActiveLocalHitboxes,
    atk_idx: usize,
    def_idx: usize,
) -> Option<PendingHit> {
    let atk = &state.fighters[atk_idx];
    let def = &state.fighters[def_idx];

    if atk.hitstop_remaining > 0 || atk.move_hit_state != 0 || atk.active_hitbox_count == 0 {
        return None;
    }
    let mv = *movesets[atk_idx].get_move(atk.current_move_index)?;
    // Pure projectile/scanline/trap moves resolve hits via `projectile::step_projectiles`.
    if mv.is_projectile_only_attack() {
        return None;
    }
    let is_throw = mv.hit_height == HitHeight::Throw || mv.category == MoveCategory::Throw;

    // Check defender invulnerability windows.
    if is_throw {
        if def.is_throw_invulnerable() {
            return None;
        }
        if let Some(def_mv) = movesets[def_idx].get_move(def.current_move_index)
            && def_mv.has_invuln(def.action_frame, InvulnKind::Throw)
        {
            return None;
        }
    } else {
        if def.active_hurtbox_count == 0 {
            return None;
        }
        if let Some(def_mv) = movesets[def_idx].get_move(def.current_move_index) {
            if def_mv.has_invuln(def.action_frame, InvulnKind::Strike) {
                return None;
            }
            if atk.position.y > 0 && def_mv.has_invuln(def.action_frame, InvulnKind::AntiAir) {
                return None;
            }
        }
    }

    let def_grounded = def.position.y <= 0;
    let hb_count = (atk.active_hitbox_count as usize).min(MAX_ACTIVE_HITBOXES);

    for (hi, local) in local_hits[atk_idx].iter().enumerate().take(hb_count) {
        if local.ground_only && !def_grounded {
            continue;
        }
        if local.air_only && def_grounded {
            continue;
        }
        let hbox = atk.active_hitboxes[hi];

        if is_throw {
            // Throws connect against grounded hurtbox or pushbox.
            if hbox.intersects(&def.pushbox)
                || (def.active_hurtbox_count > 0 && hbox.intersects(&def.active_hurtboxes[0]))
            {
                return Some(PendingHit {
                    move_def: mv,
                    contact_point: box_overlap_center(&hbox, &def.pushbox),
                    is_throw: true,
                });
            }
        } else {
            let hurt_count = def.active_hurtbox_count as usize;
            for ui in 0..hurt_count {
                let ubox = def.active_hurtboxes[ui];
                if hbox.intersects(&ubox) {
                    return Some(PendingHit {
                        move_def: mv,
                        contact_point: box_overlap_center(&hbox, &ubox),
                        is_throw: false,
                    });
                }
            }
        }
    }

    None
}

fn apply_connection(
    state: &mut GameState,
    atk_idx: usize,
    def_idx: usize,
    hit: PendingHit,
    def_buttons: u16,
) {
    let mv = hit.move_def;
    let contact = hit.contact_point;
    let mirror = u8::from(state.fighters[atk_idx].facing == FacingDirection::FacingLeft);

    // 1. Throw connection (normal 9f techable throw vs untechable command grab)
    if hit.is_throw {
        state.fighters[atk_idx].move_hit_state = 1;
        state.fighters[atk_idx].current_move_index = NO_MOVE_INDEX;
        state.fighters[atk_idx].velocity = Vec2Fixed::ZERO;
        state.fighters[def_idx].current_move_index = NO_MOVE_INDEX;
        state.fighters[def_idx].velocity = Vec2Fixed::ZERO;
        state.fighters[def_idx].prejump_frames = 0;
        state.fighters[def_idx].landing_frames = 0;
        state.fighters[def_idx].dash_timer = 0;
        state.fighters[def_idx].armor_remaining = 0;

        if mv.is_command_throw() {
            // Untechable command throw (e.g. Kiln-4 Smelter Press).
            let dmg = mv.damage.max(1);
            state.fighters[def_idx].hp = (state.fighters[def_idx].hp - dmg).max(0);
            state.fighters[atk_idx].combo_count = 1;
            state.fighters[def_idx].combo_hits_taken = 1;
            add_override(&mut state.fighters[atk_idx], mv.override_gain_millistocks);
            add_override(&mut state.fighters[def_idx], (dmg / 12) as u16);

            let hitstop = mv.hitstop_frames.max(12);
            state.fighters[atk_idx].hitstop_remaining = hitstop;
            state.fighters[def_idx].hitstop_remaining = hitstop;

            if state.fighters[def_idx].hp == 0 {
                state.fighters[def_idx].action_id = sim_action::KO;
                state.fighters[def_idx].stun_remaining = 120;
            } else {
                state.fighters[def_idx].action_id = universal_action::KNOCKDOWN;
                state.fighters[def_idx].stun_remaining = mv.on_hit_adv.max(24) as u16;
                state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
            }
            state.fighters[def_idx].action_frame = 1;
            state.fighters[def_idx].pushback_vx =
                pushback_dir(state.fighters[atk_idx].facing, 12_000);

            state.push_vfx(VfxEvent {
                effect_id: VfxEffectId::HitSparkHeavy as u16,
                severity: 9_000,
                location: contact,
                mirror,
                reserved: [0; 3],
            });
            state.push_sfx(SfxEvent {
                sound_cue_id: SfxCueId::ThrowConnect as u16,
                intensity_bps: 9_500,
                location: contact,
            });
            state.push_camera_impulse(CameraImpulse {
                trauma_bps: 6_500,
                decay_frames: 16,
                direction: Vec2Fixed::from_raw(0, -exoshell_contracts::FIXED_ONE),
            });
        } else {
            // Normal Throw: open 9-frame Throw Tech Window before finalizing damage/knockdown.
            state.fighters[atk_idx].action_id = sim_action::THROW_HOLD;
            state.fighters[atk_idx].action_frame = 1;
            state.fighters[atk_idx].throw_hold_timer = THROW_TECH_WINDOW_FRAMES as u8;

            state.fighters[def_idx].action_id = sim_action::THROWN;
            state.fighters[def_idx].action_frame = 1;
            state.fighters[def_idx].stun_remaining = 0;
            state.fighters[def_idx].throw_tech_timer = THROW_TECH_WINDOW_FRAMES;
            state.fighters[def_idx].throw_pending_damage = mv.damage;
            state.fighters[def_idx].throw_pending_adv = mv.on_hit_adv;
            state.fighters[def_idx].throw_pending_override = mv.override_gain_millistocks;
        }
        return;
    }

    // 2. Perfect Deflect (2-frame active window on Kinetic Guard startup)
    if state.fighters[def_idx].action_id == universal_action::KINETIC_GUARD
        && state.fighters[def_idx].action_frame <= PERFECT_DEFLECT_WINDOW_FRAMES
        && mv.hit_height != HitHeight::Unblockable
    {
        state.fighters[atk_idx].move_hit_state = 3; // parried
        state.fighters[def_idx].action_id = universal_action::PERFECT_DEFLECT;
        state.fighters[def_idx].action_frame = 1;
        state.fighters[def_idx].stun_remaining = 0;
        state.fighters[def_idx].overclock_millicells = state.fighters[def_idx]
            .overclock_millicells
            .saturating_add(PERFECT_DEFLECT_RESTORE_MILLICELLS)
            .min(OVERCLOCK_MAX_MILLICELLS);
        add_override(&mut state.fighters[def_idx], 250);

        state.fighters[atk_idx].hitstop_remaining = PERFECT_DEFLECT_FREEZE_FRAMES;
        state.fighters[def_idx].hitstop_remaining = PERFECT_DEFLECT_FREEZE_FRAMES;

        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::PerfectDeflectBurst as u16,
            severity: 10_000,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::PerfectDeflectClang as u16,
            intensity_bps: 10_000,
            location: contact,
        });
        state.push_camera_impulse(CameraImpulse {
            trauma_bps: 4_500,
            decay_frames: 11,
            direction: Vec2Fixed::ZERO,
        });
        return;
    }

    // 3. Corner Meltdown Breach Impact -> 82-frame System Lockout
    let def_cornered = state.fighters[def_idx].position.x.abs() >= STAGE_HALF_WIDTH_FIXED - 98_304;
    if mv.input_motion == InputMotion::BreachImpact
        && state.fighters[def_idx].in_meltdown != 0
        && def_cornered
    {
        state.fighters[atk_idx].move_hit_state = 1;
        let dmg = mv.damage.max(1);
        state.fighters[def_idx].hp = (state.fighters[def_idx].hp - dmg).max(0);
        state.fighters[def_idx].current_move_index = NO_MOVE_INDEX;
        state.fighters[def_idx].armor_remaining = 0;
        state.fighters[def_idx].prejump_frames = 0;
        state.fighters[def_idx].landing_frames = 0;
        state.fighters[def_idx].dash_timer = 0;
        state.fighters[def_idx].velocity.x = 0;
        state.fighters[def_idx].velocity.y = state.fighters[def_idx].velocity.y.min(0);
        state.fighters[def_idx].action_id = universal_action::SYSTEM_LOCKOUT;
        state.fighters[def_idx].action_frame = 1;
        state.fighters[def_idx].stun_remaining = SYSTEM_LOCKOUT_FRAMES;
        state.fighters[def_idx].throw_invuln_frames = 0;

        let freeze = mv.hitstop_frames.max(22);
        state.fighters[atk_idx].hitstop_remaining = freeze;
        state.fighters[def_idx].hitstop_remaining = freeze;

        add_override(&mut state.fighters[atk_idx], mv.override_gain_millistocks);
        add_override(&mut state.fighters[def_idx], (dmg / 12) as u16);

        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::BreachImpactArc as u16,
            severity: 10_000,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::BreachImpactConnect as u16,
            intensity_bps: 10_000,
            location: contact,
        });
        state.push_camera_impulse(CameraImpulse {
            trauma_bps: 8_500,
            decay_frames: 22,
            direction: Vec2Fixed::from_raw(
                pushback_dir(
                    state.fighters[atk_idx].facing,
                    exoshell_contracts::FIXED_ONE,
                ),
                0,
            ),
        });
        return;
    }

    // 4. Armor absorption (Breach Impact 2 hits, Kiln-4 armored pokes / Vapor Lariat 1 hit)
    if state.fighters[def_idx].armor_remaining > 0
        && !is_super_category(mv.category)
        && mv.input_motion != InputMotion::BreachImpact
    {
        state.fighters[atk_idx].move_hit_state = 1;
        state.fighters[def_idx].armor_remaining -= 1;
        let armor_dmg = (mv.damage / 2).max(1);
        if state.fighters[def_idx].hp > 1 {
            state.fighters[def_idx].hp = (state.fighters[def_idx].hp - armor_dmg).max(1);
        }
        let freeze = mv.hitstop_frames.clamp(4, 10);
        state.fighters[atk_idx].hitstop_remaining = freeze;
        state.fighters[def_idx].hitstop_remaining = freeze;

        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::BlockSpark as u16,
            severity: 6_500,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::BlockHeavy as u16,
            intensity_bps: 7_500,
            location: contact,
        });
        return;
    }

    // 5. High / Low / Mid Guard & Kinetic Guard resolution
    let is_kinetic_guard = state.fighters[def_idx].action_id == universal_action::KINETIC_GUARD;
    let holding_back = is_holding_back(def_buttons, state.fighters[def_idx].facing);
    let crouching_guard = (def_buttons & input_bits::DOWN) != 0;

    let def_can_guard_state = is_kinetic_guard
        || (state.fighters[def_idx].position.y <= 0
            && holding_back
            && (state.fighters[def_idx].is_actionable_grounded()
                || state.fighters[def_idx].action_id == universal_action::BLOCK_HIGH
                || state.fighters[def_idx].action_id == universal_action::BLOCK_LOW));

    let guard_matches_height = if mv.hit_height == HitHeight::Unblockable {
        false
    } else if is_kinetic_guard {
        true
    } else if mv.hit_height == HitHeight::Low {
        crouching_guard
    } else if mv.is_overhead() {
        !crouching_guard
    } else {
        true
    };

    if def_can_guard_state && guard_matches_height {
        state.fighters[atk_idx].move_hit_state = 2; // blocked
        let remaining =
            mv.total_frames
                .saturating_sub(state.fighters[atk_idx].action_frame as u16) as i32;
        let surge_bonus = if state.fighters[atk_idx].surge_dash_buff != 0 {
            4
        } else {
            0
        };
        let meltdown_bonus = if state.fighters[def_idx].in_meltdown != 0 {
            4
        } else {
            0
        };
        let blockstun =
            (remaining + i32::from(mv.on_block_adv) + surge_bonus + meltdown_bonus).max(1) as u16;

        let blockstop = if mv.blockstop_frames > 0 {
            mv.blockstop_frames
        } else {
            mv.hitstop_frames
        };
        state.fighters[atk_idx].hitstop_remaining = blockstop;
        state.fighters[def_idx].hitstop_remaining = blockstop;

        if is_kinetic_guard {
            // Kinetic Guard negates chip damage, restores +500 mC on block, reduces pushback by 30%.
            state.fighters[def_idx].overclock_millicells = state.fighters[def_idx]
                .overclock_millicells
                .saturating_add(500)
                .min(OVERCLOCK_MAX_MILLICELLS);
            state.fighters[def_idx].stun_remaining = blockstun;
        } else {
            state.fighters[def_idx].action_id = if crouching_guard {
                universal_action::BLOCK_LOW
            } else {
                universal_action::BLOCK_HIGH
            };
            state.fighters[def_idx].action_frame = 1;
            state.fighters[def_idx].stun_remaining = blockstun;
            state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;

            // Thermal Meltdown chip damage on guarded specials & supers.
            if state.fighters[def_idx].in_meltdown != 0
                && matches!(
                    mv.category,
                    MoveCategory::Special
                        | MoveCategory::OverclockSpecial
                        | MoveCategory::SuperL1
                        | MoveCategory::SuperL2
                        | MoveCategory::SuperL3
                )
            {
                let chip = if mv.chip_damage > 0 {
                    mv.chip_damage
                } else {
                    (mv.damage / 8).max(50)
                };
                state.fighters[def_idx].hp = (state.fighters[def_idx].hp - chip).max(0);
                if state.fighters[def_idx].hp == 0 {
                    state.fighters[def_idx].action_id = sim_action::KO;
                    state.fighters[def_idx].stun_remaining = 120;
                    state.push_sfx(SfxEvent {
                        sound_cue_id: SfxCueId::RoundAnnounce as u16,
                        intensity_bps: 10_000,
                        location: contact,
                    });
                }
            }
        }

        let mut push_mag = base_pushback_for_move(&mv);
        if is_kinetic_guard {
            // GDD §4.2: Kinetic Guard reduces pushback by 30%.
            push_mag = scale_bps_i32(push_mag, 7_000);
        }
        state.fighters[def_idx].pushback_vx =
            pushback_dir(state.fighters[atk_idx].facing, push_mag);

        add_override(
            &mut state.fighters[atk_idx],
            mv.override_gain_millistocks / 2,
        );
        add_override(&mut state.fighters[def_idx], 30);

        let block_sfx = if mv.damage >= 700 {
            SfxCueId::BlockHeavy
        } else {
            SfxCueId::BlockLight
        };
        state.push_vfx(VfxEvent {
            effect_id: if is_kinetic_guard {
                VfxEffectId::KineticGuardBarrier as u16
            } else {
                VfxEffectId::BlockSpark as u16
            },
            severity: 5_000,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: block_sfx as u16,
            intensity_bps: 7_000,
            location: contact,
        });
        return;
    }

    // 6. Clean Strike Hit
    state.fighters[atk_idx].move_hit_state = 1;
    let counter_hit = state.fighters[def_idx].is_attacking();
    state.fighters[atk_idx].last_hit_was_counter = u8::from(counter_hit);

    let in_combo = matches!(
        state.fighters[def_idx].action_id,
        universal_action::HITSTUN | universal_action::SYSTEM_LOCKOUT
    );
    if in_combo {
        state.fighters[def_idx].combo_hits_taken =
            state.fighters[def_idx].combo_hits_taken.saturating_add(1);
        state.fighters[atk_idx].combo_count = state.fighters[atk_idx].combo_count.saturating_add(1);
    } else {
        state.fighters[def_idx].combo_hits_taken = 1;
        state.fighters[atk_idx].combo_count = 1;
    }

    let step_idx = state.fighters[def_idx].combo_hits_taken.saturating_sub(1);
    let mut base_damage = mv.damage;

    // GDD §4.3 Critical Flatline: Level 3 Super below 25% vitality escalates to 4,500 damage.
    let is_critical_flatline = mv.category == MoveCategory::SuperL3
        && state.fighters[atk_idx].hp.saturating_mul(4) <= state.fighters[atk_idx].max_hp;
    if is_critical_flatline {
        base_damage = base_damage.max(4_500);
    }

    let mut scale_bps = 10_000u16
        .saturating_sub(step_idx.saturating_mul(1_000))
        .max(3_000);
    if mv.category == MoveCategory::SuperL3 {
        // Level 3 Flatline: unscaled raw, 50% minimum combo floor.
        scale_bps = if step_idx == 0 {
            10_000
        } else {
            scale_bps.max(5_000)
        };
    } else if counter_hit && step_idx == 0 {
        scale_bps = 12_000;
    }

    let final_damage = scale_bps_i32(base_damage, scale_bps).max(1);
    state.fighters[def_idx].hp = (state.fighters[def_idx].hp - final_damage).max(0);

    // Compute hitstun with Surge Dash (+4f), Counter-Hit (+2f), and anti-infinite hitstun decay.
    let remaining = mv
        .total_frames
        .saturating_sub(state.fighters[atk_idx].action_frame as u16) as i32;
    let surge_bonus = if state.fighters[atk_idx].surge_dash_buff != 0 {
        4
    } else {
        0
    };
    let ch_bonus = if counter_hit { 2 } else { 0 };
    let raw_hitstun = (remaining + i32::from(mv.on_hit_adv) + surge_bonus + ch_bonus).max(4);
    let decay_bps = mv.hitstun_decay_bps.clamp(1_200, 10_000);
    let total_decay = (u32::from(step_idx).saturating_mul(u32::from(decay_bps))).min(7_500) as u16;
    let hitstun = scale_bps_i32(raw_hitstun, 10_000 - total_decay).max(2) as u16;

    // Reset defender active move/dash/jump states and apply hit state.
    state.fighters[def_idx].current_move_index = NO_MOVE_INDEX;
    state.fighters[def_idx].armor_remaining = 0;
    state.fighters[def_idx].prejump_frames = 0;
    state.fighters[def_idx].landing_frames = 0;
    state.fighters[def_idx].dash_timer = 0;
    state.fighters[def_idx].surge_dash_buff = 0;
    state.fighters[def_idx].air_special_used = 0;
    state.fighters[def_idx].velocity.x = 0;
    state.fighters[def_idx].velocity.y = state.fighters[def_idx].velocity.y.min(0);
    state.fighters[def_idx].action_frame = 1;

    if state.fighters[def_idx].hp == 0 {
        state.fighters[def_idx].action_id = sim_action::KO;
        state.fighters[def_idx].stun_remaining = 120;
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::RoundAnnounce as u16,
            intensity_bps: 10_000,
            location: contact,
        });
    } else if mv.causes_knockdown || mv.input_motion == InputMotion::BreachImpact {
        state.fighters[def_idx].action_id = universal_action::KNOCKDOWN;
        state.fighters[def_idx].stun_remaining = mv.on_hit_adv.max(24) as u16;
        state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
    } else {
        state.fighters[def_idx].action_id = universal_action::HITSTUN;
        state.fighters[def_idx].stun_remaining = hitstun;
        state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
    }

    state.fighters[atk_idx].hitstop_remaining = mv.hitstop_frames;
    state.fighters[def_idx].hitstop_remaining = mv.hitstop_frames;

    let push_mag = base_pushback_for_move(&mv);
    state.fighters[def_idx].pushback_vx = pushback_dir(state.fighters[atk_idx].facing, push_mag);

    // Override & Overclock gain
    add_override(&mut state.fighters[atk_idx], mv.override_gain_millistocks);
    add_override(&mut state.fighters[def_idx], (final_damage / 12) as u16);
    if mv.overclock_gain_millicells > 0 && state.fighters[atk_idx].in_meltdown == 0 {
        state.fighters[atk_idx].overclock_millicells = state.fighters[atk_idx]
            .overclock_millicells
            .saturating_add(mv.overclock_gain_millicells)
            .min(OVERCLOCK_MAX_MILLICELLS);
    }

    // Emit VFX, SFX, and CameraImpulse cues.
    let vfx_id = if final_damage >= 900 || counter_hit {
        VfxEffectId::HitSparkHeavy
    } else if final_damage >= 550 {
        VfxEffectId::HitSparkMedium
    } else {
        VfxEffectId::HitSparkLight
    };
    state.push_vfx(VfxEvent {
        effect_id: vfx_id as u16,
        severity: if is_critical_flatline { 10_000 } else { 7_500 },
        location: contact,
        mirror,
        reserved: [0; 3],
    });
    if final_damage >= 850 || is_super_category(mv.category) {
        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::HydraulicIchorSplatter as u16,
            severity: 8_500,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
    }

    let hit_sfx = if counter_hit {
        SfxCueId::CounterHit
    } else if matches!(mv.sfx_cue, SfxCueId::None) {
        if final_damage >= 900 {
            SfxCueId::HitHeavy
        } else if final_damage >= 550 {
            SfxCueId::HitMedium
        } else {
            SfxCueId::HitLight
        }
    } else {
        mv.sfx_cue
    };
    state.push_sfx(SfxEvent {
        sound_cue_id: hit_sfx as u16,
        intensity_bps: if counter_hit || is_critical_flatline {
            10_000
        } else {
            8_000
        },
        location: contact,
    });

    if final_damage >= 600 || counter_hit {
        let trauma = if is_critical_flatline {
            9_500
        } else if is_super_category(mv.category) || mv.input_motion == InputMotion::BreachImpact {
            7_500
        } else if final_damage >= 900 || counter_hit {
            5_000
        } else {
            3_000
        };
        state.push_camera_impulse(CameraImpulse {
            trauma_bps: trauma,
            decay_frames: mv.hitstop_frames.max(8),
            direction: Vec2Fixed::from_raw(
                pushback_dir(
                    state.fighters[atk_idx].facing,
                    exoshell_contracts::FIXED_ONE,
                ),
                0,
            ),
        });
    }
}

/// Trigger a synchronized Throw Tech break between both fighters.
pub fn trigger_throw_tech(state: &mut GameState, contact: Vec2Fixed) {
    for i in 0..MAX_FIGHTERS {
        let f = &mut state.fighters[i];
        f.action_id = sim_action::THROW_TECH;
        f.action_frame = 1;
        f.current_move_index = NO_MOVE_INDEX;
        f.throw_hold_timer = 0;
        f.throw_tech_timer = 0;
        f.throw_pending_damage = 0;
        f.stun_remaining = 18;
        f.throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
        f.velocity = Vec2Fixed::ZERO;
        // Push away from facing direction
        f.pushback_vx = match f.facing {
            FacingDirection::FacingRight => -11_000,
            FacingDirection::FacingLeft => 11_000,
        };
    }

    state.push_vfx(VfxEvent {
        effect_id: VfxEffectId::BlockSpark as u16,
        severity: 8_000,
        location: contact,
        mirror: 0,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::ThrowTech as u16,
        intensity_bps: 9_000,
        location: contact,
    });
    state.push_camera_impulse(CameraImpulse {
        trauma_bps: 3_500,
        decay_frames: 10,
        direction: Vec2Fixed::ZERO,
    });
}

/// Complete an unteched normal throw after the 9-frame throw tech window expires.
pub fn finalize_throw_connect(state: &mut GameState, atk_idx: usize, def_idx: usize) {
    let dmg = state.fighters[def_idx].throw_pending_damage.max(1);
    let adv = state.fighters[def_idx].throw_pending_adv.max(20) as u16;
    let pen = state.fighters[def_idx].throw_pending_override;
    let contact = state.fighters[def_idx].position;
    let mirror = u8::from(state.fighters[atk_idx].facing == FacingDirection::FacingLeft);

    state.fighters[def_idx].hp = (state.fighters[def_idx].hp - dmg).max(0);
    state.fighters[def_idx].throw_pending_damage = 0;
    state.fighters[def_idx].throw_tech_timer = 0;
    state.fighters[atk_idx].throw_hold_timer = 0;
    state.fighters[atk_idx].action_id = universal_action::IDLE;
    state.fighters[atk_idx].action_frame = 1;
    state.fighters[atk_idx].combo_count = 1;
    state.fighters[def_idx].combo_hits_taken = 1;

    add_override(&mut state.fighters[atk_idx], pen);
    add_override(&mut state.fighters[def_idx], (dmg / 12) as u16);

    if state.fighters[def_idx].hp == 0 {
        state.fighters[def_idx].action_id = sim_action::KO;
        state.fighters[def_idx].stun_remaining = 120;
    } else {
        state.fighters[def_idx].action_id = universal_action::KNOCKDOWN;
        state.fighters[def_idx].stun_remaining = adv;
        state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
    }
    state.fighters[def_idx].action_frame = 1;
    state.fighters[def_idx].pushback_vx = pushback_dir(state.fighters[atk_idx].facing, 11_000);

    state.push_vfx(VfxEvent {
        effect_id: VfxEffectId::HitSparkMedium as u16,
        severity: 8_000,
        location: contact,
        mirror,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::ThrowConnect as u16,
        intensity_bps: 9_000,
        location: contact,
    });
    state.push_camera_impulse(CameraImpulse {
        trauma_bps: 5_000,
        decay_frames: 14,
        direction: Vec2Fixed::from_raw(0, -exoshell_contracts::FIXED_ONE),
    });
}

#[inline]
pub(crate) fn add_override(f: &mut crate::state::FighterState, delta: u16) {
    f.override_millistocks = f
        .override_millistocks
        .saturating_add(delta)
        .min(OVERRIDE_MAX_MILLISTOCKS);
}

#[inline]
const fn base_pushback_for_move(mv: &MoveDef) -> i32 {
    if mv.damage >= 1_200
        || matches!(
            mv.category,
            MoveCategory::SuperL1 | MoveCategory::SuperL2 | MoveCategory::SuperL3
        )
    {
        11_500
    } else if mv.damage >= 600 {
        8_500
    } else {
        5_800
    }
}

#[inline]
pub(crate) const fn pushback_dir(attacker_facing: FacingDirection, magnitude: i32) -> i32 {
    match attacker_facing {
        FacingDirection::FacingRight => magnitude,
        FacingDirection::FacingLeft => -magnitude,
    }
}

#[inline]
pub(crate) const fn box_overlap_center(a: &BoxBounds, b: &BoxBounds) -> Vec2Fixed {
    let left = if a.left > b.left { a.left } else { b.left };
    let right = if a.right < b.right { a.right } else { b.right };
    let bottom = if a.bottom > b.bottom {
        a.bottom
    } else {
        b.bottom
    };
    let top = if a.top < b.top { a.top } else { b.top };
    Vec2Fixed {
        x: left.saturating_add((right.saturating_sub(left)) / 2),
        y: bottom.saturating_add((top.saturating_sub(bottom)) / 2),
    }
}
