//! Pre-allocated POD [`GameState`] snapshot ring buffer for O(1) rollback save/load.
//!
//! Allocates its contiguous slab **once** during [`SnapshotRing::new`] so even a
//! 64 KiB `GameState` never risks overflowing a worker thread stack, while every
//! steady-state `save`, `load`, and checksum verification performs **zero** heap
//! allocations.

use core::mem::size_of;
use sim_core::{GameState, MAX_GAME_STATE_BYTES};

// Compile-time guarantee that `GameState` stays within the 64 KiB rollback POD budget.
const _: () = assert!(size_of::<GameState>() <= MAX_GAME_STATE_BYTES);

/// Single slot inside [`SnapshotRing`].
#[derive(Copy, Clone, Debug)]
struct SnapshotCell {
    frame: u64,
    checksum: u64,
    valid: bool,
    state: GameState,
}

/// Pre-allocated ring buffer storing flat POD [`GameState`] rollback checkpoints.
pub struct SnapshotRing {
    cells: Box<[SnapshotCell]>,
    latest_frame: u64,
}

impl SnapshotRing {
    /// Allocate a fixed-capacity snapshot ring pre-seeded with `initial_state`.
    ///
    /// `capacity` is clamped to at least `2` slots. No further heap allocation
    /// occurs after this constructor returns.
    pub fn new(capacity: usize, initial_state: GameState) -> Self {
        let cap = capacity.max(2);
        let template = SnapshotCell {
            frame: 0,
            checksum: initial_state.checksum,
            valid: false,
            state: initial_state,
        };
        let mut vec = Vec::with_capacity(cap);
        for _ in 0..cap {
            vec.push(template);
        }
        let mut ring = Self {
            cells: vec.into_boxed_slice(),
            latest_frame: initial_state.frame_number,
        };
        ring.save(&initial_state);
        ring
    }

    /// Number of snapshot slots retained in the ring.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.cells.len()
    }

    /// Most recent frame saved into the ring.
    #[inline]
    pub fn latest_frame(&self) -> u64 {
        self.latest_frame
    }

    /// Save `state` into the ring at `state.frame_number` via O(1) POD copy.
    ///
    /// Performs zero heap allocations.
    #[inline]
    pub fn save(&mut self, state: &GameState) {
        let frame = state.frame_number;
        let slot = (frame as usize) % self.cells.len();
        self.cells[slot] = SnapshotCell {
            frame,
            checksum: state.checksum,
            valid: true,
            state: *state,
        };
        if frame > self.latest_frame {
            self.latest_frame = frame;
        }
    }

    /// Borrow the saved [`GameState`] for `frame`, if still retained in the ring.
    #[inline]
    pub fn load(&self, frame: u64) -> Option<&GameState> {
        let slot = (frame as usize) % self.cells.len();
        let cell = &self.cells[slot];
        if cell.valid && cell.frame == frame {
            Some(&cell.state)
        } else {
            None
        }
    }

    /// Copy out the saved [`GameState`] for `frame`, if still retained in the ring.
    #[inline]
    pub fn load_copy(&self, frame: u64) -> Option<GameState> {
        self.load(frame).copied()
    }

    /// Return the stored FNV-1a checksum for `frame`, if still retained in the ring.
    #[inline]
    pub fn checksum_at(&self, frame: u64) -> Option<u64> {
        let slot = (frame as usize) % self.cells.len();
        let cell = &self.cells[slot];
        if cell.valid && cell.frame == frame {
            Some(cell.checksum)
        } else {
            None
        }
    }

    /// Recompute `GameState::compute_checksum()` for `frame` and confirm it matches
    /// both `state.checksum` and the saved ring metadata.
    pub fn verify_integrity(&self, frame: u64) -> Option<bool> {
        let slot = (frame as usize) % self.cells.len();
        let cell = &self.cells[slot];
        if cell.valid && cell.frame == frame {
            let recomputed = cell.state.compute_checksum();
            Some(recomputed == cell.checksum && recomputed == cell.state.checksum)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoshell_contracts::{InputPacket, input_bits};
    use sim_core::step;

    #[test]
    fn saves_loads_and_wraps_cleanly() {
        let mut gs = GameState::new_match(1, 3);
        let mut ring = SnapshotRing::new(10, gs);

        assert_eq!(ring.load(0), Some(&gs));
        assert_eq!(ring.verify_integrity(0), Some(true));

        let mut expected_f8 = gs;
        for f in 1..=15u64 {
            let inputs = [
                InputPacket::new(f, 0, input_bits::RIGHT),
                InputPacket::new(f, 1, input_bits::LEFT),
            ];
            step(&mut gs, inputs);
            ring.save(&gs);
            if f == 8 {
                expected_f8 = gs;
            }
        }

        // Frame 0..=5 overwritten by 10..=15; frames 6..=15 retained.
        assert_eq!(ring.load(0), None);
        assert_eq!(ring.load(5), None);
        assert_eq!(ring.load(8), Some(&expected_f8));
        assert_eq!(ring.checksum_at(8), Some(expected_f8.checksum));
        assert_eq!(ring.verify_integrity(8), Some(true));
        assert_eq!(ring.load(15), Some(&gs));
    }
}
