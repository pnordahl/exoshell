#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]
#![deny(missing_docs)]

//! **EXOSHELL** deterministic 60 FPS combat simulation core (`WS1`).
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
pub mod projectile;
pub mod sim;
pub mod state;

pub use fixed::FixedQ16;
pub use moves::{
    AirMoveBehavior, Box2DLocal, BoxKeyframe, CancelWindow, FighterMoveset, HitHeight, InputMotion,
    InvulnKind, InvulnWindow, MAX_BOX_KEYFRAMES, MAX_CANCEL_TARGETS, MAX_CANCEL_WINDOWS,
    MAX_FIGHTER_MOVES, MAX_INVULN_WINDOWS, MoveCategory, MoveDef, MovesetParseError, NO_MOVE_INDEX,
    ProjectileSpawnKind, default_moveset,
};
pub use projectile::{
    ARC_BOLT_EX_SECOND_BOLT_DELAY, ARC_BOLT_EX_SPEED_FIXED, ARC_BOLT_MAX_FRAMES,
    ARC_BOLT_SPEED_FIXED, MAX_PROJECTILES, MAX_SURVEY_TRAPS_PER_FIGHTER, ProjectileEntity,
    ProjectileKind, ProjectilePhase, SCANLINE_BEAM_ACTIVE_FRAMES, SURVEY_TRAP_BLAST_FRAMES,
    SURVEY_TRAP_BLAST_HALF_WIDTH, SURVEY_TRAP_BLAST_HEIGHT, SURVEY_TRAP_COUNTDOWN_FRAMES,
    SURVEY_TRAP_DEPLOY_OFFSET_X, SURVEY_TRAP_DEPLOY_Y, THERMAL_VENT_DURATION_FRAMES,
    THERMAL_VENT_HIT_COOLDOWN_FRAMES, projectile_flags,
};
pub use sim::{step, step_with_movesets};
pub use state::{
    AIR_SPECIAL_LANDING_CONNECT_FRAMES, AIR_SPECIAL_LANDING_WHIFF_FRAMES,
    AIR_SPECIAL_MIN_HEIGHT_FIXED, DIVE_EX_SPEED_FIXED, DIVE_SPEED_FIXED, FighterState, GameState,
    MAX_GAME_STATE_BYTES, STAGE_HALF_WIDTH_FIXED, SUPER_FREEZE_CRITICAL_RITE_FRAMES,
    SUPER_FREEZE_L1_FRAMES, SUPER_FREEZE_L2_FRAMES, SUPER_FREEZE_L3_FRAMES,
    SUPER_FREEZE_SEVERITY_CRITICAL, SUPER_FREEZE_SEVERITY_L1, SUPER_FREEZE_SEVERITY_L2,
    SUPER_FREEZE_SEVERITY_L3, SYSTEM_LOCKOUT_FRAMES, SuperFreezeCameraHook, SuperFreezeSnapshotCue,
    SuperFreezeTier, THROW_TECH_WINDOW_FRAMES, decode_super_freeze_from_snapshot, sim_action,
};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    use exoshell_contracts::{
        FIXED_ONE, FacingDirection, InputPacket, MELTDOWN_DURATION_FRAMES,
        OVERCLOCK_MAX_MILLICELLS, OVERRIDE_MAX_MILLISTOCKS, PERFECT_DEFLECT_RESTORE_MILLICELLS,
        SfxCueId, input_bits, universal_action,
    };

    fn run_frames(
        gs: &mut GameState,
        count: u64,
        p1: u16,
        p2: u16,
    ) -> exoshell_contracts::FrameSnapshot {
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
    fn override_meter_gain_and_level_1_to_3_super_activation_and_critical_flatline() {
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -45_000;
        gs.fighters[1].position.x = 45_000;
        gs.fighters[0].override_millistocks = OVERRIDE_MAX_MILLISTOCKS;
        // Put Vex-09 below 25% HP to test Critical Flatline (4,500 dmg) on Level 3 Super!
        gs.fighters[0].hp = 2_000;
        let p2_hp_before = gs.fighters[1].hp;

        // Input 214214_K for Level 3 Flatline (costs 3,000 milli-stocks)
        run_frames(&mut gs, 1, input_bits::DOWN, 0);
        run_frames(&mut gs, 1, input_bits::LEFT, 0);
        run_frames(&mut gs, 1, input_bits::DOWN, 0);
        let activate_snap = run_frames(&mut gs, 1, input_bits::LEFT | input_bits::HK, 0);

        assert_eq!(activate_snap.fighters[0].override_millistocks, 0);
        assert!(
            activate_snap.sfx_events[..activate_snap.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::SuperActivateL3 as u16)
        );

        // Advance past super freeze (26f) + startup (8f) to verify Critical Flatline damage (4,500)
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
    fn surge_dash_cancel_costs_3_cells_and_combo_scaling_and_override_persist() {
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

        // Override Super Gauge persists across round boundaries (GDD §4.3)
        let mut gs_round = GameState::new_match(1, 3);
        gs_round.fighters[0].override_millistocks = 2_400;
        gs_round.fighters[0].hp = 1_500;
        gs_round.fighters[0].overclock_millicells = 500;
        gs_round.start_next_round(default_moveset(1), default_moveset(3));
        assert_eq!(gs_round.round_number, 2);
        assert_eq!(gs_round.fighters[0].override_millistocks, 2_400);
        assert_eq!(gs_round.fighters[0].hp, gs_round.fighters[0].max_hp);
        assert_eq!(
            gs_round.fighters[0].overclock_millicells,
            OVERCLOCK_MAX_MILLICELLS
        );
    }

    #[test]
    fn level1_and_level2_override_supers_and_kiln4_armor_and_command_grab() {
        // Level 1 Flashpoint (236236_P -> 1,000 mS)
        let mut gs_l1 = GameState::new_match(1, 3);
        gs_l1.fighters[0].override_millistocks = 1_000;
        run_frames(&mut gs_l1, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_l1, 1, input_bits::RIGHT, 0);
        run_frames(&mut gs_l1, 1, input_bits::DOWN, 0);
        let snap_l1 = run_frames(&mut gs_l1, 1, input_bits::RIGHT | input_bits::LP, 0);
        assert_eq!(snap_l1.fighters[0].override_millistocks, 0);
        assert!(
            snap_l1.sfx_events[..snap_l1.sfx_event_count as usize]
                .iter()
                .any(|e| e.sound_cue_id == SfxCueId::SuperActivateL1 as u16)
        );

        // Level 2 Root Override (214214_P -> 2,000 mS)
        let mut gs_l2 = GameState::new_match(1, 3);
        gs_l2.fighters[0].override_millistocks = 2_000;
        run_frames(&mut gs_l2, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_l2, 1, input_bits::LEFT, 0);
        run_frames(&mut gs_l2, 1, input_bits::DOWN, 0);
        let snap_l2 = run_frames(&mut gs_l2, 1, input_bits::LEFT | input_bits::MP, 0);
        assert_eq!(snap_l2.fighters[0].override_millistocks, 0);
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

    // -----------------------------------------------------------------------
    // Phase 2 Tests: Projectiles, Ground Hazards, Scanlines, Traps, Air Specials,
    // Rekka/Phase Drift, and L1-L3 Super Freeze Camera Hooks
    // -----------------------------------------------------------------------

    fn input_qcf_p(gs: &mut GameState, p1_btn: u16) -> exoshell_contracts::FrameSnapshot {
        run_frames(gs, 1, input_bits::DOWN, 0);
        run_frames(gs, 1, input_bits::DOWN | input_bits::RIGHT, 0);
        run_frames(gs, 1, input_bits::RIGHT | p1_btn, 0)
    }

    fn input_qcb_p(gs: &mut GameState, p1_btn: u16) -> exoshell_contracts::FrameSnapshot {
        run_frames(gs, 1, input_bits::DOWN, 0);
        run_frames(gs, 1, input_bits::DOWN | input_bits::LEFT, 0);
        run_frames(gs, 1, input_bits::LEFT | p1_btn, 0)
    }

    #[test]
    fn arc_bolt_normal_travel_clash_and_ex_double_piercing_bolts() {
        // 1. Standard Arc Bolt travels across stage and hits opponent at long range
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].position.x = -4 * FIXED_ONE;
        gs.fighters[1].position.x = 4 * FIXED_ONE;
        let hp0 = gs.fighters[1].hp;

        input_qcf_p(&mut gs, input_bits::LP);
        // Startup is 14f -> spawns ArcBolt on action_frame 15 (14 frames later)
        run_frames(&mut gs, 14, 0, 0);
        assert_eq!(
            gs.count_projectiles_by_kind(0, ProjectileKind::ArcBolt),
            1,
            "Arc Bolt entity must spawn on active frame"
        );
        let spawn_x = gs.projectiles[0].position.x;
        let snap_mid = run_frames(&mut gs, 5, 0, 0);
        assert!(
            gs.projectiles[0].position.x > spawn_x,
            "Arc Bolt must travel horizontally toward opponent"
        );
        assert!(
            snap_mid.fighters[0].active_hitbox_count >= 1,
            "Active Arc Bolt hitbox must mirror into FrameSnapshot"
        );

        // Wait for Arc Bolt to traverse remaining distance and hit P2
        run_frames(&mut gs, 45, 0, 0);
        assert_eq!(hp0 - gs.fighters[1].hp, 700);
        assert_eq!(gs.count_projectiles_by_kind(0, ProjectileKind::ArcBolt), 0);

        // 2. Mutual Arc Bolt vs Arc Bolt clash cancels both projectiles
        let mut gs_clash = GameState::new_match(1, 1);
        gs_clash.fighters[0].position.x = -3 * FIXED_ONE;
        gs_clash.fighters[1].position.x = 3 * FIXED_ONE;
        run_frames(&mut gs_clash, 1, input_bits::DOWN, input_bits::DOWN);
        run_frames(
            &mut gs_clash,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::DOWN | input_bits::LEFT,
        );
        run_frames(
            &mut gs_clash,
            1,
            input_bits::RIGHT | input_bits::LP,
            input_bits::LEFT | input_bits::LP,
        );
        run_frames(&mut gs_clash, 14, 0, 0);
        assert_eq!(gs_clash.active_projectile_count(), 2);
        run_frames(&mut gs_clash, 30, 0, 0);
        assert_eq!(
            gs_clash.active_projectile_count(),
            0,
            "Opposing Arc Bolts must mutually clash and cancel"
        );
        assert_eq!(gs_clash.fighters[0].hp, gs_clash.fighters[0].max_hp);
        assert_eq!(gs_clash.fighters[1].hp, gs_clash.fighters[1].max_hp);

        // 3. EX Arc Bolt fires two consecutive piercing bolts that pierce normal Arc Bolt & hit twice
        let mut gs_ex = GameState::new_match(1, 1);
        gs_ex.fighters[0].position.x = -3 * FIXED_ONE;
        gs_ex.fighters[1].position.x = 3 * FIXED_ONE;
        let hp_ex = gs_ex.fighters[1].hp;
        run_frames(&mut gs_ex, 1, input_bits::DOWN, input_bits::DOWN);
        run_frames(
            &mut gs_ex,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::DOWN | input_bits::LEFT,
        );
        run_frames(
            &mut gs_ex,
            1,
            input_bits::RIGHT | input_bits::LP | input_bits::MP,
            input_bits::LEFT | input_bits::LP,
        );
        run_frames(&mut gs_ex, 15, 0, 0);
        assert_eq!(
            gs_ex.count_projectiles_by_kind(0, ProjectileKind::ArcBolt),
            2,
            "EX Arc Bolt must spawn 2 consecutive bolts"
        );
        run_frames(&mut gs_ex, 45, 0, 0);
        assert!(
            gs_ex.fighters[1].hp < hp_ex,
            "EX piercing Arc Bolts must pierce normal Arc Bolt and connect"
        );
        assert_eq!(gs_ex.fighters[0].combo_count, 2);
    }

    #[test]
    fn thermal_vent_ground_heat_lasts_exact_45_frames_hits_grounded_misses_air_and_incinerates() {
        // 1. Exact 45-frame active ground fire hazard duration
        let mut gs = GameState::new_match(3, 1);
        gs.fighters[0].position.x = -4 * FIXED_ONE;
        gs.fighters[1].position.x = 4 * FIXED_ONE;

        input_qcf_p(&mut gs, input_bits::LP);
        // Thermal Vent startup is 16f -> spawns on action_frame 17 (16 frames later)
        run_frames(&mut gs, 16, 0, 0);
        assert_eq!(
            gs.count_projectiles_by_kind(0, ProjectileKind::ThermalVent),
            1
        );
        let mut active_ticks = 1u16; // spawn tick counts as active frame 1
        while gs.count_projectiles_by_kind(0, ProjectileKind::ThermalVent) > 0 && active_ticks < 60
        {
            run_frames(&mut gs, 1, 0, 0);
            if gs.count_projectiles_by_kind(0, ProjectileKind::ThermalVent) > 0 {
                active_ticks += 1;
            }
        }
        assert_eq!(
            active_ticks, THERMAL_VENT_DURATION_FRAMES,
            "Thermal Vent ground fire must remain active for exact 45 frames"
        );

        // 2. Ground fire hits grounded opponent walking into it, but misses jumping opponent
        let mut gs_walk = GameState::new_match(3, 1);
        gs_walk.fighters[0].position.x = -2 * FIXED_ONE;
        gs_walk.fighters[1].position.x = 0;
        input_qcf_p(&mut gs_walk, input_bits::LP);
        run_frames(&mut gs_walk, 16, 0, 0);
        assert_eq!(
            gs_walk.count_projectiles_by_kind(0, ProjectileKind::ThermalVent),
            1
        );
        let hp_after_cast = gs_walk.fighters[1].hp;
        // Walk P2 directly into the active ground fire pool
        run_frames(&mut gs_walk, 20, 0, input_bits::LEFT);
        assert!(
            gs_walk.fighters[1].hp < hp_after_cast,
            "Grounded opponent stepping into ThermalVent must take burn damage"
        );

        let mut gs_jump = GameState::new_match(3, 1);
        gs_jump.fighters[0].position.x = -2 * FIXED_ONE;
        gs_jump.fighters[1].position.x = -2 * FIXED_ONE + 98_304;
        gs_jump.fighters[1].position.y = FIXED_ONE;
        gs_jump.fighters[1].velocity.y = 12_000;
        input_qcf_p(&mut gs_jump, input_bits::LP);
        run_frames(&mut gs_jump, 16, 0, 0);
        let hp_air = gs_jump.fighters[1].hp;
        // While airborne above ground fire, GROUND_ONLY hazard must not hit
        gs_jump.fighters[1].position.y = 80_000;
        gs_jump.fighters[1].velocity.y = 8_000;
        run_frames(&mut gs_jump, 3, 0, 0);
        assert_eq!(
            gs_jump.fighters[1].hp, hp_air,
            "GROUND_ONLY ThermalVent must not hit airborne opponent"
        );

        // 3. Thermal Vent incinerates incoming enemy Arc Bolt
        let mut gs_inc = GameState::new_match(3, 1);
        gs_inc.fighters[0].position.x = -2 * FIXED_ONE;
        gs_inc.fighters[1].position.x = 2 * FIXED_ONE;
        let kiln_hp = gs_inc.fighters[0].hp;
        // P1 casts Thermal Vent, P2 casts Arc Bolt at the same time
        run_frames(&mut gs_inc, 1, input_bits::DOWN, input_bits::DOWN);
        run_frames(
            &mut gs_inc,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::DOWN | input_bits::LEFT,
        );
        run_frames(
            &mut gs_inc,
            1,
            input_bits::RIGHT | input_bits::LP,
            input_bits::LEFT | input_bits::LP,
        );
        run_frames(&mut gs_inc, 35, 0, 0);
        assert_eq!(
            gs_inc.fighters[0].hp, kiln_hp,
            "Thermal Vent must incinerate incoming Arc Bolt before it hits Kiln-4"
        );
        assert_eq!(
            gs_inc.count_projectiles_by_kind(1, ProjectileKind::ArcBolt),
            0
        );
    }

    #[test]
    fn scanline_beam_full_screen_and_survey_trap_120f_and_laser_detonation() {
        // 1. Scanline Beam hits instantly from full-screen distance (-6u to +6u)
        let mut gs_beam = GameState::new_match(4, 1);
        gs_beam.fighters[0].position.x = -6 * FIXED_ONE;
        gs_beam.fighters[1].position.x = 6 * FIXED_ONE;
        let hp_full = gs_beam.fighters[1].hp;

        input_qcf_p(&mut gs_beam, input_bits::LP);
        // Scanline Beam startup = 18f -> spawns scanline on frame 19 (18 frames later)
        run_frames(&mut gs_beam, 18, 0, 0);
        assert_eq!(
            gs_beam.count_projectiles_by_kind(0, ProjectileKind::ScanlineBeam),
            1
        );
        assert_eq!(
            hp_full - gs_beam.fighters[1].hp,
            850,
            "Scanline Beam scanline must hit full-screen opponent on active frame"
        );

        // 2. Survey Trap deploys floating drone and detonates after EXACT 120-frame countdown
        let mut gs_trap = GameState::new_match(4, 1);
        gs_trap.fighters[0].position.x = -3 * FIXED_ONE;
        // Place P2 right at the trap deployment X (-3u + 3u = 0)
        gs_trap.fighters[1].position.x = 0;
        let hp_trap = gs_trap.fighters[1].hp;

        input_qcb_p(&mut gs_trap, input_bits::LP);
        // Survey Trap startup = 16f -> deploys Armed drone on action_frame 17 (16 frames later)
        run_frames(&mut gs_trap, 16, 0, 0);
        assert_eq!(
            gs_trap.count_projectiles_by_kind(0, ProjectileKind::SurveyTrap),
            1
        );
        assert_eq!(gs_trap.projectiles[0].phase, ProjectilePhase::Armed);
        assert_eq!(
            gs_trap.projectiles[0].remaining_frames,
            SURVEY_TRAP_COUNTDOWN_FRAMES
        );
        assert_eq!(
            gs_trap.fighters[1].hp, hp_trap,
            "Armed Survey Trap must not damage before countdown finishes"
        );

        // 119 ticks later -> still Armed with 1 frame remaining
        run_frames(
            &mut gs_trap,
            u64::from(SURVEY_TRAP_COUNTDOWN_FRAMES) - 1,
            0,
            0,
        );
        assert_eq!(gs_trap.projectiles[0].phase, ProjectilePhase::Armed);
        assert_eq!(gs_trap.projectiles[0].remaining_frames, 1);
        assert_eq!(gs_trap.fighters[1].hp, hp_trap);

        // Tick 120 -> detonates and blasts P2!
        run_frames(&mut gs_trap, 1, 0, 0);
        assert_eq!(gs_trap.projectiles[0].phase, ProjectilePhase::Detonating);
        assert!(!gs_trap.projectiles[0].has_flag(projectile_flags::LASER_DETONATED));
        assert_eq!(
            hp_trap - gs_trap.fighters[1].hp,
            850,
            "Survey Trap must detonate on exact 120th countdown frame and deal blast damage"
        );

        // 3. Shooting an armed Survey Trap with Scanline Beam detonates it immediately!
        let mut gs_det = GameState::new_match(4, 1);
        gs_det.fighters[0].position.x = -3 * FIXED_ONE;
        gs_det.fighters[1].position.x = 0; // stands under trap, crouching under high? No, mid hits both
        input_qcb_p(&mut gs_det, input_bits::LP);
        // Wait for trap deployment (16f) + recovery (24f) so Kane is actionable again
        run_frames(&mut gs_det, 42, 0, 0);
        assert_eq!(gs_det.projectiles[0].phase, ProjectilePhase::Armed);
        assert!(
            gs_det.projectiles[0].remaining_frames > 60,
            "Trap must still have plenty of countdown left before laser trigger"
        );

        // Move P2 slightly under the trap (y = 0) and fire Scanline Beam
        let hp_before_laser = gs_det.fighters[1].hp;
        input_qcf_p(&mut gs_det, input_bits::LP);
        run_frames(&mut gs_det, 18, 0, 0);
        assert_eq!(
            gs_det.projectiles[0].phase,
            ProjectilePhase::Detonating,
            "Scanline Beam scanline must immediately detonate intersecting friendly Survey Trap"
        );
        assert!(
            gs_det.projectiles[0].has_flag(projectile_flags::LASER_DETONATED),
            "Laser-detonated trap must set LASER_DETONATED flag"
        );
        assert!(
            gs_det.fighters[1].hp < hp_before_laser,
            "Laser + detonated Survey Trap must connect on opponent"
        );
    }

    #[test]
    fn air_specials_dive_descent_momentum_halt_once_per_jump_and_landing_recovery() {
        // 1. NULL-0 Air Synapse Shredder (AIR_214_P): 45-degree dive descent + landing recovery
        let mut gs_null = GameState::new_match(2, 1);
        gs_null.fighters[0].position.x = -2 * FIXED_ONE;
        gs_null.fighters[1].position.x = 4 * FIXED_ONE;
        // Jump neutral and reach apex
        run_frames(&mut gs_null, 1, input_bits::UP, 0);
        run_frames(&mut gs_null, 14, 0, 0);
        assert!(gs_null.fighters[0].position.y >= AIR_SPECIAL_MIN_HEIGHT_FIXED);

        // Input AIR 214_P
        input_qcb_p(&mut gs_null, input_bits::LP);
        assert_eq!(gs_null.fighters[0].action_id, 2022);
        assert_eq!(gs_null.fighters[0].air_special_used, 1);
        // During startup frames, velocity is stalled at 0
        assert_eq!(
            gs_null.fighters[0].velocity,
            exoshell_contracts::Vec2Fixed::ZERO
        );

        // Advance past startup (11f) -> must dive at exact 45 degrees (vx == +DIVE_SPEED, vy == -DIVE_SPEED)
        run_frames(&mut gs_null, 11, 0, 0);
        assert_eq!(gs_null.fighters[0].velocity.x, DIVE_SPEED_FIXED);
        assert_eq!(gs_null.fighters[0].velocity.y, -DIVE_SPEED_FIXED);

        // Continue until touchdown -> enters air-special whiff landing recovery (10f)
        let mut landed = false;
        for _ in 0..30 {
            run_frames(&mut gs_null, 1, 0, 0);
            if gs_null.fighters[0].action_id == sim_action::LANDING {
                assert_eq!(
                    gs_null.fighters[0].landing_frames,
                    AIR_SPECIAL_LANDING_WHIFF_FRAMES
                );
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "Dive air special must transition cleanly to landing recovery"
        );

        // 2. OPTIC KANE Air Vector Drop (AIR_236_K): halts momentum during startup+active, falls on recovery
        let mut gs_kane = GameState::new_match(4, 1);
        gs_kane.fighters[0].position.x = -2 * FIXED_ONE;
        gs_kane.fighters[1].position.x = 4 * FIXED_ONE;
        run_frames(&mut gs_kane, 1, input_bits::UP | input_bits::RIGHT, 0);
        run_frames(&mut gs_kane, 14, 0, 0);
        let y_before = gs_kane.fighters[0].position.y;
        assert!(y_before > FIXED_ONE);

        // Input AIR 236_K (Vector Drop: startup 14, active 6, recovery 22)
        run_frames(&mut gs_kane, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_kane, 1, input_bits::DOWN | input_bits::RIGHT, 0);
        run_frames(&mut gs_kane, 1, input_bits::RIGHT | input_bits::LK, 0);
        assert_eq!(gs_kane.fighters[0].action_id, 4022);
        assert_eq!(gs_kane.fighters[0].air_special_used, 1);
        let y_halt = gs_kane.fighters[0].position.y;

        // Throughout startup + active frames (frames 1..=20), position must stay suspended!
        run_frames(&mut gs_kane, 18, 0, 0);
        assert_eq!(
            gs_kane.fighters[0].position.y, y_halt,
            "Vector Drop must halt aerial momentum throughout startup and active frames"
        );
        assert_eq!(
            gs_kane.fighters[0].velocity,
            exoshell_contracts::Vec2Fixed::ZERO
        );

        // During recovery frames (frame 21+), gravity resumes and Kane falls
        run_frames(&mut gs_kane, 5, 0, 0);
        assert!(
            gs_kane.fighters[0].position.y < y_halt,
            "Gravity must resume during Vector Drop recovery"
        );
        assert!(gs_kane.fighters[0].velocity.y < 0);

        // 3. Once-per-jump air special limit prevents re-casting Vector Drop before landing
        let mut gs_limit = GameState::new_match(4, 1);
        gs_limit.fighters[0].position.y = 3 * FIXED_ONE;
        gs_limit.fighters[0].velocity.y = 5_000;
        gs_limit.fighters[0].air_special_used = 1;
        run_frames(&mut gs_limit, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_limit, 1, input_bits::DOWN | input_bits::RIGHT, 0);
        run_frames(&mut gs_limit, 1, input_bits::RIGHT | input_bits::LK, 0);
        assert_ne!(
            gs_limit.fighters[0].action_id, 4022,
            "Air special must not trigger a second time in the same jump"
        );
    }

    #[test]
    fn null_0_rekka_branches_and_phase_drift_pushbox_pass_through() {
        // 1. 3-stage Vector Rekka: Stage 1 (236P) -> Stage 2 Overhead (236K) -> Stage 3 (236P)
        let mut gs = GameState::new_match(2, 1);
        gs.fighters[0].position.x = -40_000;
        gs.fighters[1].position.x = 40_000;

        input_qcf_p(&mut gs, input_bits::LP);
        assert_eq!(gs.fighters[0].action_id, 2020); // Stage 1
        // Wait until Stage 1 hits and hitstop ends
        for _ in 0..25 {
            run_frames(&mut gs, 1, 0, 0);
            if gs.fighters[0].move_hit_state == 1 && gs.fighters[0].hitstop_remaining == 0 {
                break;
            }
        }
        assert_eq!(gs.fighters[0].move_hit_state, 1);

        // Cancel into Stage 2 Overhead (236K) — beats crouching guard!
        run_frames(
            &mut gs,
            1,
            input_bits::DOWN,
            input_bits::DOWN | input_bits::RIGHT,
        );
        run_frames(
            &mut gs,
            1,
            input_bits::DOWN | input_bits::RIGHT,
            input_bits::DOWN | input_bits::RIGHT,
        );
        run_frames(
            &mut gs,
            1,
            input_bits::RIGHT | input_bits::LK,
            input_bits::DOWN | input_bits::RIGHT,
        );
        assert_eq!(
            gs.fighters[0].action_id, 2024,
            "Vector Rekka Stage 1 must cancel into Stage 2 Overhead (236K)"
        );

        // 2. Phase Drift (214K) slips cleanly through opponent pushbox to cross up!
        let mut gs_phase = GameState::new_match(2, 1);
        gs_phase.fighters[0].position.x = -40_000;
        gs_phase.fighters[1].position.x = 40_000;

        run_frames(&mut gs_phase, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_phase, 1, input_bits::DOWN | input_bits::LEFT, 0);
        run_frames(&mut gs_phase, 1, input_bits::LEFT | input_bits::LK, 0);
        assert_eq!(gs_phase.fighters[0].action_id, 2021);
        run_frames(&mut gs_phase, 24, 0, 0);
        assert!(
            gs_phase.fighters[0].position.x > gs_phase.fighters[1].position.x,
            "Phase Drift must slip through opponent pushbox to the opposite side"
        );
    }

    #[test]
    fn super_freeze_camera_hooks_cover_l1_l2_l3_and_critical_flatline_via_state_and_snapshot() {
        // Level 1: Flashpoint (16f freeze)
        let mut gs1 = GameState::new_match(1, 3);
        gs1.fighters[0].override_millistocks = 1_000;
        run_frames(&mut gs1, 1, input_bits::DOWN, 0);
        run_frames(&mut gs1, 1, input_bits::RIGHT, 0);
        run_frames(&mut gs1, 1, input_bits::DOWN, 0);
        let snap1 = run_frames(&mut gs1, 1, input_bits::RIGHT | input_bits::LP, 0);

        let hook1 = gs1.super_freeze_hook();
        assert_eq!(hook1.tier, SuperFreezeTier::Level1Redline);
        assert_eq!(hook1.caster_slot, 0);
        assert_eq!(hook1.just_triggered, 1);
        assert_eq!(hook1.total_freeze_frames, SUPER_FREEZE_L1_FRAMES);
        assert_eq!(hook1.remaining_freeze_frames, SUPER_FREEZE_L1_FRAMES);
        assert_eq!(hook1.is_critical_flatline, 0);
        assert!(gs1.is_super_freeze_active());

        let cue1 = decode_super_freeze_from_snapshot(&snap1)
            .expect("L1 super freeze must decode from frozen FrameSnapshot");
        assert_eq!(cue1.tier, SuperFreezeTier::Level1Redline);
        assert_eq!(cue1.freeze_frames, SUPER_FREEZE_L1_FRAMES);
        assert_eq!(cue1.caster_slot, 0);

        // Next tick clears just_triggered and advances progress_bps deterministically
        run_frames(&mut gs1, 1, 0, 0);
        assert_eq!(gs1.super_freeze_hook().just_triggered, 0);
        assert_eq!(
            gs1.super_freeze_hook().remaining_freeze_frames,
            SUPER_FREEZE_L1_FRAMES - 1
        );
        assert!(gs1.super_freeze_progress_bps() > 0);

        // Level 2: Root Override (20f freeze)
        let mut gs2 = GameState::new_match(1, 3);
        gs2.fighters[0].override_millistocks = 2_000;
        run_frames(&mut gs2, 1, input_bits::DOWN, 0);
        run_frames(&mut gs2, 1, input_bits::LEFT, 0);
        run_frames(&mut gs2, 1, input_bits::DOWN, 0);
        let snap2 = run_frames(&mut gs2, 1, input_bits::LEFT | input_bits::MP, 0);
        assert_eq!(gs2.super_freeze_hook().tier, SuperFreezeTier::Level2Augment);
        assert_eq!(
            gs2.super_freeze_hook().total_freeze_frames,
            SUPER_FREEZE_L2_FRAMES
        );
        let cue2 = decode_super_freeze_from_snapshot(&snap2).expect("L2 cue decodes");
        assert_eq!(cue2.tier, SuperFreezeTier::Level2Augment);
        assert_eq!(cue2.freeze_frames, SUPER_FREEZE_L2_FRAMES);

        // Level 3: Flatline (>25% HP -> 26f freeze)
        let mut gs3 = GameState::new_match(1, 3);
        gs3.fighters[0].override_millistocks = OVERRIDE_MAX_MILLISTOCKS;
        run_frames(&mut gs3, 1, input_bits::DOWN, 0);
        run_frames(&mut gs3, 1, input_bits::LEFT, 0);
        run_frames(&mut gs3, 1, input_bits::DOWN, 0);
        let snap3 = run_frames(&mut gs3, 1, input_bits::LEFT | input_bits::HK, 0);
        assert_eq!(
            gs3.super_freeze_hook().tier,
            SuperFreezeTier::Level3Flatline
        );
        assert_eq!(gs3.super_freeze_hook().is_critical_flatline, 0);
        assert_eq!(
            gs3.super_freeze_hook().total_freeze_frames,
            SUPER_FREEZE_L3_FRAMES
        );
        let cue3 = decode_super_freeze_from_snapshot(&snap3).expect("L3 cue decodes");
        assert_eq!(cue3.tier, SuperFreezeTier::Level3Flatline);
        assert_eq!(cue3.is_critical_flatline, 0);

        // Level 3 Critical Flatline (<=25% HP -> 30f freeze + Critical Flatline escalation)
        let mut gs_crit = GameState::new_match(1, 3);
        gs_crit.fighters[0].override_millistocks = OVERRIDE_MAX_MILLISTOCKS;
        gs_crit.fighters[0].hp = 2_000;
        run_frames(&mut gs_crit, 1, input_bits::DOWN, 0);
        run_frames(&mut gs_crit, 1, input_bits::LEFT, 0);
        run_frames(&mut gs_crit, 1, input_bits::DOWN, 0);
        let snap_crit = run_frames(&mut gs_crit, 1, input_bits::LEFT | input_bits::HK, 0);
        assert_eq!(
            gs_crit.super_freeze_hook().tier,
            SuperFreezeTier::Level3CriticalFlatline
        );
        assert_eq!(gs_crit.super_freeze_hook().is_critical_flatline, 1);
        assert_eq!(
            gs_crit.super_freeze_hook().total_freeze_frames,
            SUPER_FREEZE_CRITICAL_RITE_FRAMES
        );
        let cue_crit =
            decode_super_freeze_from_snapshot(&snap_crit).expect("Critical Flatline decodes");
        assert_eq!(cue_crit.tier, SuperFreezeTier::Level3CriticalFlatline);
        assert_eq!(cue_crit.is_critical_flatline, 1);
        assert_eq!(cue_crit.freeze_frames, SUPER_FREEZE_CRITICAL_RITE_FRAMES);

        // After freeze expires, hook returns cleanly to inactive
        run_frames(
            &mut gs_crit,
            u64::from(SUPER_FREEZE_CRITICAL_RITE_FRAMES),
            0,
            0,
        );
        assert!(!gs_crit.is_super_freeze_active());
        assert_eq!(gs_crit.super_freeze_hook().tier, SuperFreezeTier::None);
    }

    #[test]
    fn phase2_thousand_tick_dual_run_determinism_with_projectiles_traps_air_specials_and_supers() {
        let mut a = GameState::new_match(4, 2); // OPTIC KANE vs NULL-0
        let mut b = GameState::new_match(4, 2);

        for frame in 1..=1_000u64 {
            // Exercise Survey Trap (214P), Scanline Beam (236P), Air Vector Drop (AIR 236K),
            // Air Synapse Shredder (AIR 214P), Phase Drift (214K), Vector Rekka (236P),
            // and L1-L3 Supers deterministically across 1,000 ticks.
            let p1_bits = match frame % 48 {
                1 => input_bits::DOWN,
                2 => input_bits::DOWN | input_bits::LEFT,
                3 => input_bits::LEFT | input_bits::LP, // Survey Trap
                24 => input_bits::DOWN,
                25 => input_bits::DOWN | input_bits::RIGHT,
                26 => input_bits::RIGHT | input_bits::LP, // Scanline Beam (detonates trap!)
                35 => input_bits::UP | input_bits::RIGHT,
                42 => input_bits::DOWN,
                43 => input_bits::DOWN | input_bits::RIGHT,
                44 => input_bits::RIGHT | input_bits::LK, // Air Vector Drop
                _ => 0,
            };
            let p2_bits = match frame % 40 {
                1 => input_bits::UP | input_bits::LEFT,
                10 => input_bits::DOWN,
                11 => input_bits::DOWN | input_bits::RIGHT,
                12 => input_bits::RIGHT | input_bits::LP, // Air Synapse Shredder (facing left)
                25 => input_bits::DOWN,
                26 => input_bits::DOWN | input_bits::LEFT,
                27 => input_bits::LEFT | input_bits::LP, // Vector Rekka
                33 => input_bits::LEFT,
                _ => 0,
            };
            let inputs = [
                InputPacket::new(frame, 0, p1_bits),
                InputPacket::new(frame, 1, p2_bits),
            ];
            let sa = step(&mut a, inputs);
            let sb = step(&mut b, inputs);
            assert_eq!(
                sa.checksum, sb.checksum,
                "Phase 2 diverged at frame {frame}"
            );
            assert_eq!(sa, sb, "Phase 2 snapshot diverged at frame {frame}");
        }

        assert_eq!(a, b);
        assert_eq!(a.checksum, b.checksum);
    }

    #[test]
    fn parse_all_four_fighter_yamls_and_infer_phase2_behaviors() {
        let vex =
            FighterMoveset::parse_yaml(include_str!("../../../data/fighters/vex-09/fighter.yaml"))
                .expect("vex-09 yaml");
        let kiln =
            FighterMoveset::parse_yaml(include_str!("../../../data/fighters/kiln-4/fighter.yaml"))
                .expect("kiln-4 yaml");
        let null =
            FighterMoveset::parse_yaml(include_str!("../../../data/fighters/null-0/fighter.yaml"))
                .expect("null-0 yaml");
        let kane = FighterMoveset::parse_yaml(include_str!(
            "../../../data/fighters/optic-kane/fighter.yaml"
        ))
        .expect("optic-kane yaml");

        assert_eq!(
            vex.get_move(vex.find_by_motion(InputMotion::QcfP).unwrap())
                .unwrap()
                .projectile_spawn,
            ProjectileSpawnKind::ArcBolt
        );
        assert_eq!(
            kiln.get_move(kiln.find_by_motion(InputMotion::QcfP).unwrap())
                .unwrap()
                .projectile_spawn,
            ProjectileSpawnKind::ThermalVent
        );
        assert_eq!(
            null.get_move(null.find_by_motion(InputMotion::AirQcbP).unwrap())
                .unwrap()
                .air_behavior,
            AirMoveBehavior::DiveDescent
        );
        assert!(
            null.get_move(null.find_by_motion(InputMotion::QcbK).unwrap())
                .unwrap()
                .phase_through_pushbox
        );
        assert_eq!(
            kane.get_move(kane.find_by_motion(InputMotion::QcfP).unwrap())
                .unwrap()
                .projectile_spawn,
            ProjectileSpawnKind::ScanlineBeam
        );
        assert_eq!(
            kane.get_move(kane.find_by_motion(InputMotion::QcbP).unwrap())
                .unwrap()
                .projectile_spawn,
            ProjectileSpawnKind::SurveyTrap
        );
        assert_eq!(
            kane.get_move(kane.find_by_motion(InputMotion::AirQcfK).unwrap())
                .unwrap()
                .air_behavior,
            AirMoveBehavior::MomentumHalt
        );
    }

    #[test]
    fn airborne_hitstun_knockdown_lockout_and_ko_fall_under_gravity() {
        // 1. NULL-0 jumping into OPTIC KANE Scanline Beam falls under gravity during hitstun
        //    instead of hanging frozen in midair.
        let mut gs = GameState::new_match(2, 4);
        gs.fighters[0].position = exoshell_contracts::Vec2Fixed::from_raw(-2 * FIXED_ONE, 90_000);
        gs.fighters[0].velocity = exoshell_contracts::Vec2Fixed::from_raw(0, 6_000);
        gs.fighters[1].position = exoshell_contracts::Vec2Fixed::from_raw(2 * FIXED_ONE, 0);

        // Kane fires Scanline Beam (236P facing left -> DOWN, DOWN+LEFT, LEFT+LP)
        run_frames(&mut gs, 1, 0, input_bits::DOWN);
        run_frames(&mut gs, 1, 0, input_bits::DOWN | input_bits::LEFT);
        run_frames(&mut gs, 1, 0, input_bits::LEFT | input_bits::LP);

        // Advance until beam hits airborne Null-0 (re-pin altitude right before spawn if needed)
        let mut hit_airborne = false;
        let mut y_at_hit = 0;
        for _ in 0..30 {
            if gs.fighters[0].action_id == universal_action::JUMP_NEUTRAL
                || gs.fighters[0].position.y < 85_000
            {
                // Keep Null-0 clearly airborne in the beam corridor until contact
                if gs.fighters[0].stun_remaining == 0 && gs.fighters[0].hitstop_remaining == 0 {
                    gs.fighters[0].position.y = 90_000;
                    gs.fighters[0].velocity.y = 0;
                }
            }
            run_frames(&mut gs, 1, 0, 0);
            if gs.fighters[0].stun_remaining > 0 && gs.fighters[0].position.y > 0 {
                hit_airborne = true;
                y_at_hit = gs.fighters[0].position.y;
                break;
            }
        }
        assert!(
            hit_airborne,
            "Scanline Beam must connect with airborne NULL-0"
        );

        // Wait out hitstop; on the very first post-hitstop frame while still in stun, gravity must pull Null-0 down!
        let hitstop = gs.fighters[0].hitstop_remaining;
        if hitstop > 0 {
            run_frames(&mut gs, u64::from(hitstop), 0, 0);
        }
        assert!(
            gs.fighters[0].stun_remaining > 2,
            "NULL-0 must still be in hitstun after hitstop"
        );
        run_frames(&mut gs, 2, 0, 0);
        assert!(
            gs.fighters[0].position.y < y_at_hit,
            "Gravity must pull airborne fighter downward during hitstun (before={}, after={})",
            y_at_hit,
            gs.fighters[0].position.y
        );
        assert!(gs.fighters[0].velocity.y < 0);

        // Within 20 ticks, Null-0 must touch down cleanly on the floor.
        run_frames(&mut gs, 20, 0, 0);
        assert_eq!(
            gs.fighters[0].position.y, 0,
            "Airborne hitstun fighter must land cleanly on the floor"
        );
        assert_eq!(gs.fighters[0].velocity.y, 0);

        // 2. Airborne System Lockout (82f) falls cleanly to the ground during lockout.
        let mut gs_lock = GameState::new_match(2, 4);
        gs_lock.fighters[0].position =
            exoshell_contracts::Vec2Fixed::from_raw(-STAGE_HALF_WIDTH_FIXED, 140_000);
        gs_lock.fighters[0].action_id = universal_action::SYSTEM_LOCKOUT;
        gs_lock.fighters[0].stun_remaining = SYSTEM_LOCKOUT_FRAMES;
        run_frames(&mut gs_lock, 20, 0, 0);
        assert_eq!(
            gs_lock.fighters[0].position.y, 0,
            "Airborne System Lockout fighter must fall to floor instead of hovering for 82f"
        );
        assert!(
            gs_lock.fighters[0].stun_remaining > 0,
            "System Lockout must continue grounded after touchdown"
        );

        // 3. Airborne KO falls cleanly to the floor instead of staying frozen permanently in midair.
        let mut gs_ko = GameState::new_match(2, 4);
        gs_ko.fighters[0].position = exoshell_contracts::Vec2Fixed::from_raw(-FIXED_ONE, 150_000);
        gs_ko.fighters[0].hp = 0;
        gs_ko.fighters[0].action_id = sim_action::KO;
        gs_ko.fighters[0].stun_remaining = 120;
        run_frames(&mut gs_ko, 25, 0, 0);
        assert_eq!(
            gs_ko.fighters[0].position.y, 0,
            "Midair KO fighter must fall to floor instead of freezing permanently airborne"
        );
        assert_eq!(gs_ko.fighters[0].velocity.y, 0);
        assert_eq!(gs_ko.fighters[0].action_id, sim_action::KO);
    }
}
