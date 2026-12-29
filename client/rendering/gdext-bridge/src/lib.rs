//! `godot-rust` GDExtension bridge (`WS4`) exposing deterministic `sim-core`
//! snapshots to Godot 4.8+ Forward+ presentation nodes across a strict boundary.
//!
//! Console-ready guarantees:
//! - Zero OS-specific assumptions, host-only paths, or desktop syscalls.
//! - Presentation scripts may ONLY push `InputMap`-derived button bitmasks and
//!   read immutable `FrameSnapshot` telemetry; they can never mutate `GameState`
//!   fields directly.

#![deny(missing_docs)]

pub mod telemetry;

use godot::prelude::*;
use penance_contracts::{
    BoxBounds, CameraImpulse, FighterSnapshot, FrameSnapshot, InputPacket, SfxEvent, Vec2Fixed,
    VfxEvent,
};
use sim_core::{GameState, step};
use telemetry::{
    CameraTraumaSummary, WorldRect, action_name, active_camera_impulses_slice,
    active_hitboxes_slice, active_hurtboxes_slice, active_sfx_events_slice,
    active_vfx_events_slice, bps_to_norm, clamp_player_index, facing_name, facing_sign,
    fighter_slug, fixed_to_world, hp_ratio, is_system_lockout, overclock_millicells_to_cells,
    penance_millistocks_to_stocks, sfx_cue_name, summarize_camera_impulses, vec2_fixed_to_world,
    vfx_effect_name,
};

struct PenanceExtension;

#[allow(unsafe_code)]
#[gdextension]
unsafe impl ExtensionLibrary for PenanceExtension {}

/// Pure-Rust presentation bridge core testable without a running Godot engine.
///
/// Owns `GameState` privately and exposes only deterministic stepping plus
/// read-only `FrameSnapshot` telemetry.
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

    /// Reset the simulation to a clean round start for `p1_id` vs `p2_id`.
    pub fn reset(&mut self, p1_id: u32, p2_id: u32) -> FrameSnapshot {
        self.state = GameState::new_match(p1_id, p2_id);
        self.latest_snapshot = self.state.to_snapshot();
        self.latest_snapshot
    }

    /// Advance the simulation by one 60 FPS tick using `InputMap`-derived bitmasks.
    pub fn step_inputs(&mut self, p1_buttons: u16, p2_buttons: u16) -> FrameSnapshot {
        let next_frame = self.state.frame_number.saturating_add(1);
        let inputs = [
            InputPacket::new(next_frame, 0, p1_buttons),
            InputPacket::new(next_frame, 1, p2_buttons),
        ];
        self.latest_snapshot = step(&mut self.state, inputs);
        self.latest_snapshot
    }

    /// Borrow the latest immutable `FrameSnapshot`.
    #[inline]
    pub fn snapshot(&self) -> &FrameSnapshot {
        &self.latest_snapshot
    }

    /// Borrow a fighter snapshot with safe clamped player slot indexing (`0` or `1`).
    #[inline]
    pub fn fighter(&self, player_index: i64) -> &FighterSnapshot {
        &self.latest_snapshot.fighters[clamp_player_index(player_index)]
    }

    /// Return the fighter's world-space pushbox rectangle.
    #[inline]
    pub fn fighter_pushbox_world(&self, player_index: i64) -> WorldRect {
        WorldRect::from_box_bounds(self.fighter(player_index).pushbox)
    }

    /// Return active hitboxes slice for a fighter.
    #[inline]
    pub fn fighter_hitboxes(&self, player_index: i64) -> &[BoxBounds] {
        active_hitboxes_slice(self.fighter(player_index))
    }

    /// Return active hurtboxes slice for a fighter.
    #[inline]
    pub fn fighter_hurtboxes(&self, player_index: i64) -> &[BoxBounds] {
        active_hurtboxes_slice(self.fighter(player_index))
    }

    /// Return active SFX events emitted on the latest tick.
    #[inline]
    pub fn sfx_events(&self) -> &[SfxEvent] {
        active_sfx_events_slice(&self.latest_snapshot)
    }

    /// Return active VFX events emitted on the latest tick.
    #[inline]
    pub fn vfx_events(&self) -> &[VfxEvent] {
        active_vfx_events_slice(&self.latest_snapshot)
    }

    /// Return active camera impulses emitted on the latest tick.
    #[inline]
    pub fn camera_impulses(&self) -> &[CameraImpulse] {
        active_camera_impulses_slice(&self.latest_snapshot)
    }

    /// Summarize camera trauma and impulse direction for the latest tick.
    #[inline]
    pub fn camera_trauma_summary(&self) -> CameraTraumaSummary {
        summarize_camera_impulses(&self.latest_snapshot)
    }

    /// Returns `true` when either fighter currently has logical hit-stop freeze frames remaining.
    #[inline]
    pub fn is_any_hitstop_active(&self) -> bool {
        self.latest_snapshot.fighters[0].hitstop_remaining > 0
            || self.latest_snapshot.fighters[1].hitstop_remaining > 0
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
        self.core
            .reset(p1_fighter_id.max(1) as u32, p2_fighter_id.max(1) as u32);
    }

    /// Step simulation one fixed 60 FPS tick and return the current frame checksum as `i64`.
    #[func]
    pub fn step_tick(&mut self, p1_buttons: i64, p2_buttons: i64) -> i64 {
        let snap = self.core.step_inputs(p1_buttons as u16, p2_buttons as u16);
        snap.checksum as i64
    }

    /// Return the frozen contract ABI version (`CONTRACT_VERSION`).
    #[func]
    pub fn get_contract_version(&self) -> i64 {
        i64::from(self.core.snapshot().contract_version)
    }

    /// Return current simulation frame number.
    #[func]
    pub fn get_frame_number(&self) -> i64 {
        self.core.snapshot().frame_number as i64
    }

    /// Return current rolling FNV-1a checksum as `i64`.
    #[func]
    pub fn get_checksum(&self) -> i64 {
        self.core.snapshot().checksum as i64
    }

    /// Return current rolling FNV-1a checksum formatted as 16-digit lowercase hex.
    #[func]
    pub fn get_checksum_hex(&self) -> GString {
        GString::from(format!("{:016x}", self.core.snapshot().checksum).as_str())
    }

    /// Return 1-based current round index.
    #[func]
    pub fn get_round_number(&self) -> i64 {
        i64::from(self.core.snapshot().round_number)
    }

    /// Return remaining round clock in 60 FPS frames.
    #[func]
    pub fn get_round_timer_frames(&self) -> i64 {
        i64::from(self.core.snapshot().round_timer_frames)
    }

    /// Return fighter numeric ID.
    #[func]
    pub fn get_fighter_id(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).fighter_id)
    }

    /// Return canonical fighter manifest slug (`"vex-09"`, `"kiln-4"`, etc.).
    #[func]
    pub fn get_fighter_slug(&self, player_index: i64) -> GString {
        GString::from(fighter_slug(self.core.fighter(player_index).fighter_id))
    }

    /// Convert fighter Q16.16 position to presentation `Vector2` (float conversion
    /// occurs strictly at the presentation boundary, never inside `sim-core`).
    #[func]
    pub fn get_fighter_position(&self, player_index: i64) -> Vector2 {
        let [x, y] = vec2_fixed_to_world(self.core.fighter(player_index).position);
        Vector2::new(x, y)
    }

    /// Return raw Q16.16 fighter position as `Vector2i`.
    #[func]
    pub fn get_fighter_position_fixed(&self, player_index: i64) -> Vector2i {
        let pos = self.core.fighter(player_index).position;
        Vector2i::new(pos.x, pos.y)
    }

    /// Convert fighter Q16.16 velocity to presentation `Vector2` (world units per tick).
    #[func]
    pub fn get_fighter_velocity(&self, player_index: i64) -> Vector2 {
        let [vx, vy] = vec2_fixed_to_world(self.core.fighter(player_index).velocity);
        Vector2::new(vx, vy)
    }

    /// Return raw Q16.16 fighter velocity as `Vector2i`.
    #[func]
    pub fn get_fighter_velocity_fixed(&self, player_index: i64) -> Vector2i {
        let vel = self.core.fighter(player_index).velocity;
        Vector2i::new(vel.x, vel.y)
    }

    /// Return signed horizontal facing (`-1` for left, `+1` for right).
    #[func]
    pub fn get_fighter_facing_sign(&self, player_index: i64) -> i64 {
        i64::from(facing_sign(self.core.fighter(player_index).facing))
    }

    /// Return canonical facing direction string (`"FacingLeft"` or `"FacingRight"`).
    #[func]
    pub fn get_fighter_facing_name(&self, player_index: i64) -> GString {
        GString::from(facing_name(self.core.fighter(player_index).facing))
    }

    /// Return current action/move identifier.
    #[func]
    pub fn get_fighter_action_id(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).action_id)
    }

    /// Return canonical human-readable action name.
    #[func]
    pub fn get_fighter_action_name(&self, player_index: i64) -> GString {
        GString::from(action_name(self.core.fighter(player_index).action_id))
    }

    /// Return elapsed 60 FPS frames within current action.
    #[func]
    pub fn get_fighter_action_frame(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).action_frame)
    }

    /// Return remaining logical hit-stop freeze frames for a fighter.
    #[func]
    pub fn get_fighter_hitstop_remaining(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).hitstop_remaining)
    }

    /// Return `true` when either fighter currently has logical hit-stop remaining.
    #[func]
    pub fn is_any_hitstop_active(&self) -> bool {
        self.core.is_any_hitstop_active()
    }

    /// Return current fighter HP.
    #[func]
    pub fn get_fighter_hp(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).hp)
    }

    /// Return maximum fighter HP.
    #[func]
    pub fn get_fighter_max_hp(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).max_hp)
    }

    /// Return normalized `[0.0, 1.0]` fighter health ratio.
    #[func]
    pub fn get_fighter_hp_ratio(&self, player_index: i64) -> f32 {
        let f = self.core.fighter(player_index);
        hp_ratio(f.hp, f.max_hp)
    }

    /// Return fighter Overclock Thermal Core in milli-cells (`0..=6000`).
    #[func]
    pub fn get_fighter_overclock_millicells(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).overclock_millicells)
    }

    /// Return fighter Overclock Thermal Core in cell units (`0.0..=6.0`).
    #[func]
    pub fn get_fighter_overclock_cells(&self, player_index: i64) -> f32 {
        overclock_millicells_to_cells(self.core.fighter(player_index).overclock_millicells)
    }

    /// Return fighter Penance Super Gauge in milli-stocks (`0..=3000`).
    #[func]
    pub fn get_fighter_penance_millistocks(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).penance_millistocks)
    }

    /// Return fighter Penance Super Gauge in stock units (`0.0..=3.0`).
    #[func]
    pub fn get_fighter_penance_stocks(&self, player_index: i64) -> f32 {
        penance_millistocks_to_stocks(self.core.fighter(player_index).penance_millistocks)
    }

    /// Return `true` when fighter is currently in Thermal Meltdown.
    #[func]
    pub fn is_fighter_in_meltdown(&self, player_index: i64) -> bool {
        self.core.fighter(player_index).in_meltdown != 0
    }

    /// Return remaining Thermal Meltdown recovery frames (`0..=600`).
    #[func]
    pub fn get_fighter_meltdown_timer(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).meltdown_timer)
    }

    /// Return `true` when fighter is currently in 82-frame System Lockout.
    #[func]
    pub fn is_fighter_in_system_lockout(&self, player_index: i64) -> bool {
        is_system_lockout(self.core.fighter(player_index))
    }

    /// Return signed frame advantage relative to opponent.
    #[func]
    pub fn get_fighter_frame_advantage(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).frame_advantage)
    }

    /// Return current active combo hit count.
    #[func]
    pub fn get_fighter_combo_count(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).combo_count)
    }

    /// Return fighter pushbox converted to Godot world `Rect2(left, bottom, width, height)`.
    #[func]
    pub fn get_fighter_pushbox(&self, player_index: i64) -> Rect2 {
        world_rect_to_godot(self.core.fighter_pushbox_world(player_index))
    }

    /// Return active fighter hitboxes converted to Godot world `Rect2` entries.
    #[func]
    pub fn get_fighter_active_hitboxes(&self, player_index: i64) -> Array<Rect2> {
        let mut out = Array::new();
        for &b in self.core.fighter_hitboxes(player_index) {
            out.push(world_rect_to_godot(WorldRect::from_box_bounds(b)));
        }
        out
    }

    /// Return active fighter hurtboxes converted to Godot world `Rect2` entries.
    #[func]
    pub fn get_fighter_active_hurtboxes(&self, player_index: i64) -> Array<Rect2> {
        let mut out = Array::new();
        for &b in self.core.fighter_hurtboxes(player_index) {
            out.push(world_rect_to_godot(WorldRect::from_box_bounds(b)));
        }
        out
    }

    /// Return number of VFX events emitted on the latest tick.
    #[func]
    pub fn get_vfx_event_count(&self) -> i64 {
        self.core.vfx_events().len() as i64
    }

    /// Return all VFX events emitted on the latest tick.
    #[func]
    pub fn get_vfx_events(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for evt in self.core.vfx_events() {
            out.push(&vfx_event_to_dict(evt));
        }
        out
    }

    /// Return number of SFX events emitted on the latest tick.
    #[func]
    pub fn get_sfx_event_count(&self) -> i64 {
        self.core.sfx_events().len() as i64
    }

    /// Return all SFX events emitted on the latest tick.
    #[func]
    pub fn get_sfx_events(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for evt in self.core.sfx_events() {
            out.push(&sfx_event_to_dict(evt));
        }
        out
    }

    /// Return number of camera impulses emitted on the latest tick.
    #[func]
    pub fn get_camera_impulse_count(&self) -> i64 {
        self.core.camera_impulses().len() as i64
    }

    /// Return all camera impulses emitted on the latest tick.
    #[func]
    pub fn get_camera_impulses(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for imp in self.core.camera_impulses() {
            out.push(&camera_impulse_to_dict(imp));
        }
        out
    }

    /// Return maximum normalized camera trauma (`0.0..=1.0`) emitted on the latest tick.
    #[func]
    pub fn get_camera_trauma(&self) -> f32 {
        self.core.camera_trauma_summary().max_trauma_norm
    }

    /// Return longest camera trauma decay duration in 60 FPS frames for the latest tick.
    #[func]
    pub fn get_camera_trauma_decay_frames(&self) -> i64 {
        i64::from(self.core.camera_trauma_summary().max_decay_frames)
    }

    /// Return summed world-space camera impulse direction vector for the latest tick.
    #[func]
    pub fn get_camera_impulse_direction(&self) -> Vector2 {
        let [x, y] = self.core.camera_trauma_summary().net_direction_world;
        Vector2::new(x, y)
    }

    /// Export the complete immutable `FrameSnapshot` as a canonical Godot `Dictionary`
    /// matching `/contracts/mocks/sample_frame_snapshot.json` for seamless consumption
    /// by WS4 rendering, WS5 audio, and WS6 HUD nodes.
    #[func]
    pub fn get_frame_snapshot(&self) -> VarDictionary {
        snapshot_to_dict(self.core.snapshot())
    }
}

#[inline]
fn world_rect_to_godot(rect: WorldRect) -> Rect2 {
    Rect2::new(
        Vector2::new(rect.left, rect.bottom),
        Vector2::new(rect.width, rect.height),
    )
}

fn vec2_fixed_to_dict(v: Vec2Fixed) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("x", i64::from(v.x));
    let _ = d.insert("y", i64::from(v.y));
    d
}

fn box_bounds_to_dict(b: BoxBounds) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("left", i64::from(b.left));
    let _ = d.insert("top", i64::from(b.top));
    let _ = d.insert("right", i64::from(b.right));
    let _ = d.insert("bottom", i64::from(b.bottom));
    d
}

fn fighter_to_dict(f: &FighterSnapshot) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("fighter_id", i64::from(f.fighter_id));
    let _ = d.insert("fighter_slug", fighter_slug(f.fighter_id));
    let _ = d.insert("position", &vec2_fixed_to_dict(f.position));
    let _ = d.insert(
        "position_world",
        Vector2::new(fixed_to_world(f.position.x), fixed_to_world(f.position.y)),
    );
    let _ = d.insert("velocity", &vec2_fixed_to_dict(f.velocity));
    let _ = d.insert(
        "velocity_world",
        Vector2::new(fixed_to_world(f.velocity.x), fixed_to_world(f.velocity.y)),
    );
    let _ = d.insert("facing", facing_name(f.facing));
    let _ = d.insert("facing_sign", i64::from(facing_sign(f.facing)));
    let _ = d.insert("in_meltdown", i64::from(f.in_meltdown));
    let _ = d.insert("in_system_lockout", is_system_lockout(f));
    let _ = d.insert("action_id", i64::from(f.action_id));
    let _ = d.insert("action_name", action_name(f.action_id));
    let _ = d.insert("action_frame", i64::from(f.action_frame));
    let _ = d.insert("hitstop_remaining", i64::from(f.hitstop_remaining));
    let _ = d.insert("overclock_millicells", i64::from(f.overclock_millicells));
    let _ = d.insert("penance_millistocks", i64::from(f.penance_millistocks));
    let _ = d.insert("meltdown_timer", i64::from(f.meltdown_timer));
    let _ = d.insert("hp", i64::from(f.hp));
    let _ = d.insert("max_hp", i64::from(f.max_hp));
    let _ = d.insert("frame_advantage", i64::from(f.frame_advantage));
    let _ = d.insert("combo_count", i64::from(f.combo_count));
    let _ = d.insert("pushbox", &box_bounds_to_dict(f.pushbox));

    let mut hitboxes = Array::<VarDictionary>::new();
    for &b in active_hitboxes_slice(f) {
        hitboxes.push(&box_bounds_to_dict(b));
    }
    let _ = d.insert("active_hitboxes", &hitboxes);

    let mut hurtboxes = Array::<VarDictionary>::new();
    for &b in active_hurtboxes_slice(f) {
        hurtboxes.push(&box_bounds_to_dict(b));
    }
    let _ = d.insert("active_hurtboxes", &hurtboxes);
    d
}

fn vfx_event_to_dict(evt: &VfxEvent) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("effect_id", vfx_effect_name(evt.effect_id));
    let _ = d.insert("effect_id_raw", i64::from(evt.effect_id));
    let _ = d.insert("severity", i64::from(evt.severity));
    let _ = d.insert("location", &vec2_fixed_to_dict(evt.location));
    let _ = d.insert(
        "location_world",
        Vector2::new(
            fixed_to_world(evt.location.x),
            fixed_to_world(evt.location.y),
        ),
    );
    let _ = d.insert("mirror", i64::from(evt.mirror));
    d
}

fn sfx_event_to_dict(evt: &SfxEvent) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("sound_cue_id", sfx_cue_name(evt.sound_cue_id));
    let _ = d.insert("sound_cue_id_raw", i64::from(evt.sound_cue_id));
    let _ = d.insert("intensity_bps", i64::from(evt.intensity_bps));
    let _ = d.insert("intensity_norm", bps_to_norm(evt.intensity_bps));
    let _ = d.insert("location", &vec2_fixed_to_dict(evt.location));
    let _ = d.insert(
        "location_world",
        Vector2::new(
            fixed_to_world(evt.location.x),
            fixed_to_world(evt.location.y),
        ),
    );
    d
}

fn camera_impulse_to_dict(imp: &CameraImpulse) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("trauma_bps", i64::from(imp.trauma_bps));
    let _ = d.insert("trauma_norm", bps_to_norm(imp.trauma_bps));
    let _ = d.insert("decay_frames", i64::from(imp.decay_frames));
    let _ = d.insert("direction", &vec2_fixed_to_dict(imp.direction));
    let _ = d.insert(
        "direction_world",
        Vector2::new(
            fixed_to_world(imp.direction.x),
            fixed_to_world(imp.direction.y),
        ),
    );
    d
}

fn snapshot_to_dict(snap: &FrameSnapshot) -> VarDictionary {
    let mut root = VarDictionary::new();
    let _ = root.insert("contract_version", i64::from(snap.contract_version));
    let _ = root.insert("frame_number", snap.frame_number as i64);
    let _ = root.insert("checksum", snap.checksum as i64);
    let _ = root.insert(
        "checksum_hex",
        &GString::from(format!("{:016x}", snap.checksum).as_str()),
    );
    let _ = root.insert("round_number", i64::from(snap.round_number));
    let _ = root.insert("round_timer_frames", i64::from(snap.round_timer_frames));

    let mut fighters = Array::<VarDictionary>::new();
    for f in &snap.fighters {
        fighters.push(&fighter_to_dict(f));
    }
    let _ = root.insert("fighters", &fighters);

    let mut vfx = Array::<VarDictionary>::new();
    for evt in active_vfx_events_slice(snap) {
        vfx.push(&vfx_event_to_dict(evt));
    }
    let _ = root.insert("vfx_events", &vfx);

    let mut sfx = Array::<VarDictionary>::new();
    for evt in active_sfx_events_slice(snap) {
        sfx.push(&sfx_event_to_dict(evt));
    }
    let _ = root.insert("sfx_events", &sfx);

    let mut impulses = Array::<VarDictionary>::new();
    for imp in active_camera_impulses_slice(snap) {
        impulses.push(&camera_impulse_to_dict(imp));
    }
    let _ = root.insert("camera_impulses", &impulses);

    let trauma = summarize_camera_impulses(snap);
    let _ = root.insert("camera_trauma_norm", trauma.max_trauma_norm);
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use penance_contracts::{
        MELTDOWN_DURATION_FRAMES, OVERCLOCK_MAX_MILLICELLS, SfxCueId, input_bits, universal_action,
    };

    #[test]
    fn bridge_core_steps_deterministically() {
        let mut a = SimBridgeCore::new(1, 3);
        let mut b = SimBridgeCore::new(1, 3);
        for tick in 0..600u32 {
            let p1 = match tick % 15 {
                0..=4 => input_bits::RIGHT,
                5 => input_bits::UP | input_bits::RIGHT,
                6..=9 => input_bits::LEFT,
                10..=11 => input_bits::MP | input_bits::MK,
                _ => 0,
            };
            let p2 = match tick % 12 {
                0..=5 => input_bits::LEFT,
                6 => input_bits::DOWN,
                _ => input_bits::RIGHT,
            };
            let sa = a.step_inputs(p1, p2);
            let sb = b.step_inputs(p1, p2);
            assert_eq!(sa.checksum, sb.checksum, "Desync at tick {tick}");
            assert_eq!(sa, sb);
        }
        assert_eq!(a.snapshot().frame_number, 600);
    }

    #[test]
    fn bridge_core_exposes_boxes_and_reset_parity() {
        let mut core = SimBridgeCore::new(1, 3);
        let initial_checksum = core.snapshot().checksum;

        let p1_push = core.fighter_pushbox_world(0);
        let p2_push = core.fighter_pushbox_world(1);
        assert!(p1_push.width > 0.0 && p1_push.height > 0.0);
        assert!(p2_push.width > 0.0 && p2_push.height > 0.0);
        assert!(p1_push.center()[0] < p2_push.center()[0]);
        assert!(!core.fighter_hurtboxes(0).is_empty());
        assert!(!core.fighter_hurtboxes(1).is_empty());

        for _ in 0..30 {
            core.step_inputs(input_bits::RIGHT, input_bits::LEFT);
        }
        assert_eq!(core.snapshot().frame_number, 30);
        assert_ne!(core.snapshot().checksum, initial_checksum);

        let reset_snap = core.reset(1, 3);
        assert_eq!(reset_snap.frame_number, 0);
        assert_eq!(reset_snap.checksum, initial_checksum);
    }

    #[test]
    fn bridge_core_captures_meltdown_sfx_vfx_and_camera_trauma() {
        let mut core = SimBridgeCore::new(1, 3);
        assert_eq!(
            core.fighter(0).overclock_millicells,
            OVERCLOCK_MAX_MILLICELLS
        );

        // Drain all 6 cells by issuing Breach Impact whenever idle so both
        // Phase 0 (1f) and Phase 1 (26f) Breach Impact durations trigger Meltdown cleanly.
        let mut saw_meltdown = false;
        for _ in 0..400 {
            let p1_bits = if core.fighter(0).action_id == universal_action::IDLE {
                input_bits::MACRO_BREACH
            } else {
                0
            };
            core.step_inputs(p1_bits, 0);
            if core.fighter(0).in_meltdown != 0 {
                saw_meltdown = true;
                assert_eq!(core.fighter(0).overclock_millicells, 0);
                assert_eq!(core.fighter(0).meltdown_timer, MELTDOWN_DURATION_FRAMES);
                assert_eq!(core.fighter(0).action_id, universal_action::BREACH_IMPACT);
                assert!(
                    core.sfx_events()
                        .iter()
                        .any(|e| e.sound_cue_id == SfxCueId::MeltdownAlarm as u16)
                );
                assert!(!core.vfx_events().is_empty());
                let trauma = core.camera_trauma_summary();
                assert!(trauma.impulse_count >= 1);
                assert!(trauma.max_trauma_norm > 0.0);
                assert!(trauma.max_decay_frames > 0);
                break;
            }
        }
        assert!(
            saw_meltdown,
            "Expected Breach Impact loop to trigger Thermal Meltdown"
        );
    }

    #[test]
    fn bridge_core_clamps_invalid_player_indices() {
        let core = SimBridgeCore::new(1, 3);
        assert_eq!(core.fighter(-5).fighter_id, 1);
        assert_eq!(core.fighter(0).fighter_id, 1);
        assert_eq!(core.fighter(1).fighter_id, 3);
        assert_eq!(core.fighter(42).fighter_id, 3);
    }
}
