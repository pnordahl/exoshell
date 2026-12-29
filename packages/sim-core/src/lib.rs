#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]
#![deny(missing_docs)]

//! **PENANCE** deterministic 60 FPS combat simulation core (`WS1`).
//!
//! Enforces strict zero-float Q16.16 fixed-point arithmetic, zero heap
//! allocations per tick, flat POD `GameState <= 64 KiB`, and rolling
//! FNV-1a `u64` state checksums for rollback netcode parity.

#[cfg(test)]
extern crate std;

pub mod combat;
pub mod fixed;
pub mod input;
pub mod moves;
pub mod sim;
pub mod state;

pub use fixed::FixedQ16;
pub use moves::{
    Box2DLocal, BoxKeyframe, CancelWindow, FighterMoveset, HitHeight, InputMotion, InvulnKind,
    InvulnWindow, MAX_BOX_KEYFRAMES, MAX_CANCEL_TARGETS, MAX_CANCEL_WINDOWS, MAX_FIGHTER_MOVES,
    MAX_INVULN_WINDOWS, MoveCategory, MoveDef, MovesetParseError, NO_MOVE_INDEX, default_moveset,
};
pub use sim::{step, step_with_movesets};
pub use state::{
    FighterState, GameState, MAX_GAME_STATE_BYTES, STAGE_HALF_WIDTH_FIXED, SYSTEM_LOCKOUT_FRAMES,
    THROW_TECH_WINDOW_FRAMES, sim_action,
};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    use penance_contracts::{
        FIXED_ONE, FacingDirection, InputPacket, MELTDOWN_DURATION_FRAMES,
        OVERCLOCK_MAX_MILLICELLS, PENANCE_MAX_MILLISTOCKS, PERFECT_DEFLECT_RESTORE_MILLICELLS,
        SfxCueId, input_bits, universal_action,
    };

    fn run_frames(
        gs: &mut GameState,
        count: u64,
        p1: u16,
        p2: u16,
    ) -> penance_contracts::FrameSnapshot {
        let mut last = gs.to_snapshot();
        for _ in 0..count {
            let f = gs.frame_number + 1;
            last = step(gs, [InputPacket::new(f, 0, p1), InputPacket::new(f, 1, p2)]);
        }
        last
    }

    #[test]
    fn game_state_fits_under_64kb() {
        assert!(size_of::<GameState>() <= MAX_GAME_STATE_BYTES);
    }

    #[test]
    fn fixed_q16_mul_and_div_are_exact() {
        let a = FixedQ16::from_int(3);
        let b = FixedQ16::from_int(4);
        assert_eq!(a.saturating_mul(b), FixedQ16::from_int(12));
        assert_eq!(
            FixedQ16::from_int(12).checked_div(a),
            Some(FixedQ16::from_int(4))
        );
        assert_eq!(a.checked_div(FixedQ16::ZERO), None);
    }

    #[test]
    fn grounded_neutral_walk_crouch_dash_bounds_and_auto_facing() {
        let mut gs = GameState::new_match(1, 3);
        let start_x = gs.fighters[0].position.x;

        // Walk forward 10 frames
        run_frames(&mut gs, 10, input_bits::RIGHT, 0);
        assert_eq!(
            gs.fighters[0].position.x,
            start_x + 10 * gs.fighters[0].forward_walk_speed
        );
        assert_eq!(gs.fighters[0].action_id, universal_action::WALK_FORWARD);

        // Crouch reduces hurtbox height
        let stand_h =
            gs.fighters[0].active_hurtboxes[0].top - gs.fighters[0].active_hurtboxes[0].bottom;
        run_frames(&mut gs, 1, input_bits::DOWN, 0);
        let crouch_h =
            gs.fighters[0].active_hurtboxes[0].top - gs.fighters[0].active_hurtboxes[0].bottom;
        assert_eq!(gs.fighters[0].action_id, universal_action::CROUCH);
        assert!(crouch_h < stand_h);

        // Forward double-tap dash (6 -> 5 -> 6)
        run_frames(&mut gs, 1, input_bits::RIGHT, 0);
        run_frames(&mut gs, 1, 0, 0);
        run_frames(&mut gs, 1, input_bits::RIGHT, 0);
        assert_eq!(gs.fighters[0].action_id, sim_action::DASH_FORWARD);

        // Stage bounds clamping on left wall
        gs.fighters[0].dash_timer = 0;
        gs.fighters[0].action_id = universal_action::IDLE;
        gs.fighters[0].position.x = -STAGE_HALF_WIDTH_FIXED + 500;
        run_frames(&mut gs, 5, input_bits::LEFT, 0);
        assert_eq!(gs.fighters[0].position.x, -STAGE_HALF_WIDTH_FIXED);

        // Auto-facing switches when P1 is placed to the right of P2
        gs.fighters[0].position.x = 3 * FIXED_ONE;
        gs.fighters[1].position.x = -3 * FIXED_ONE;
        run_frames(&mut gs, 1, 0, 0);
        assert_eq!(gs.fighters[0].facing, FacingDirection::FacingLeft);
        assert_eq!(gs.fighters[1].facing, FacingDirection::FacingRight);
    }

    #[test]
    fn jump_arcs_match_exact_44f_and_45f_durations() {
        // Vex-09 = 44f total jump arc (4f squat + 37f air + 3f landing)
        let mut gs = GameState::new_match(1, 3);
        let mut vex_frames = 0u32;
        run_frames(&mut gs, 1, input_bits::UP, 0);
        vex_frames += 1;
        assert_eq!(gs.fighters[0].action_id, universal_action::JUMP_NEUTRAL);
        assert_eq!(gs.fighters[0].position.y, 0); // squat frame 1

        let mut max_y = 0i32;
        while gs.fighters[0].action_id != universal_action::IDLE && vex_frames < 60 {
            run_frames(&mut gs, 1, 0, 0);
            vex_frames += 1;
            if gs.fighters[0].position.y > max_y {
                max_y = gs.fighters[0].position.y;
            }
        }
        assert_eq!(vex_frames, 44, "Vex-09 jump arc must be exact 44 frames");
        assert!(max_y > 2 * FIXED_ONE, "Jump must reach clear airborne apex");

        // Kiln-4 = 45f total jump arc (forward jump test)
        let mut gs2 = GameState::new_match(1, 3);
        let p2_start_x = gs2.fighters[1].position.x;
        let mut kiln_frames = 0u32;
        run_frames(&mut gs2, 1, 0, input_bits::UP | input_bits::LEFT);
        kiln_frames += 1;
        assert_eq!(gs2.fighters[1].action_id, universal_action::JUMP_FORWARD);
        while gs2.fighters[1].action_id != universal_action::IDLE && kiln_frames < 60 {
            run_frames(&mut gs2, 1, 0, 0);
            kiln_frames += 1;
        }
        assert_eq!(kiln_frames, 45, "Kiln-4 jump arc must be exact 45 frames");
        assert!(gs2.fighters[1].position.x < p2_start_x);
    }

    #[test]
    fn hitbox_collision_hitstop_hitstun_blockstun_high_low_and_combo_scaling() {
        // 1. Clean hit + hitstop + combo scaling + frame snapshot hitboxes
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -40_000;
        gs.fighters[1].position.x = 40_000;
        let hp0 = gs.fighters[1].hp;

        // Press 5_LP (4f startup, active on frame 5)
        run_frames(&mut gs, 1, input_bits::LP, 0);
        let mut saw_hitbox = false;
        for _ in 0..8 {
            let snap = run_frames(&mut gs, 1, 0, 0);
            if snap.fighters[0].active_hitbox_count > 0 {
                saw_hitbox = true;
            }
            if snap.fighters[1].hp < hp0 {
                assert!(snap.fighters[0].hitstop_remaining > 0);
                assert!(snap.fighters[1].hitstop_remaining > 0);
                assert_eq!(snap.fighters[1].action_id, universal_action::HITSTUN);
                assert_eq!(snap.fighters[0].combo_count, 1);
                break;
            }
        }
        assert!(
            saw_hitbox,
            "Active hitbox must be populated in FrameSnapshot"
        );
        let dmg_hit1 = hp0 - gs.fighters[1].hp;
        assert_eq!(dmg_hit1, 300);

        // 2. Low attack (`2_LK`) beats Standing Guard (`BLOCK_HIGH`) and is blocked by Crouching Guard (`BLOCK_LOW`)
        let mut gs_stand = GameState::new_match(1, 3);
        gs_stand.fighters[0].position.x = -40_000;
        gs_stand.fighters[1].position.x = 40_000;
        let hp_stand = gs_stand.fighters[1].hp;
        run_frames(
            &mut gs_stand,
            1,
            input_bits::DOWN | input_bits::LK,
            input_bits::RIGHT,
        );
        run_frames(&mut gs_stand, 7, 0, input_bits::RIGHT);
        assert!(
            gs_stand.fighters[1].hp < hp_stand,
            "Low attack 2_LK must hit standing guard"
        );

        let mut gs_crouch = GameState::new_match(1, 3);
        gs_crouch.fighters[0].position.x = -40_000;
        gs_crouch.fighters[1].position.x = 40_000;
        let hp_crouch = gs_crouch.fighters[1].hp;
        run_frames(
            &mut gs_crouch,
            1,
            input_bits::DOWN | input_bits::LK,
            input_bits::DOWN | input_bits::RIGHT,
        );
        run_frames(&mut gs_crouch, 7, 0, input_bits::DOWN | input_bits::RIGHT);
        assert_eq!(
            gs_crouch.fighters[1].hp, hp_crouch,
            "Low attack 2_LK must be blocked by crouching guard"
        );
        assert_eq!(gs_crouch.fighters[1].action_id, universal_action::BLOCK_LOW);

        // 3. Same-frame strike trade resolves symmetrically
        let mut gs_trade = GameState::new_match(1, 1);
        gs_trade.fighters[0].position.x = -40_000;
        gs_trade.fighters[1].position.x = 40_000;
        run_frames(&mut gs_trade, 1, input_bits::LP, input_bits::LP);
        run_frames(&mut gs_trade, 6, 0, 0);
        assert!(gs_trade.fighters[0].hp < gs_trade.fighters[0].max_hp);
        assert!(gs_trade.fighters[1].hp < gs_trade.fighters[1].max_hp);
        assert_eq!(gs_trade.fighters[0].hp, gs_trade.fighters[1].hp);
    }

    #[test]
    fn throw_connect_9f_tech_window_and_throw_invulnerability() {
        // 1. Unteched throw connects after 9f tech window and deals damage + knockdown
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -35_000;
        gs.fighters[1].position.x = 35_000;
        let hp0 = gs.fighters[1].hp;

        run_frames(&mut gs, 1, input_bits::MACRO_THROW, 0);
        assert_eq!(gs.fighters[0].action_id, universal_action::THROW_STARTUP);
        // Active on frame 6 -> enters 9f tech window
        run_frames(&mut gs, 6, 0, 0);
        assert_eq!(gs.fighters[1].action_id, sim_action::THROWN);
        assert!(gs.fighters[1].throw_tech_timer > 0);
        assert_eq!(gs.fighters[1].hp, hp0); // Damage waits until tech window expires

        // Let the remaining tech window expire -> throw completes!
        run_frames(&mut gs, 10, 0, 0);
        assert_eq!(gs.fighters[1].hp, hp0 - 1_200);
        assert_eq!(gs.fighters[1].action_id, universal_action::KNOCKDOWN);

        // 2. Teching on frame 5 of the 9f tech window breaks the throw with 0 damage
        let mut gs_tech = GameState::new_match(1, 3);
        gs_tech.fighters[0].position.x = -35_000;
        gs_tech.fighters[1].position.x = 35_000;
        let hp_t = gs_tech.fighters[1].hp;

        run_frames(&mut gs_tech, 1, input_bits::MACRO_THROW, 0);
        run_frames(&mut gs_tech, 8, 0, 0); // inside 9f tech window
        assert_eq!(gs_tech.fighters[1].action_id, sim_action::THROWN);
        let tech_snap = run_frames(&mut gs_tech, 1, 0, input_bits::LP | input_bits::LK);
        assert_eq!(tech_snap.fighters[0].action_id, sim_action::THROW_TECH);
        assert_eq!(tech_snap.fighters[1].action_id, sim_action::THROW_TECH);
        assert_eq!(tech_snap.fighters[1].hp, hp_t);
        assert!(
            tech_snap.sfx_events[..tech_snap.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::ThrowTech as u16)
        );

        // 3. Throw invulnerability during blockstun prevents throw connect
        let mut gs_inv = GameState::new_match(1, 3);
        gs_inv.fighters[0].position.x = -35_000;
        gs_inv.fighters[1].position.x = 35_000;
        gs_inv.fighters[1].action_id = universal_action::BLOCK_HIGH;
        gs_inv.fighters[1].stun_remaining = 20;
        run_frames(&mut gs_inv, 1, input_bits::MACRO_THROW, 0);
        run_frames(&mut gs_inv, 10, 0, 0);
        assert_ne!(gs_inv.fighters[1].action_id, sim_action::THROWN);
    }

    #[test]
    fn kinetic_guard_drains_exact_half_cell_per_second() {
        let mut gs = GameState::new_match(1, 3);
        assert_eq!(
            gs.fighters[0].overclock_millicells,
            OVERCLOCK_MAX_MILLICELLS
        );

        // Hold Kinetic Guard (MP + MK) for exactly 60 frames (1.0 second).
        for f in 1..=60u64 {
            let p1 = InputPacket::new(f, 0, input_bits::MP | input_bits::MK);
            let p2 = InputPacket::new(f, 1, 0);
            step(&mut gs, [p1, p2]);
        }

        // Exact 0.5 cells/sec = 500 milli-cells drained over 60 frames -> 5500 remaining.
        assert_eq!(gs.fighters[0].overclock_millicells, 5_500);
    }

    #[test]
    fn perfect_deflect_2f_window_restores_overclock_and_freezes_11f() {
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -40_000;
        gs.fighters[1].position.x = 40_000;
        gs.fighters[1].overclock_millicells = 3_000;

        // P1 starts 5_LP (startup 4f -> active on frame 5).
        // P2 presses Kinetic Guard on frame 4 so frame 5 is Kinetic Guard frame 2 (inside 2f window!).
        run_frames(&mut gs, 1, input_bits::LP, 0);
        run_frames(&mut gs, 2, 0, 0);
        run_frames(&mut gs, 1, 0, input_bits::MACRO_PARRY);
        let snap = run_frames(&mut gs, 1, 0, input_bits::MACRO_PARRY);

        assert_eq!(
            snap.fighters[1].action_id,
            universal_action::PERFECT_DEFLECT
        );
        assert_eq!(snap.fighters[0].hitstop_remaining, 11);
        assert_eq!(snap.fighters[1].hitstop_remaining, 11);
        assert!(
            snap.fighters[1].overclock_millicells
                >= 3_000 + PERFECT_DEFLECT_RESTORE_MILLICELLS - 20
        );
        assert!(
            snap.sfx_events[..snap.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::PerfectDeflectClang as u16)
        );
    }

    #[test]
    fn overclock_depletion_triggers_thermal_meltdown_plus4_blockstun_chip_and_82f_lockout() {
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].overclock_millicells = 1_000;

        let p1 = InputPacket::new(1, 0, input_bits::MACRO_BREACH);
        let p2 = InputPacket::new(1, 1, 0);
        let snap = step(&mut gs, [p1, p2]);

        assert_eq!(snap.fighters[0].overclock_millicells, 0);
        assert_eq!(snap.fighters[0].in_meltdown, 1);
        assert_eq!(snap.fighters[0].meltdown_timer, MELTDOWN_DURATION_FRAMES);
        assert!(snap.sfx_event_count >= 2);

        // Verify +4f extra blockstun in Meltdown vs normal guard
        let mut gs_norm = GameState::new_match(1, 3);
        gs_norm.fighters[0].position.x = -40_000;
        gs_norm.fighters[1].position.x = 40_000;
        run_frames(&mut gs_norm, 1, input_bits::LP, input_bits::RIGHT);
        run_frames(&mut gs_norm, 4, 0, input_bits::RIGHT);
        let norm_blockstun = gs_norm.fighters[1].stun_remaining;

        let mut gs_melt = GameState::new_match(1, 3);
        gs_melt.fighters[0].position.x = -40_000;
        gs_melt.fighters[1].position.x = 40_000;
        gs_melt.fighters[1].in_meltdown = 1;
        gs_melt.fighters[1].meltdown_timer = 500;
        run_frames(&mut gs_melt, 1, input_bits::LP, input_bits::RIGHT);
        run_frames(&mut gs_melt, 4, 0, input_bits::RIGHT);
        let melt_blockstun = gs_melt.fighters[1].stun_remaining;
        assert_eq!(melt_blockstun, norm_blockstun + 4);

        // Verify Corner Meltdown Breach Impact triggers 82f System Lockout
        let mut gs_lock = GameState::new_match(1, 3);
        gs_lock.fighters[1].position.x = STAGE_HALF_WIDTH_FIXED;
        gs_lock.fighters[0].position.x = STAGE_HALF_WIDTH_FIXED - 80_000;
        gs_lock.fighters[1].in_meltdown = 1;
        gs_lock.fighters[1].meltdown_timer = 400;
        run_frames(&mut gs_lock, 1, input_bits::MACRO_BREACH, input_bits::RIGHT);
        // Breach Impact has 26f startup -> active frame 27
        let mut locked = false;
        for _ in 0..32 {
            let s = run_frames(&mut gs_lock, 1, 0, input_bits::RIGHT);
            if s.fighters[1].action_id == universal_action::SYSTEM_LOCKOUT {
                assert_eq!(gs_lock.fighters[1].stun_remaining, SYSTEM_LOCKOUT_FRAMES);
                locked = true;
                break;
            }
        }
        assert!(
            locked,
            "Corner Meltdown Breach Impact must trigger 82f System Lockout"
        );
    }

    #[test]
    fn penance_meter_gain_and_level_1_to_3_super_activation_and_critical_rite() {
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -45_000;
        gs.fighters[1].position.x = 45_000;
        gs.fighters[0].penance_millistocks = PENANCE_MAX_MILLISTOCKS;
        // Put Vex-09 below 25% HP to test Critical Rite (4,500 dmg) on Level 3 Super!
        gs.fighters[0].hp = 2_000;
        let p2_hp_before = gs.fighters[1].hp;

        // Input 214214_K for Level 3 Execution Rite (costs 3,000 milli-stocks)
        run_frames(&mut gs, 1, input_bits::DOWN, 0);
        run_frames(&mut gs, 1, input_bits::LEFT, 0);
        run_frames(&mut gs, 1, input_bits::DOWN, 0);
        let activate_snap = run_frames(&mut gs, 1, input_bits::LEFT | input_bits::HK, 0);

        assert_eq!(activate_snap.fighters[0].penance_millistocks, 0);
        assert!(
            activate_snap.sfx_events[..activate_snap.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::SuperActivateL3 as u16)
        );

        // Advance past super freeze (26f) + startup (8f) to verify Critical Rite damage (4,500)
        run_frames(&mut gs, 40, 0, 0);
        assert_eq!(p2_hp_before - gs.fighters[1].hp, 4_500);
    }

    #[test]
    fn surge_dash_raw_and_cancel_and_ex_overclock_special() {
        let mut gs = GameState::new_match(1, 3);
        // Raw Surge Dash consumes 1,000 milli-cells and grants +4 advantage buff
        run_frames(&mut gs, 1, input_bits::MACRO_DASH, 0);
        assert_eq!(gs.fighters[0].action_id, universal_action::SURGE_DASH);
        assert_eq!(gs.fighters[0].overclock_millicells, 5_000);
        assert_eq!(gs.fighters[0].surge_dash_buff, 1);

        // EX Overclock Special (236 + 2P) consumes 2,000 milli-cells
        let mut gs_ex = GameState::new_match(1, 3);
        run_frames(&mut gs_ex, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_ex, 1, input_bits::DOWN | input_bits::RIGHT, 0);
        run_frames(
            &mut gs_ex,
            1,
            input_bits::RIGHT | input_bits::LP | input_bits::MP,
            0,
        );
        assert_eq!(gs_ex.fighters[0].overclock_millicells, 4_000);
    }

    #[test]
    fn parse_real_vex09_and_kiln4_fighter_yaml_and_step() {
        let vex_yaml = include_str!("../../../data/fighters/vex-09/fighter.yaml");
        let kiln_yaml = include_str!("../../../data/fighters/kiln-4/fighter.yaml");

        let vex = FighterMoveset::parse_yaml(vex_yaml).expect("vex-09 fighter.yaml must parse");
        let kiln = FighterMoveset::parse_yaml(kiln_yaml).expect("kiln-4 fighter.yaml must parse");

        assert_eq!(vex.fighter_id, 1);
        assert_eq!(vex.max_hp, 10_000);
        assert_eq!(vex.jump_arc_frames, 44);
        assert!(vex.move_count >= 5);

        assert_eq!(kiln.fighter_id, 3);
        assert_eq!(kiln.max_hp, 11_500);
        assert_eq!(kiln.jump_arc_frames, 45);
        assert!(kiln.move_count >= 4);

        let mut gs = GameState::new_match_with_movesets(&vex, &kiln);
        for frame in 1..=120u64 {
            let p1 = InputPacket::new(
                frame,
                0,
                if frame % 10 == 0 {
                    input_bits::LP
                } else {
                    input_bits::RIGHT
                },
            );
            let p2 = InputPacket::new(
                frame,
                1,
                if frame % 15 == 0 {
                    input_bits::LP
                } else {
                    input_bits::LEFT
                },
            );
            let snap = step_with_movesets(&mut gs, [p1, p2], [&vex, &kiln]);
            assert_ne!(snap.checksum, 0);
        }
    }

    #[test]
    fn meltdown_chip_damage_and_600f_recovery() {
        // Without Meltdown: guarded Arc Bolt deals 0 chip damage
        let mut gs_safe = GameState::new_match(1, 3);
        gs_safe.fighters[0].position.x = -60_000;
        gs_safe.fighters[1].position.x = 60_000;
        let hp_safe = gs_safe.fighters[1].hp;
        run_frames(&mut gs_safe, 1, input_bits::DOWN, input_bits::RIGHT);
        run_frames(
            &mut gs_safe,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::RIGHT,
        );
        run_frames(
            &mut gs_safe,
            1,
            input_bits::RIGHT | input_bits::LP,
            input_bits::RIGHT,
        );
        run_frames(&mut gs_safe, 20, 0, input_bits::RIGHT);
        assert_eq!(gs_safe.fighters[1].hp, hp_safe);

        // With Meltdown: guarded Arc Bolt deals chip damage (100)
        let mut gs_chip = GameState::new_match(1, 3);
        gs_chip.fighters[0].position.x = -60_000;
        gs_chip.fighters[1].position.x = 60_000;
        gs_chip.fighters[1].in_meltdown = 1;
        gs_chip.fighters[1].meltdown_timer = MELTDOWN_DURATION_FRAMES;
        let hp_chip = gs_chip.fighters[1].hp;
        run_frames(&mut gs_chip, 1, input_bits::DOWN, input_bits::RIGHT);
        run_frames(
            &mut gs_chip,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::RIGHT,
        );
        run_frames(
            &mut gs_chip,
            1,
            input_bits::RIGHT | input_bits::LP,
            input_bits::RIGHT,
        );
        run_frames(&mut gs_chip, 20, 0, input_bits::RIGHT);
        assert_eq!(gs_chip.fighters[1].hp, hp_chip - 100);

        // Full 600-frame Meltdown cooldown restores Overclock Core to 6,000
        let mut gs_rec = GameState::new_match(1, 3);
        gs_rec.fighters[0].overclock_millicells = 0;
        gs_rec.fighters[0].in_meltdown = 1;
        gs_rec.fighters[0].meltdown_timer = MELTDOWN_DURATION_FRAMES;
        run_frames(&mut gs_rec, u64::from(MELTDOWN_DURATION_FRAMES) - 1, 0, 0);
        assert_eq!(gs_rec.fighters[0].in_meltdown, 1);
        run_frames(&mut gs_rec, 1, 0, 0);
        assert_eq!(gs_rec.fighters[0].in_meltdown, 0);
        assert_eq!(
            gs_rec.fighters[0].overclock_millicells,
            OVERCLOCK_MAX_MILLICELLS
        );
    }

    #[test]
    fn surge_dash_cancel_costs_3_cells_and_combo_scaling_and_penance_persist() {
        // Test Surge Dash Cancel (3,000 milli-cells) from 5_LP hit
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -40_000;
        gs.fighters[1].position.x = 40_000;
        run_frames(&mut gs, 1, input_bits::LP, 0);
        // Hit connects on frame 5 (action_frame 5), followed by 7f hitstop
        run_frames(&mut gs, 11, 0, 0);
        assert_eq!(gs.fighters[0].move_hit_state, 1);
        assert_eq!(gs.fighters[0].combo_count, 1);
        let oc_before = gs.fighters[0].overclock_millicells;
        run_frames(&mut gs, 1, input_bits::MACRO_DASH, 0);
        assert_eq!(gs.fighters[0].action_id, universal_action::SURGE_DASH);
        assert_eq!(gs.fighters[0].overclock_millicells, oc_before - 3_000);

        // Multi-hit cancel combo: 5_LP (300 dmg) -> 5_LP (90% = 270 dmg)
        let mut gs_combo = GameState::new_match(1, 3);
        gs_combo.fighters[0].position.x = -38_000;
        gs_combo.fighters[1].position.x = 38_000;
        let hp0 = gs_combo.fighters[1].hp;
        run_frames(&mut gs_combo, 1, input_bits::LP, 0);
        // Wait for hit 1 + hitstop
        for _ in 0..15 {
            run_frames(&mut gs_combo, 1, 0, 0);
            if gs_combo.fighters[0].move_hit_state == 1
                && gs_combo.fighters[0].hitstop_remaining == 0
            {
                break;
            }
        }
        assert_eq!(hp0 - gs_combo.fighters[1].hp, 300);
        // Cancel into second 5_LP
        run_frames(&mut gs_combo, 1, input_bits::LP, 0);
        run_frames(&mut gs_combo, 8, 0, 0);
        assert_eq!(gs_combo.fighters[0].combo_count, 2);
        assert_eq!(hp0 - gs_combo.fighters[1].hp, 300 + 270);

        // Penance Super Gauge persists across round boundaries (GDD §4.3)
        let mut gs_round = GameState::new_match(1, 3);
        gs_round.fighters[0].penance_millistocks = 2_400;
        gs_round.fighters[0].hp = 1_500;
        gs_round.fighters[0].overclock_millicells = 500;
        gs_round.start_next_round(default_moveset(1), default_moveset(3));
        assert_eq!(gs_round.round_number, 2);
        assert_eq!(gs_round.fighters[0].penance_millistocks, 2_400);
        assert_eq!(gs_round.fighters[0].hp, gs_round.fighters[0].max_hp);
        assert_eq!(
            gs_round.fighters[0].overclock_millicells,
            OVERCLOCK_MAX_MILLICELLS
        );
    }

    #[test]
    fn level1_and_level2_penance_supers_and_kiln4_armor_and_command_grab() {
        // Level 1 Redline Protocol (236236_P -> 1,000 mS)
        let mut gs_l1 = GameState::new_match(1, 3);
        gs_l1.fighters[0].penance_millistocks = 1_000;
        run_frames(&mut gs_l1, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_l1, 1, input_bits::RIGHT, 0);
        run_frames(&mut gs_l1, 1, input_bits::DOWN, 0);
        let snap_l1 = run_frames(&mut gs_l1, 1, input_bits::RIGHT | input_bits::LP, 0);
        assert_eq!(snap_l1.fighters[0].penance_millistocks, 0);
        assert!(
            snap_l1.sfx_events[..snap_l1.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::SuperActivateL1 as u16)
        );

        // Level 2 Augment Override (214214_P -> 2,000 mS)
        let mut gs_l2 = GameState::new_match(1, 3);
        gs_l2.fighters[0].penance_millistocks = 2_000;
        run_frames(&mut gs_l2, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_l2, 1, input_bits::LEFT, 0);
        run_frames(&mut gs_l2, 1, input_bits::DOWN, 0);
        let snap_l2 = run_frames(&mut gs_l2, 1, input_bits::LEFT | input_bits::MP, 0);
        assert_eq!(snap_l2.fighters[0].penance_millistocks, 0);
        assert!(
            snap_l2.sfx_events[..snap_l2.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::SuperActivateL2 as u16)
        );

        // Breach Impact absorbs a strike with its 2-hit armor without entering hitstun
        let mut gs_arm = GameState::new_match(1, 3);
        gs_arm.fighters[0].position.x = -40_000;
        gs_arm.fighters[1].position.x = 40_000;
        run_frames(&mut gs_arm, 1, input_bits::LP, input_bits::MACRO_BREACH);
        assert_eq!(gs_arm.fighters[1].armor_remaining, 2);
        run_frames(&mut gs_arm, 5, 0, 0);
        assert_eq!(gs_arm.fighters[1].armor_remaining, 1);
        assert_eq!(
            gs_arm.fighters[1].action_id,
            universal_action::BREACH_IMPACT
        );

        // Kiln-4 360_P Smelter Press command throw is untechable and deals 2,600 damage
        let mut gs_cmd = GameState::new_match(3, 1);
        gs_cmd.fighters[0].position.x = -38_000;
        gs_cmd.fighters[1].position.x = 38_000;
        let hp_before = gs_cmd.fighters[1].hp;
        run_frames(&mut gs_cmd, 1, input_bits::RIGHT, 0);
        run_frames(&mut gs_cmd, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_cmd, 1, input_bits::LEFT, 0);
        run_frames(&mut gs_cmd, 1, input_bits::UP | input_bits::LP, 0);
        // Even if defender mashes Throw during active frames, command throw is untechable!
        run_frames(&mut gs_cmd, 8, 0, input_bits::MACRO_THROW);
        assert_eq!(hp_before - gs_cmd.fighters[1].hp, 2_600);
        assert_eq!(gs_cmd.fighters[1].action_id, universal_action::KNOCKDOWN);
    }

    #[test]
    fn kinetic_guard_reduces_pushback_30_percent_and_pushboxes_never_overlap_in_corner() {
        // Compare pushback on normal guard vs Kinetic Guard
        let mut gs_norm = GameState::new_match(1, 3);
        gs_norm.fighters[0].position.x = -40_000;
        gs_norm.fighters[1].position.x = 40_000;
        run_frames(&mut gs_norm, 1, input_bits::MP, input_bits::RIGHT);
        run_frames(&mut gs_norm, 6, 0, input_bits::RIGHT);
        let pb_norm = gs_norm.fighters[1].pushback_vx.abs();

        let mut gs_kg = GameState::new_match(1, 3);
        gs_kg.fighters[0].position.x = -40_000;
        gs_kg.fighters[1].position.x = 40_000;
        // Start Kinetic Guard early so frame 7 is beyond 2f Perfect Deflect window
        run_frames(&mut gs_kg, 1, input_bits::MP, input_bits::MACRO_PARRY);
        run_frames(&mut gs_kg, 6, 0, input_bits::MACRO_PARRY);
        let pb_kg = gs_kg.fighters[1].pushback_vx.abs();

        assert!(pb_norm > 0);
        assert_eq!(pb_kg, (pb_norm as i64 * 7_000 / 10_000) as i32);

        // Pushbox separation in right corner keeps fighters non-overlapping
        let mut gs_corner = GameState::new_match(1, 3);
        gs_corner.fighters[0].position.x = STAGE_HALF_WIDTH_FIXED;
        gs_corner.fighters[1].position.x = STAGE_HALF_WIDTH_FIXED;
        run_frames(&mut gs_corner, 1, 0, 0);
        assert!(
            !gs_corner.fighters[0]
                .pushbox
                .intersects(&gs_corner.fighters[1].pushbox),
            "Corner pushboxes must separate cleanly"
        );
    }

    #[test]
    fn thousand_ticks_are_bit_for_bit_identical() {
        let mut a = GameState::new_match(1, 3);
        let mut b = GameState::new_match(1, 3);

        for frame in 1..=1_000u64 {
            let p1_bits = match frame % 12 {
                0..=3 => input_bits::RIGHT,
                4..=5 => input_bits::MP | input_bits::MK,
                6 => input_bits::UP | input_bits::RIGHT,
                7..=9 => input_bits::LEFT,
                10 => input_bits::DOWN | input_bits::LK,
                _ => input_bits::MACRO_BREACH,
            };
            let p2_bits = match frame % 10 {
                0..=4 => input_bits::LEFT,
                5..=6 => input_bits::RIGHT | input_bits::LP,
                7 => input_bits::UP,
                _ => input_bits::MACRO_DASH,
            };
            let inputs = [
                InputPacket::new(frame, 0, p1_bits),
                InputPacket::new(frame, 1, p2_bits),
            ];
            let sa = step(&mut a, inputs);
            let sb = step(&mut b, inputs);
            assert_eq!(sa.checksum, sb.checksum, "Diverged at frame {frame}");
        }

        assert_eq!(a, b);
        assert_eq!(a.checksum, b.checksum);
    }
}
