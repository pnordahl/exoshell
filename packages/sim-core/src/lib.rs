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

pub mod fixed;
pub mod sim;
pub mod state;

pub use fixed::FixedQ16;
pub use sim::step;
pub use state::{FighterState, GameState, MAX_GAME_STATE_BYTES};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    use penance_contracts::{
        InputPacket, MELTDOWN_DURATION_FRAMES, OVERCLOCK_MAX_MILLICELLS, input_bits,
    };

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
    fn overclock_depletion_triggers_thermal_meltdown() {
        let mut gs = GameState::new_match(1, 3);
        gs.fighters[0].overclock_millicells = 1_000;

        let p1 = InputPacket::new(1, 0, input_bits::MACRO_BREACH);
        let p2 = InputPacket::new(1, 1, 0);
        let snap = step(&mut gs, [p1, p2]);

        assert_eq!(snap.fighters[0].overclock_millicells, 0);
        assert_eq!(snap.fighters[0].in_meltdown, 1);
        assert_eq!(snap.fighters[0].meltdown_timer, MELTDOWN_DURATION_FRAMES);
        assert!(snap.sfx_event_count >= 2);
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
                10 => input_bits::DOWN,
                _ => input_bits::MACRO_BREACH,
            };
            let p2_bits = match frame % 10 {
                0..=4 => input_bits::LEFT,
                5..=6 => input_bits::RIGHT,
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
