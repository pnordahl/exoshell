#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]
#![deny(missing_docs)]

//! **PENANCE** GGPO/GGRS rollback netcode wrapper and sync-test harness (`WS2`).

use penance_contracts::{FrameSnapshot, InputPacket, MAX_FIGHTERS};
use sim_core::{GameState, step};

/// Default maximum rollback window (frames) mandated by the Phase 0 architecture spec.
pub const DEFAULT_MAX_ROLLBACK_FRAMES: usize = 8;

/// Error returned when a rollback restore or sync-test check fails.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RollbackError {
    /// Requested restore frame is no longer retained in the checkpoint ring buffer.
    CheckpointMissing {
        /// Frame requested for restore.
        target_frame: u64,
    },
    /// Replayed state checksum diverged from the forward baseline checksum.
    DesyncDetected {
        /// Frame number where divergence occurred.
        frame: u64,
        /// Baseline forward checksum.
        expected_checksum: u64,
        /// Replayed rollback checksum.
        actual_checksum: u64,
    },
}

/// Fixed-capacity GGPO/GGRS-compatible rollback checkpoint ring buffer.
pub struct RollbackSession<const DEPTH: usize = DEFAULT_MAX_ROLLBACK_FRAMES> {
    state: GameState,
    checkpoints: [Option<(u64, GameState)>; DEPTH],
    input_history: [Option<(u64, [InputPacket; MAX_FIGHTERS])>; DEPTH],
}

impl<const DEPTH: usize> RollbackSession<DEPTH> {
    /// Initialize a new rollback session with the given initial `GameState`.
    pub fn new(initial_state: GameState) -> Self {
        let mut checkpoints = [None; DEPTH];
        let slot = (initial_state.frame_number as usize) % DEPTH;
        checkpoints[slot] = Some((initial_state.frame_number, initial_state));
        Self {
            state: initial_state,
            checkpoints,
            input_history: [None; DEPTH],
        }
    }

    /// Borrow the active simulation `GameState`.
    #[inline]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Save the current `GameState` into the fixed checkpoint ring buffer.
    #[inline]
    pub fn save_checkpoint(&mut self) {
        let frame = self.state.frame_number;
        let slot = (frame as usize) % DEPTH;
        self.checkpoints[slot] = Some((frame, self.state));
    }

    /// Advance one 60 FPS frame, recording inputs and saving the post-step checkpoint.
    pub fn advance_frame(&mut self, inputs: [InputPacket; MAX_FIGHTERS]) -> FrameSnapshot {
        let snap = step(&mut self.state, inputs);
        let slot = (snap.frame_number as usize) % DEPTH;
        self.input_history[slot] = Some((snap.frame_number, inputs));
        self.save_checkpoint();
        snap
    }

    /// Restore checkpoint `target_frame` and deterministically fast-forward using
    /// confirmed inputs from `target_frame + 1` through `current_frame`.
    pub fn rollback_and_resimulate(
        &mut self,
        target_frame: u64,
        override_inputs: &[(u64, [InputPacket; MAX_FIGHTERS])],
    ) -> Result<FrameSnapshot, RollbackError> {
        let end_frame = self.state.frame_number;
        let slot = (target_frame as usize) % DEPTH;
        let Some((saved_frame, saved_state)) = self.checkpoints[slot] else {
            return Err(RollbackError::CheckpointMissing { target_frame });
        };
        if saved_frame != target_frame {
            return Err(RollbackError::CheckpointMissing { target_frame });
        }

        // Restore exact POD checkpoint in O(1) stack copy.
        self.state = saved_state;

        // Apply any newly confirmed inputs into history.
        for &(f, inp) in override_inputs {
            let s = (f as usize) % DEPTH;
            self.input_history[s] = Some((f, inp));
        }

        // Fast-forward from target_frame + 1 ..= end_frame.
        let mut last_snap = self.state.to_snapshot();
        for f in (target_frame + 1)..=end_frame {
            let s = (f as usize) % DEPTH;
            let inputs = match self.input_history[s] {
                Some((hist_f, inp)) if hist_f == f => inp,
                _ => [InputPacket::new(f, 0, 0), InputPacket::new(f, 1, 0)],
            };
            last_snap = step(&mut self.state, inputs);
            self.save_checkpoint();
        }

        Ok(last_snap)
    }
}

/// Execute a deterministic forced rollback sync-test across `total_frames`,
/// forcing a `rollback_depth`-frame restore & fast-forward on every eligible frame
/// and asserting exact checksum parity against a clean forward baseline.
pub fn run_forced_rollback_sync_test(
    p1_fighter_id: u32,
    p2_fighter_id: u32,
    total_frames: u64,
    rollback_depth: u64,
) -> Result<u64, RollbackError> {
    let mut baseline = GameState::new_match(p1_fighter_id, p2_fighter_id);
    let mut session: RollbackSession<16> =
        RollbackSession::new(GameState::new_match(p1_fighter_id, p2_fighter_id));

    for frame in 1..=total_frames {
        let inputs = deterministic_test_inputs(frame);

        // Advance baseline cleanly.
        let baseline_snap = step(&mut baseline, inputs);

        // Advance rollback session normally.
        let session_snap = session.advance_frame(inputs);
        if session_snap.checksum != baseline_snap.checksum {
            return Err(RollbackError::DesyncDetected {
                frame,
                expected_checksum: baseline_snap.checksum,
                actual_checksum: session_snap.checksum,
            });
        }

        // Force a rollback of `rollback_depth` frames and verify replayed checksum parity.
        if frame > rollback_depth {
            let restore_target = frame - rollback_depth;
            let replayed_snap = session.rollback_and_resimulate(restore_target, &[])?;
            if replayed_snap.checksum != baseline_snap.checksum {
                return Err(RollbackError::DesyncDetected {
                    frame,
                    expected_checksum: baseline_snap.checksum,
                    actual_checksum: replayed_snap.checksum,
                });
            }
        }
    }

    Ok(baseline.checksum)
}

/// Deterministic synthetic input sequence exercising movement, jumps, SOCD, and Overclock.
fn deterministic_test_inputs(frame: u64) -> [InputPacket; MAX_FIGHTERS] {
    use penance_contracts::input_bits;

    let p1 = match frame % 16 {
        0..=3 => input_bits::RIGHT,
        4..=5 => input_bits::MP | input_bits::MK,
        6 => input_bits::UP | input_bits::RIGHT,
        7 => input_bits::LEFT | input_bits::RIGHT, // SOCD neutral test
        8..=10 => input_bits::LEFT,
        11 => input_bits::MACRO_BREACH,
        12..=13 => input_bits::DOWN,
        _ => input_bits::MACRO_DASH,
    };

    let p2 = match frame % 13 {
        0..=4 => input_bits::LEFT,
        5 => input_bits::UP | input_bits::LEFT,
        6..=7 => input_bits::MP | input_bits::MK,
        8 => input_bits::UP | input_bits::DOWN, // SOCD neutral test
        9..=10 => input_bits::RIGHT,
        _ => input_bits::MACRO_DASH,
    };

    [
        InputPacket::new(frame, 0, p1),
        InputPacket::new(frame, 1, p2),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forced_7_frame_rollback_sync_test_zero_desyncs() {
        let checksum = run_forced_rollback_sync_test(1, 3, 1_000, 7)
            .expect("forced 7-frame rollback sync-test must produce zero desyncs");
        assert_ne!(checksum, 0);
    }
}
