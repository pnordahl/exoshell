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

use std::net::SocketAddr;

use exoshell_netcode::{
    P2PSession, RollbackError, SessionConfig, SessionState, SessionStats, UdpPeerSocket,
};
use godot::prelude::*;
use penance_contracts::{
    BoxBounds, CameraImpulse, FighterSnapshot, FrameSnapshot, InputPacket, SfxEvent, Vec2Fixed,
    VfxEvent,
};
use qa_sim::ai::{CpuAgent, CpuTier};
use sim_core::{FighterMoveset, GameState, default_moveset, step_with_movesets};
use telemetry::{
    CameraTraumaSummary, SuperCameraHook, WorldRect, action_name, active_camera_impulses_slice,
    active_hitboxes_slice, active_hurtboxes_slice, active_sfx_events_slice,
    active_vfx_events_slice, bps_to_norm, clamp_player_index, detect_super_camera_hook,
    facing_name, facing_sign, fighter_slug, fixed_to_world, hp_ratio,
    is_critical_flatline_vitality, is_system_lockout, overclock_millicells_to_cells,
    override_millistocks_to_stocks, sfx_cue_name, summarize_camera_impulses, vec2_fixed_to_world,
    vfx_effect_name,
};

struct ExoshellExtension;

#[allow(unsafe_code)]
#[gdextension]
unsafe impl ExtensionLibrary for ExoshellExtension {}

/// Pure-Rust presentation bridge core testable without a running Godot engine.
///
/// Owns `GameState`, optional YAML-loaded movesets, and an optional live UDP
/// [`P2PSession`] privately, exposing only deterministic stepping plus
/// read-only `FrameSnapshot` telemetry.
pub struct SimBridgeCore {
    state: GameState,
    movesets: [FighterMoveset; 2],
    latest_snapshot: FrameSnapshot,
    p2p_session: Option<P2PSession<UdpPeerSocket>>,
    p2p_last_error: Option<String>,
    cpu_agent: Option<CpuAgent>,
    cpu_seed: u64,
}

impl SimBridgeCore {
    /// Initialize a deterministic 1v1 simulation match (`p1_id` vs `p2_id`).
    pub fn new(p1_id: u32, p2_id: u32) -> Self {
        let state = GameState::new_match(p1_id, p2_id);
        let latest_snapshot = state.to_snapshot();
        Self {
            state,
            movesets: [*default_moveset(p1_id), *default_moveset(p2_id)],
            latest_snapshot,
            p2p_session: None,
            p2p_last_error: None,
            cpu_agent: None,
            cpu_seed: 2026_0001,
        }
    }

    /// Reset the simulation to a clean round start for `p1_id` vs `p2_id`
    /// and exit any active P2P session.
    pub fn reset(&mut self, p1_id: u32, p2_id: u32) -> FrameSnapshot {
        self.p2p_session = None;
        self.p2p_last_error = None;
        self.state = GameState::new_match(p1_id, p2_id);
        self.movesets = [*default_moveset(p1_id), *default_moveset(p2_id)];
        if let Some(prev) = self.cpu_agent {
            self.cpu_agent = Some(CpuAgent::new(prev.tier, 1, self.cpu_seed, p2_id));
        }
        self.latest_snapshot = self.state.to_snapshot();
        self.latest_snapshot
    }

    /// Enable or disable the deterministic `qa-sim` CPU opponent on P2 (slot 1).
    pub fn configure_cpu_opponent(&mut self, enabled: bool, tier_name: &str, seed: u64) -> bool {
        if !enabled {
            self.cpu_agent = None;
            return true;
        }
        let tier = CpuTier::parse_str(tier_name).unwrap_or(CpuTier::Veteran);
        self.cpu_seed = seed;
        let p2_id = self.state.fighters[1].fighter_id;
        self.cpu_agent = Some(CpuAgent::new(tier, 1, seed, p2_id));
        true
    }

    /// Returns `true` when the deterministic CPU opponent is controlling P2.
    #[inline]
    pub fn is_cpu_enabled(&self) -> bool {
        self.cpu_agent.is_some()
    }

    /// Returns the active CPU difficulty tier slug (`"off"`, `"rookie"`, `"operator"`,
    /// `"veteran"`, `"master"`, `"grandmaster"`).
    #[inline]
    pub fn cpu_tier_name(&self) -> &'static str {
        self.cpu_agent.map(|a| a.tier.as_str()).unwrap_or("off")
    }

    /// Evaluate the deterministic `qa-sim` CPU agent for P2 and advance the simulation by one tick.
    pub fn step_vs_cpu(&mut self, p1_buttons: u16) -> FrameSnapshot {
        let p2_buttons = if let Some(agent) = self.cpu_agent.as_mut() {
            agent
                .next_input(&self.state, &self.movesets[1], &self.movesets[0])
                .buttons
        } else {
            0
        };
        self.step_inputs(p1_buttons, p2_buttons)
    }

    /// Parse and install a declarative `fighter.yaml` moveset for player slot `0` or `1`.
    pub fn load_fighter_yaml(&mut self, player_index: i64, yaml_text: &str) -> Result<(), String> {
        let idx = clamp_player_index(player_index);
        let parsed = FighterMoveset::parse_yaml(yaml_text)
            .map_err(|e| format!("Failed to parse fighter YAML for slot {idx}: {e:?}"))?;
        self.movesets[idx] = parsed;
        Ok(())
    }

    /// Advance the local simulation by one 60 FPS tick using `InputMap`-derived bitmasks.
    pub fn step_inputs(&mut self, p1_buttons: u16, p2_buttons: u16) -> FrameSnapshot {
        let next_frame = self.state.frame_number.saturating_add(1);
        let inputs = [
            InputPacket::new(next_frame, 0, p1_buttons),
            InputPacket::new(next_frame, 1, p2_buttons),
        ];
        self.latest_snapshot = step_with_movesets(
            &mut self.state,
            inputs,
            [&self.movesets[0], &self.movesets[1]],
        );
        self.latest_snapshot
    }

    /// Start a live non-blocking UDP peer-to-peer GGPO/GGRS rollback session.
    pub fn start_p2p_udp(
        &mut self,
        local_player: u8,
        bind_addr: &str,
        remote_addr: &str,
        p1_id: u32,
        p2_id: u32,
        input_delay: u64,
    ) -> Result<(), String> {
        let local_sock: SocketAddr = bind_addr
            .parse()
            .map_err(|e| format!("Invalid bind_addr '{bind_addr}': {e}"))?;
        let remote_sock: SocketAddr = remote_addr
            .parse()
            .map_err(|e| format!("Invalid remote_addr '{remote_addr}': {e}"))?;
        let socket = UdpPeerSocket::bind(local_sock, remote_sock)
            .map_err(|e| format!("Failed to bind UDP {local_sock} -> {remote_sock}: {e}"))?;

        let mut cfg = SessionConfig::for_player(local_player.min(1));
        cfg.input_delay = input_delay.min(16);
        cfg.disconnect_timeout_ticks = 600;

        let initial_state = GameState::new_match(p1_id, p2_id);
        let session = P2PSession::new(initial_state, cfg, socket)
            .map_err(|e| format!("Failed to initialize P2PSession: {e:?}"))?;

        self.state = *session.state();
        self.movesets = [*default_moveset(p1_id), *default_moveset(p2_id)];
        self.latest_snapshot = self.state.to_snapshot();
        self.p2p_session = Some(session);
        self.p2p_last_error = None;
        Ok(())
    }

    /// Tear down the active UDP P2P session and return to local simulation mode.
    pub fn stop_p2p_udp(&mut self) {
        self.p2p_session = None;
        self.p2p_last_error = None;
    }

    /// Returns `true` when a UDP P2P rollback session is currently active.
    #[inline]
    pub fn is_p2p_active(&self) -> bool {
        self.p2p_session.is_some()
    }

    /// Human-readable P2P lifecycle state (`"OFF"`, `"SYNCHRONIZING"`, `"RUNNING"`, `"DISCONNECTED"`).
    #[inline]
    pub fn p2p_state_name(&self) -> &'static str {
        match self.p2p_session.as_ref().map(P2PSession::session_state) {
            None => "OFF",
            Some(SessionState::Synchronizing) => "SYNCHRONIZING",
            Some(SessionState::Running) => "RUNNING",
            Some(SessionState::Disconnected) => "DISCONNECTED",
        }
    }

    /// Return the latest P2P `SessionStats` snapshot, if a session is active.
    #[inline]
    pub fn p2p_stats(&self) -> Option<SessionStats> {
        self.p2p_session.as_ref().map(P2PSession::stats)
    }

    /// Return the latest P2P error description, if any.
    #[inline]
    pub fn p2p_last_error(&self) -> Option<&str> {
        self.p2p_last_error.as_deref()
    }

    /// Poll remote UDP packets, perform handshake/rollbacks, submit `local_buttons`,
    /// and advance the P2P rollback session by one 60 FPS tick when synchronized.
    pub fn step_p2p_inputs(&mut self, local_buttons: u16) -> Result<FrameSnapshot, String> {
        let Some(session) = self.p2p_session.as_mut() else {
            return Err(String::from("No active P2P session"));
        };

        if let Err(err) = session.poll_remote_clients() {
            let msg = format!("P2P poll error: {err:?}");
            self.p2p_last_error = Some(msg.clone());
            return Err(msg);
        }

        match session.session_state() {
            SessionState::Synchronizing => {
                let _ = session.resend_unacked_inputs();
                self.state = *session.state();
                self.latest_snapshot = self.state.to_snapshot();
                Ok(self.latest_snapshot)
            }
            SessionState::Disconnected => {
                let msg = String::from("P2P peer disconnected");
                self.p2p_last_error = Some(msg.clone());
                Err(msg)
            }
            SessionState::Running => {
                let _ = session.add_local_input(local_buttons);
                match session.advance_frame() {
                    Ok(snap) => {
                        self.state = *session.state();
                        self.latest_snapshot = snap;
                        Ok(snap)
                    }
                    Err(RollbackError::PredictionThresholdReached { .. }) => {
                        let _ = session.resend_unacked_inputs();
                        self.state = *session.state();
                        self.latest_snapshot = self.state.to_snapshot();
                        Ok(self.latest_snapshot)
                    }
                    Err(err) => {
                        let msg = format!("P2P advance error: {err:?}");
                        self.p2p_last_error = Some(msg.clone());
                        Err(msg)
                    }
                }
            }
        }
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

    /// Derive the read-only super-freeze / L3 Flatline camera hook from the latest snapshot.
    #[inline]
    pub fn super_camera_hook(&self) -> SuperCameraHook {
        detect_super_camera_hook(&self.latest_snapshot)
    }

    /// Returns `true` when fighter vitality is at or below 25% (Critical Flatline threshold).
    #[inline]
    pub fn is_critical_flatline_eligible(&self, player_index: i64) -> bool {
        let f = self.fighter(player_index);
        is_critical_flatline_vitality(f.hp, f.max_hp)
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
pub struct ExoshellSimBridge {
    core: SimBridgeCore,
    #[base]
    base: Base<Node>,
}

#[godot_api]
impl INode for ExoshellSimBridge {
    fn init(base: Base<Node>) -> Self {
        Self {
            core: SimBridgeCore::new(1, 3),
            base,
        }
    }
}

#[godot_api]
impl ExoshellSimBridge {
    /// Reset the simulation to a fresh match (`1`=Vex-09, `2`=NULL-0, `3`=Kiln-4, `4`=OPTIC KANE).
    #[func]
    pub fn reset_match(&mut self, p1_fighter_id: i64, p2_fighter_id: i64) {
        self.core
            .reset(p1_fighter_id.max(1) as u32, p2_fighter_id.max(1) as u32);
    }

    /// Load a declarative `fighter.yaml` moveset into player slot `0` or `1`.
    #[func]
    pub fn load_fighter_yaml(&mut self, player_index: i64, yaml_text: GString) -> bool {
        let text = yaml_text.to_string();
        match self.core.load_fighter_yaml(player_index, &text) {
            Ok(()) => true,
            Err(err) => {
                godot_warn!("{err}");
                false
            }
        }
    }

    /// Start a live UDP peer-to-peer rollback session (`local_player`: `0`=P1, `1`=P2).
    #[func]
    pub fn start_p2p_udp(
        &mut self,
        local_player: i64,
        bind_addr: GString,
        remote_addr: GString,
        p1_fighter_id: i64,
        p2_fighter_id: i64,
        input_delay: i64,
    ) -> bool {
        let bind_str = bind_addr.to_string();
        let remote_str = remote_addr.to_string();
        match self.core.start_p2p_udp(
            local_player.clamp(0, 1) as u8,
            &bind_str,
            &remote_str,
            p1_fighter_id.max(1) as u32,
            p2_fighter_id.max(1) as u32,
            input_delay.clamp(0, 16) as u64,
        ) {
            Ok(()) => true,
            Err(err) => {
                godot_warn!("{err}");
                false
            }
        }
    }

    /// Stop any active UDP P2P session and return to local simulation mode.
    #[func]
    pub fn stop_p2p_udp(&mut self) {
        self.core.stop_p2p_udp();
    }

    /// Return `true` when a UDP P2P rollback session is currently active.
    #[func]
    pub fn is_p2p_active(&self) -> bool {
        self.core.is_p2p_active()
    }

    /// Return P2P lifecycle state string (`"OFF"`, `"SYNCHRONIZING"`, `"RUNNING"`, `"DISCONNECTED"`).
    #[func]
    pub fn get_p2p_state(&self) -> GString {
        GString::from(self.core.p2p_state_name())
    }

    /// Return P2P rollback telemetry as a Godot `Dictionary`.
    #[func]
    pub fn get_p2p_stats(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let _ = d.insert("active", self.core.is_p2p_active());
        let _ = d.insert("state", self.core.p2p_state_name());
        if let Some(s) = self.core.p2p_stats() {
            let _ = d.insert("current_frame", s.current_frame as i64);
            let _ = d.insert("confirmed_frame", s.confirmed_frame as i64);
            let _ = d.insert("total_rollbacks", s.total_rollbacks as i64);
            let _ = d.insert("max_rollback_depth", s.max_rollback_depth as i64);
            let _ = d.insert("predicted_frames", s.predicted_frames as i64);
            let _ = d.insert("packets_sent", s.packets_sent as i64);
            let _ = d.insert("packets_received", s.packets_received as i64);
            let _ = d.insert("checksum_checks_passed", s.checksum_checks_passed as i64);
            let _ = d.insert("desyncs_detected", s.desyncs_detected as i64);
            let _ = d.insert("local_frame_advantage", i64::from(s.local_frame_advantage));
        }
        if let Some(err) = self.core.p2p_last_error() {
            let _ = d.insert("last_error", err);
        }
        d
    }

    /// Step active UDP P2P rollback session with local player's `InputMap` bitmask.
    #[func]
    pub fn step_p2p_tick(&mut self, local_buttons: i64) -> i64 {
        match self.core.step_p2p_inputs(local_buttons as u16) {
            Ok(snap) => snap.checksum as i64,
            Err(err) => {
                godot_warn!("{err}");
                self.core.snapshot().checksum as i64
            }
        }
    }

    /// Step simulation one fixed 60 FPS tick and return the current frame checksum as `i64`.
    #[func]
    pub fn step_tick(&mut self, p1_buttons: i64, p2_buttons: i64) -> i64 {
        let snap = self.core.step_inputs(p1_buttons as u16, p2_buttons as u16);
        snap.checksum as i64
    }

    /// Enable or disable the deterministic `qa-sim` CPU opponent on P2 (`rookie`..`grandmaster`).
    #[func]
    pub fn configure_cpu_opponent(&mut self, enabled: bool, tier_name: GString, seed: i64) -> bool {
        let tier_str = tier_name.to_string();
        self.core
            .configure_cpu_opponent(enabled, &tier_str, seed.max(1) as u64)
    }

    /// Return `true` when the deterministic CPU opponent is controlling P2.
    #[func]
    pub fn is_cpu_enabled(&self) -> bool {
        self.core.is_cpu_enabled()
    }

    /// Return active CPU tier name (`"off"`, `"rookie"`, `"operator"`, `"veteran"`, `"master"`, `"grandmaster"`).
    #[func]
    pub fn get_cpu_tier(&self) -> GString {
        GString::from(self.core.cpu_tier_name())
    }

    /// Step simulation one fixed 60 FPS tick with P1 `InputMap` buttons and deterministic `qa-sim` CPU on P2.
    #[func]
    pub fn step_tick_vs_cpu(&mut self, p1_buttons: i64) -> i64 {
        let snap = self.core.step_vs_cpu(p1_buttons as u16);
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

    /// Return fighter Override Super Gauge in milli-stocks (`0..=3000`).
    #[func]
    pub fn get_fighter_override_millistocks(&self, player_index: i64) -> i64 {
        i64::from(self.core.fighter(player_index).penance_millistocks)
    }

    /// Return fighter Override Super Gauge in stock units (`0.0..=3.0`).
    #[func]
    pub fn get_fighter_override_stocks(&self, player_index: i64) -> f32 {
        override_millistocks_to_stocks(self.core.fighter(player_index).penance_millistocks)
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

    /// Return super-freeze level (`0` none, `1` L1, `2` L2, `3` L3 Flatline) from the latest immutable snapshot.
    #[func]
    pub fn get_super_freeze_level(&self) -> i64 {
        i64::from(self.core.super_camera_hook().super_level)
    }

    /// Return `true` when a Level 3 Flatline camera sequence is triggered on the latest tick.
    #[func]
    pub fn is_flatline_triggered(&self) -> bool {
        self.core.super_camera_hook().is_flatline
    }

    /// Return `true` when fighter vitality is at or below 25% (Critical Flatline escalation eligible).
    #[func]
    pub fn is_critical_flatline_eligible(&self, player_index: i64) -> bool {
        self.core.is_critical_flatline_eligible(player_index)
    }

    /// Return the read-only super-freeze / L3 Flatline camera hook dictionary for the latest tick.
    #[func]
    pub fn get_super_camera_hook(&self) -> VarDictionary {
        super_camera_hook_to_dict(self.core.super_camera_hook())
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
    let _ = d.insert("override_millistocks", i64::from(f.penance_millistocks));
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

fn super_camera_hook_to_dict(hook: SuperCameraHook) -> VarDictionary {
    let mut d = VarDictionary::new();
    let _ = d.insert("active", hook.active);
    let _ = d.insert("super_level", i64::from(hook.super_level));
    let _ = d.insert("is_flatline", hook.is_flatline);
    let _ = d.insert("is_critical_flatline", hook.is_critical_flatline);
    let _ = d.insert("attacker_slot", i64::from(hook.attacker_slot));
    let _ = d.insert(
        "attacker_position_world",
        Vector2::new(
            hook.attacker_position_world[0],
            hook.attacker_position_world[1],
        ),
    );
    let _ = d.insert(
        "defender_position_world",
        Vector2::new(
            hook.defender_position_world[0],
            hook.defender_position_world[1],
        ),
    );
    let _ = d.insert("facing_sign", i64::from(hook.facing_sign));
    let _ = d.insert("suggested_duration_sec", hook.suggested_duration_sec);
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

    let super_hook = detect_super_camera_hook(snap);
    let _ = root.insert("super_camera_hook", &super_camera_hook_to_dict(super_hook));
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
        assert!(!core.is_critical_flatline_eligible(0));
        assert!(!core.super_camera_hook().active);
    }

    #[test]
    fn bridge_core_loads_fighter_yaml_movesets() {
        let vex_yaml = include_str!("../../../../data/fighters/vex-09/fighter.yaml");
        let kiln_yaml = include_str!("../../../../data/fighters/kiln-4/fighter.yaml");

        let mut core = SimBridgeCore::new(1, 3);
        core.load_fighter_yaml(0, vex_yaml)
            .expect("vex-09 fighter.yaml must parse into SimBridgeCore");
        core.load_fighter_yaml(1, kiln_yaml)
            .expect("kiln-4 fighter.yaml must parse into SimBridgeCore");

        let snap = core.step_inputs(input_bits::LP, input_bits::LEFT);
        assert_eq!(snap.frame_number, 1);
        assert_ne!(snap.checksum, 0);
    }

    #[test]
    fn bridge_core_live_udp_p2p_session_zero_desync() {
        // Reserve two ephemeral loopback UDP ports cleanly before binding peers.
        let probe_a = match std::net::UdpSocket::bind("127.0.0.1:0") {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return,
            Err(e) => panic!("bind probe A: {e}"),
        };
        let probe_b = match std::net::UdpSocket::bind("127.0.0.1:0") {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return,
            Err(e) => panic!("bind probe B: {e}"),
        };
        let addr_a = probe_a.local_addr().expect("addr A").to_string();
        let addr_b = probe_b.local_addr().expect("addr B").to_string();
        drop(probe_a);
        drop(probe_b);

        let mut p1 = SimBridgeCore::new(1, 3);
        let mut p2 = SimBridgeCore::new(1, 3);
        p1.start_p2p_udp(0, &addr_a, &addr_b, 1, 3, 1)
            .expect("start P1 UDP P2P");
        p2.start_p2p_udp(1, &addr_b, &addr_a, 1, 3, 1)
            .expect("start P2 UDP P2P");
        assert!(p1.is_p2p_active());
        assert_eq!(p1.p2p_state_name(), "SYNCHRONIZING");

        // Handshake + 180 synchronized gameplay frames over real UDP loopback.
        for tick in 0..240u32 {
            let b1 = if tick % 10 < 4 {
                input_bits::RIGHT
            } else if tick % 10 == 5 {
                input_bits::LP
            } else {
                0
            };
            let b2 = if tick % 9 < 3 { input_bits::LEFT } else { 0 };
            if let Err(err) = p1.step_p2p_inputs(b1) {
                if err.contains("PermissionDenied") {
                    p1.stop_p2p_udp();
                    p2.stop_p2p_udp();
                    assert!(!p1.is_p2p_active());
                    assert_eq!(p1.p2p_state_name(), "OFF");
                    return;
                }
                panic!("p1 step: {err}");
            }
            if let Err(err) = p2.step_p2p_inputs(b2) {
                if err.contains("PermissionDenied") {
                    p1.stop_p2p_udp();
                    p2.stop_p2p_udp();
                    return;
                }
                panic!("p2 step: {err}");
            }
            std::thread::sleep(std::time::Duration::from_micros(250));
        }

        assert_eq!(p1.p2p_state_name(), "RUNNING");
        assert_eq!(p2.p2p_state_name(), "RUNNING");
        let s1 = p1.p2p_stats().expect("p1 stats");
        let s2 = p2.p2p_stats().expect("p2 stats");
        assert!(s1.confirmed_frame >= 100);
        assert!(s2.confirmed_frame >= 100);
        assert_eq!(s1.desyncs_detected, 0);
        assert_eq!(s2.desyncs_detected, 0);
        assert!(s1.checksum_checks_passed > 0);
    }

    #[test]
    fn bridge_core_deterministic_cpu_opponent_all_tiers() {
        for tier in ["rookie", "operator", "veteran", "master", "grandmaster"] {
            let mut a = SimBridgeCore::new(1, 2);
            let mut b = SimBridgeCore::new(1, 2);
            assert!(a.configure_cpu_opponent(true, tier, 4242));
            assert!(b.configure_cpu_opponent(true, tier, 4242));
            assert!(a.is_cpu_enabled());
            assert_eq!(a.cpu_tier_name(), tier);

            let mut moved = false;
            let start_p2_x = a.fighter(1).position.x;
            for tick in 0..180u32 {
                let p1_bits = if tick % 12 < 6 { input_bits::RIGHT } else { 0 };
                let sa = a.step_vs_cpu(p1_bits);
                let sb = b.step_vs_cpu(p1_bits);
                assert_eq!(
                    sa.checksum, sb.checksum,
                    "CPU tier {tier} drifted at tick {tick}"
                );
                if sa.fighters[1].position.x != start_p2_x {
                    moved = true;
                }
            }
            assert!(
                moved,
                "CPU tier {tier} should act and move during 180 ticks"
            );
        }
    }
}
