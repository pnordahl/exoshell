//! Fixed-capacity GGPO/GGRS input queue with repeat-last-input prediction,
//! local input delay, out-of-order confirmation, and misprediction detection.
//!
//! Uses a fixed-size stack array with zero heap allocations and no `HashMap`/`HashSet`.

use exoshell_contracts::InputPacket;

/// Default capacity of [`InputQueue`] in frames.
pub const DEFAULT_INPUT_QUEUE_CAPACITY: usize = 64;

#[derive(Copy, Clone, Debug, Default)]
struct InputSlot {
    confirmed_frame: u64,
    confirmed_buttons: u16,
    has_confirmed: bool,
    predicted_frame: u64,
    predicted_buttons: u16,
    has_predicted: bool,
}

/// Per-player deterministic input history and prediction queue.
#[derive(Clone, Debug)]
pub struct InputQueue<const CAP: usize = DEFAULT_INPUT_QUEUE_CAPACITY> {
    player_index: u8,
    frame_delay: u64,
    last_confirmed_frame: u64,
    highest_confirmed_frame: u64,
    last_confirmed_buttons: u16,
    first_incorrect_frame: Option<u64>,
    slots: [InputSlot; CAP],
}

impl<const CAP: usize> InputQueue<CAP> {
    /// Construct a new input queue for `player_index` with optional local `frame_delay`.
    ///
    /// When `frame_delay > 0`, frames `1..=frame_delay` are pre-seeded with
    /// confirmed neutral (`0`) inputs so the match starts immediately without
    /// waiting for delayed frames.
    pub fn new(player_index: u8, frame_delay: u64) -> Self {
        let mut queue = Self {
            player_index,
            frame_delay,
            last_confirmed_frame: 0,
            highest_confirmed_frame: 0,
            last_confirmed_buttons: 0,
            first_incorrect_frame: None,
            slots: [InputSlot::default(); CAP],
        };

        for f in 1..=frame_delay {
            queue.add_confirmed_input(f, 0);
        }

        queue
    }

    /// Configured input delay in frames.
    #[inline]
    pub fn frame_delay(&self) -> u64 {
        self.frame_delay
    }

    /// Highest contiguous confirmed frame (`1..=last_confirmed_frame` all confirmed).
    #[inline]
    pub fn last_confirmed_frame(&self) -> u64 {
        self.last_confirmed_frame
    }

    /// Highest confirmed frame stored (may exceed `last_confirmed_frame` under reordering).
    #[inline]
    pub fn highest_confirmed_frame(&self) -> u64 {
        self.highest_confirmed_frame
    }

    /// Earliest frame whose previously predicted input disagreed with a newly arrived
    /// confirmed input, if a rollback is currently pending.
    #[inline]
    pub fn first_incorrect_frame(&self) -> Option<u64> {
        self.first_incorrect_frame
    }

    /// Record a local player input sampled before stepping `current_frame + 1`.
    ///
    /// Schedules the SOCD-cleaned input at `target_frame = current_frame + 1 + frame_delay`
    /// and returns `target_frame`.
    pub fn add_local_input(&mut self, current_frame: u64, raw_buttons: u16) -> u64 {
        let target_frame = current_frame
            .saturating_add(1)
            .saturating_add(self.frame_delay);
        self.add_confirmed_input(target_frame, raw_buttons);
        target_frame
    }

    /// Insert a confirmed input for `frame` (local or received from remote peer).
    ///
    /// Returns `true` if the input was newly recorded, or `false` if it was
    /// frame 0, already confirmed, or too far ahead for the ring buffer capacity.
    pub fn add_confirmed_input(&mut self, frame: u64, raw_buttons: u16) -> bool {
        if frame == 0 || frame <= self.last_confirmed_frame {
            return false;
        }
        let max_acceptable = self
            .last_confirmed_frame
            .saturating_add(CAP.saturating_sub(2) as u64);
        if frame > max_acceptable {
            return false;
        }

        let cleaned = InputPacket::clean_socd(raw_buttons);
        let idx = (frame as usize) % CAP;
        let slot = &mut self.slots[idx];

        // Ignore duplicate out-of-order delivery of the exact same frame.
        if slot.has_confirmed && slot.confirmed_frame == frame {
            return false;
        }

        // Check whether we previously predicted a different button mask for this frame.
        if slot.has_predicted && slot.predicted_frame == frame && slot.predicted_buttons != cleaned
        {
            self.first_incorrect_frame = Some(match self.first_incorrect_frame {
                Some(prev) => prev.min(frame),
                None => frame,
            });
        }

        slot.confirmed_frame = frame;
        slot.confirmed_buttons = cleaned;
        slot.has_confirmed = true;

        if frame > self.highest_confirmed_frame {
            self.highest_confirmed_frame = frame;
        }

        // Advance contiguous confirmed frontier as far as possible.
        loop {
            let next = self.last_confirmed_frame.saturating_add(1);
            let next_idx = (next as usize) % CAP;
            let next_slot = self.slots[next_idx];
            if next_slot.has_confirmed && next_slot.confirmed_frame == next {
                self.last_confirmed_frame = next;
                self.last_confirmed_buttons = next_slot.confirmed_buttons;
            } else {
                break;
            }
        }

        true
    }

    /// Fetch the confirmed button mask for `frame`, if retained in the ring.
    #[inline]
    pub fn confirmed_buttons_at(&self, frame: u64) -> Option<u16> {
        if frame == 0 {
            return None;
        }
        let idx = (frame as usize) % CAP;
        let slot = self.slots[idx];
        if slot.has_confirmed && slot.confirmed_frame == frame {
            Some(slot.confirmed_buttons)
        } else {
            None
        }
    }

    /// Retrieve the [`InputPacket`] to execute at `frame`, returning `(packet, is_confirmed)`.
    ///
    /// When no confirmed input exists for `frame`, predicts by repeating the most
    /// recent confirmed input `< frame` (standard GGPO/GGRS heuristic) and records
    /// the prediction for later misprediction detection.
    pub fn get_input_for_frame(&mut self, frame: u64) -> (InputPacket, bool) {
        let idx = (frame as usize) % CAP;
        if self.slots[idx].has_confirmed && self.slots[idx].confirmed_frame == frame {
            let buttons = self.slots[idx].confirmed_buttons;
            return (InputPacket::new(frame, self.player_index, buttons), true);
        }

        let predicted = self.predict_buttons_for(frame);
        let slot = &mut self.slots[idx];
        slot.has_predicted = true;
        slot.predicted_frame = frame;
        slot.predicted_buttons = predicted;

        (InputPacket::new(frame, self.player_index, predicted), false)
    }

    /// Clear `first_incorrect_frame` and drop recorded predictions for frames `>= from_frame`
    /// prior to deterministic resimulation.
    pub fn reset_prediction(&mut self, from_frame: u64) {
        self.first_incorrect_frame = None;
        for slot in &mut self.slots {
            if slot.has_predicted && slot.predicted_frame >= from_frame {
                slot.has_predicted = false;
            }
        }
    }

    fn predict_buttons_for(&self, frame: u64) -> u16 {
        // Prefer the latest confirmed input strictly before `frame`, even if an
        // out-of-order confirmed frame exists ahead of `last_confirmed_frame`.
        let mut cursor = frame.saturating_sub(1);
        let floor = self.last_confirmed_frame;
        let mut steps = 0usize;
        while cursor > floor && steps < CAP {
            if let Some(buttons) = self.confirmed_buttons_at(cursor) {
                return buttons;
            }
            cursor = cursor.saturating_sub(1);
            steps += 1;
        }
        self.last_confirmed_buttons
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoshell_contracts::input_bits;

    #[test]
    fn predicts_and_detects_misprediction() {
        let mut q: InputQueue<32> = InputQueue::new(1, 0);
        assert!(q.add_confirmed_input(1, input_bits::RIGHT));

        let (p1, c1) = q.get_input_for_frame(1);
        assert!(c1);
        assert_eq!(p1.buttons, input_bits::RIGHT);

        // Predict frames 2 and 3 (repeats RIGHT).
        let (p2, c2) = q.get_input_for_frame(2);
        assert!(!c2);
        assert_eq!(p2.buttons, input_bits::RIGHT);

        let (p3, c3) = q.get_input_for_frame(3);
        assert!(!c3);
        assert_eq!(p3.buttons, input_bits::RIGHT);
        assert_eq!(q.first_incorrect_frame(), None);

        // Frame 2 confirms RIGHT (matches prediction), frame 3 confirms LEFT (misprediction!).
        assert!(q.add_confirmed_input(2, input_bits::RIGHT));
        assert_eq!(q.first_incorrect_frame(), None);
        assert!(q.add_confirmed_input(3, input_bits::LEFT));
        assert_eq!(q.first_incorrect_frame(), Some(3));
        assert_eq!(q.last_confirmed_frame(), 3);

        q.reset_prediction(3);
        assert_eq!(q.first_incorrect_frame(), None);
        let (p3_after, c3_after) = q.get_input_for_frame(3);
        assert!(c3_after);
        assert_eq!(p3_after.buttons, input_bits::LEFT);
    }

    #[test]
    fn handles_out_of_order_delivery_and_input_delay() {
        let mut q: InputQueue<32> = InputQueue::new(0, 2);
        assert_eq!(q.last_confirmed_frame(), 2);
        assert_eq!(q.confirmed_buttons_at(1), Some(0));
        assert_eq!(q.confirmed_buttons_at(2), Some(0));

        // Local input added at current_frame=0 schedules for frame 3.
        let target = q.add_local_input(0, input_bits::LP);
        assert_eq!(target, 3);
        assert_eq!(q.confirmed_buttons_at(3), Some(input_bits::LP));

        // Out-of-order remote queue: frame 5 arrives before frame 4.
        let mut remote: InputQueue<32> = InputQueue::new(1, 0);
        assert!(remote.add_confirmed_input(1, input_bits::RIGHT));
        assert!(remote.add_confirmed_input(2, input_bits::RIGHT));
        assert!(remote.add_confirmed_input(3, input_bits::RIGHT));
        assert!(remote.add_confirmed_input(5, input_bits::DOWN));
        assert_eq!(remote.last_confirmed_frame(), 3);
        assert_eq!(remote.highest_confirmed_frame(), 5);

        // Now frame 4 arrives, advancing contiguous frontier to 5.
        assert!(remote.add_confirmed_input(4, input_bits::LEFT));
        assert_eq!(remote.last_confirmed_frame(), 5);
        assert_eq!(remote.confirmed_buttons_at(5), Some(input_bits::DOWN));
    }
}
