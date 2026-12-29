//! `godot-rust` GDExtension bridge (`WS4`) exposing deterministic `sim-core`
//! snapshots to Godot 4.8+ Forward+ presentation nodes across a strict boundary.

use godot::prelude::*;
use penance_contracts::{FIXED_ONE, FrameSnapshot, InputPacket};
use sim_core::{GameState, step};

struct PenanceExtension;

#[allow(unsafe_code)]
#[gdextension]
unsafe impl ExtensionLibrary for PenanceExtension {}

/// Pure-Rust presentation bridge helper testable without a running Godot engine.
pub struct SimBridgeCore {
    state: GameState,
    latest_snapshot: FrameSnapshot,
}

impl SimBridgeCore {
    /// Initialize a deterministic 1v1 simulation match (`p1_id` vs `p2_id`).
    pub fn new(p1_id: u32, p2_id: u32) -> Self {
        let state = GameState::new_match(p1_id, p2_id);
        let latest_snapshot = state.to_snapshot();
        Self {
            state,
            latest_snapshot,
        }
    }

    /// Advance the simulation by one 60 FPS tick using raw `InputPacket` button bitmasks.
    pub fn step_inputs(&mut self, p1_buttons: u16, p2_buttons: u16) -> FrameSnapshot {
        let next_frame = self.state.frame_number + 1;
        let inputs = [
            InputPacket::new(next_frame, 0, p1_buttons),
            InputPacket::new(next_frame, 1, p2_buttons),
        ];
        self.latest_snapshot = step(&mut self.state, inputs);
        self.latest_snapshot
    }

    /// Borrow the latest immutable `FrameSnapshot`.
    pub fn snapshot(&self) -> &FrameSnapshot {
        &self.latest_snapshot
    }
}

/// Godot 4.8+ node wrapping `SimBridgeCore`.
///
/// Presentation scripts may ONLY push `InputMap`-derived bitmasks and read
/// immutable snapshot metrics; they never mutate simulation state directly.
#[derive(GodotClass)]
#[class(base=Node)]
pub struct PenanceSimBridge {
    core: SimBridgeCore,
    #[base]
    base: Base<Node>,
}

#[godot_api]
impl INode for PenanceSimBridge {
    fn init(base: Base<Node>) -> Self {
        Self {
            core: SimBridgeCore::new(1, 3),
            base,
        }
    }
}

#[godot_api]
impl PenanceSimBridge {
    /// Reset the simulation to a fresh match (`1`=Vex-09, `2`=Sister Null, `3`=Kiln-4, `4`=Archivist Kane).
    #[func]
    pub fn reset_match(&mut self, p1_fighter_id: i64, p2_fighter_id: i64) {
        self.core = SimBridgeCore::new(p1_fighter_id.max(1) as u32, p2_fighter_id.max(1) as u32);
    }

    /// Step simulation one fixed 60 FPS tick and return the current frame checksum as `i64`.
    #[func]
    pub fn step_tick(&mut self, p1_buttons: i64, p2_buttons: i64) -> i64 {
        let snap = self.core.step_inputs(p1_buttons as u16, p2_buttons as u16);
        snap.checksum as i64
    }

    /// Return current simulation frame number.
    #[func]
    pub fn get_frame_number(&self) -> i64 {
        self.core.snapshot().frame_number as i64
    }

    /// Convert fighter Q16.16 position to presentation `Vector2` (float conversion
    /// occurs strictly at the presentation boundary, never inside `sim-core`).
    #[func]
    pub fn get_fighter_position(&self, player_index: i64) -> Vector2 {
        let idx = (player_index as usize).min(1);
        let pos = self.core.snapshot().fighters[idx].position;
        let scale = FIXED_ONE as f32;
        Vector2::new(pos.x as f32 / scale, pos.y as f32 / scale)
    }

    /// Return fighter Overclock Thermal Core in milli-cells (`0..=6000`).
    #[func]
    pub fn get_fighter_overclock_millicells(&self, player_index: i64) -> i64 {
        let idx = (player_index as usize).min(1);
        i64::from(self.core.snapshot().fighters[idx].overclock_millicells)
    }

    /// Return fighter Penance Super Gauge in milli-stocks (`0..=3000`).
    #[func]
    pub fn get_fighter_penance_millistocks(&self, player_index: i64) -> i64 {
        let idx = (player_index as usize).min(1);
        i64::from(self.core.snapshot().fighters[idx].penance_millistocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use penance_contracts::input_bits;

    #[test]
    fn bridge_core_steps_deterministically() {
        let mut a = SimBridgeCore::new(1, 3);
        let mut b = SimBridgeCore::new(1, 3);
        for _ in 0..60 {
            let sa = a.step_inputs(input_bits::RIGHT, input_bits::LEFT);
            let sb = b.step_inputs(input_bits::RIGHT, input_bits::LEFT);
            assert_eq!(sa.checksum, sb.checksum);
        }
        assert_eq!(a.snapshot().frame_number, 60);
    }
}
