//! Flat, stack-allocated POD `GameState` (`<= 64 KB`) for instant rollback snapshots.

use core::mem::size_of;
use penance_contracts::{
    BoxBounds, CONTRACT_VERSION, CameraImpulse, FacingDirection, FighterSnapshot, Fnv1a64,
    FrameSnapshot, INPUT_BUFFER_FRAMES, InputPacket, MAX_ACTIVE_HITBOXES, MAX_ACTIVE_HURTBOXES,
    MAX_CAMERA_IMPULSES, MAX_FIGHTERS, MAX_SFX_EVENTS, MAX_VFX_EVENTS, OVERCLOCK_MAX_MILLICELLS,
    SfxEvent, TICK_RATE_HZ, Vec2Fixed, VfxEvent, universal_action,
};

/// Maximum permitted size of `GameState` in bytes (64 KiB budget for <15 us rollback copies).
pub const MAX_GAME_STATE_BYTES: usize = 65_536;

/// Stage left/right playable floor bounds in Q16.16 world units (`[-8.0, +8.0]`).
pub const STAGE_HALF_WIDTH_FIXED: i32 = 8 * penance_contracts::FIXED_ONE;

/// Default gravity acceleration per 60 FPS tick in Q16.16 (tuned for ~44-frame grounded jump arc).
pub const GRAVITY_FIXED: i32 = -1_100;

/// Default jump launch vertical velocity in Q16.16 (~44-frame airtime with `GRAVITY_FIXED`).
pub const JUMP_VELOCITY_Y_FIXED: i32 = 24_200;

/// Per-fighter deterministic simulation state stored flat inside `GameState`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FighterState {
    /// Stable fighter numeric ID (`1` = Vex-09, `2` = Sister Null, `3` = Kiln-4, `4` = Archivist Kane).
    pub fighter_id: u32,
    /// Current Q16.16 anchor position.
    pub position: Vec2Fixed,
    /// Current Q16.16 velocity per tick.
    pub velocity: Vec2Fixed,
    /// Forward walk speed per tick in Q16.16.
    pub forward_walk_speed: i32,
    /// Backward walk speed per tick in Q16.16.
    pub back_walk_speed: i32,
    /// Current horizontal facing.
    pub facing: FacingDirection,
    /// Non-zero while locked in Thermal Meltdown.
    pub in_meltdown: u8,
    /// Active hitbox count (`0..=MAX_ACTIVE_HITBOXES`).
    pub active_hitbox_count: u8,
    /// Active hurtbox count (`0..=MAX_ACTIVE_HURTBOXES`).
    pub active_hurtbox_count: u8,
    /// Active action or move identifier.
    pub action_id: u32,
    /// Elapsed frames in `action_id`.
    pub action_frame: u32,
    /// Remaining logical hit-stop frames.
    pub hitstop_remaining: u16,
    /// Overclock Thermal Core in milli-cells (`0..=6_000`).
    pub overclock_millicells: u16,
    /// Penance Super Gauge in milli-stocks (`0..=3_000`).
    pub penance_millistocks: u16,
    /// Remaining Meltdown timer in frames (`0..=600`).
    pub meltdown_timer: u16,
    /// Sub-frame accumulator for exact Kinetic Guard `0.5 cells/sec` drain (`0, 1, 2` mod 3).
    pub kinetic_guard_subtick: u8,
    /// Explicit alignment padding.
    pub reserved0: u8,
    /// Signed frame advantage for Training Mode telemetry.
    pub frame_advantage: i16,
    /// Current combo hit counter.
    pub combo_count: u16,
    /// Explicit alignment padding.
    pub reserved1: u16,
    /// Current health points.
    pub hp: i32,
    /// Maximum health points.
    pub max_hp: i32,
    /// Active ground/body pushbox.
    pub pushbox: BoxBounds,
    /// Active hitboxes.
    pub active_hitboxes: [BoxBounds; MAX_ACTIVE_HITBOXES],
    /// Active hurtboxes.
    pub active_hurtboxes: [BoxBounds; MAX_ACTIVE_HURTBOXES],
}

impl FighterState {
    /// Create a fresh fighter state positioned for round start.
    pub const fn new_for_round(
        fighter_id: u32,
        max_hp: i32,
        forward_walk_speed: i32,
        back_walk_speed: i32,
        start_x: i32,
        facing: FacingDirection,
    ) -> Self {
        let mut s = Self {
            fighter_id,
            position: Vec2Fixed::from_raw(start_x, 0),
            velocity: Vec2Fixed::ZERO,
            forward_walk_speed,
            back_walk_speed,
            facing,
            in_meltdown: 0,
            active_hitbox_count: 0,
            active_hurtbox_count: 1,
            action_id: universal_action::IDLE,
            action_frame: 0,
            hitstop_remaining: 0,
            overclock_millicells: OVERCLOCK_MAX_MILLICELLS,
            penance_millistocks: 0,
            meltdown_timer: 0,
            kinetic_guard_subtick: 0,
            reserved0: 0,
            frame_advantage: 0,
            combo_count: 0,
            reserved1: 0,
            hp: max_hp,
            max_hp,
            pushbox: BoxBounds::ZERO,
            active_hitboxes: [BoxBounds::ZERO; MAX_ACTIVE_HITBOXES],
            active_hurtboxes: [BoxBounds::ZERO; MAX_ACTIVE_HURTBOXES],
        };
        s.refresh_boxes();
        s
    }

    /// Recompute deterministic pushbox and standing hurtbox from current Q16.16 position.
    #[inline]
    pub const fn refresh_boxes(&mut self) {
        let half_w = 26_214; // 0.40 units in Q16.16
        let height = 117_965; // 1.80 units in Q16.16
        self.pushbox = BoxBounds {
            left: self.position.x.saturating_sub(half_w),
            top: self.position.y.saturating_add(height),
            right: self.position.x.saturating_add(half_w),
            bottom: self.position.y,
        };
        self.active_hurtboxes[0] = BoxBounds {
            left: self.position.x.saturating_sub(32_768),
            top: self.position.y.saturating_add(124_518),
            right: self.position.x.saturating_add(32_768),
            bottom: self.position.y,
        };
        self.active_hurtbox_count = 1;
    }

    /// Convert to immutable `FighterSnapshot`.
    #[inline]
    pub const fn to_snapshot(&self) -> FighterSnapshot {
        FighterSnapshot {
            fighter_id: self.fighter_id,
            position: self.position,
            velocity: self.velocity,
            facing: self.facing,
            in_meltdown: self.in_meltdown,
            active_hitbox_count: self.active_hitbox_count,
            active_hurtbox_count: self.active_hurtbox_count,
            action_id: self.action_id,
            action_frame: self.action_frame,
            hitstop_remaining: self.hitstop_remaining,
            overclock_millicells: self.overclock_millicells,
            penance_millistocks: self.penance_millistocks,
            meltdown_timer: self.meltdown_timer,
            hp: self.hp,
            max_hp: self.max_hp,
            frame_advantage: self.frame_advantage,
            combo_count: self.combo_count,
            pushbox: self.pushbox,
            active_hitboxes: self.active_hitboxes,
            active_hurtboxes: self.active_hurtboxes,
        }
    }

    /// Mix all deterministic fighter fields into a running FNV-1a checksum.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u32(self.fighter_id);
        hasher.write_i32(self.position.x);
        hasher.write_i32(self.position.y);
        hasher.write_i32(self.velocity.x);
        hasher.write_i32(self.velocity.y);
        hasher.write_u8(self.facing as u8);
        hasher.write_u8(self.in_meltdown);
        hasher.write_u8(self.active_hitbox_count);
        hasher.write_u8(self.active_hurtbox_count);
        hasher.write_u32(self.action_id);
        hasher.write_u32(self.action_frame);
        hasher.write_u16(self.hitstop_remaining);
        hasher.write_u16(self.overclock_millicells);
        hasher.write_u16(self.penance_millistocks);
        hasher.write_u16(self.meltdown_timer);
        hasher.write_u8(self.kinetic_guard_subtick);
        hasher.write_i16(self.frame_advantage);
        hasher.write_u16(self.combo_count);
        hasher.write_i32(self.hp);
        hasher.write_i32(self.max_hp);
        hash_box(&self.pushbox, hasher);
        for i in 0..(self.active_hitbox_count as usize).min(MAX_ACTIVE_HITBOXES) {
            hash_box(&self.active_hitboxes[i], hasher);
        }
        for i in 0..(self.active_hurtbox_count as usize).min(MAX_ACTIVE_HURTBOXES) {
            hash_box(&self.active_hurtboxes[i], hasher);
        }
    }
}

#[inline]
fn hash_box(b: &BoxBounds, hasher: &mut Fnv1a64) {
    hasher.write_i32(b.left);
    hasher.write_i32(b.top);
    hasher.write_i32(b.right);
    hasher.write_i32(b.bottom);
}

/// Complete deterministic combat simulation state (`Copy`, flat POD, `<= 64 KB`).
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct GameState {
    /// Monotonic 60 FPS frame tick counter.
    pub frame_number: u64,
    /// Last computed FNV-1a rolling checksum.
    pub checksum: u64,
    /// Remaining round clock in 60 FPS frames (`99 * 60 == 5940`).
    pub round_timer_frames: u32,
    /// Current round index (`1`-based).
    pub round_number: u8,
    /// Fixed input ring cursor (`0..INPUT_BUFFER_FRAMES`).
    pub input_cursor: u8,
    /// Count of VFX events emitted on the latest tick.
    pub vfx_event_count: u8,
    /// Count of SFX events emitted on the latest tick.
    pub sfx_event_count: u8,
    /// Count of camera impulses emitted on the latest tick.
    pub camera_impulse_count: u8,
    /// Explicit alignment padding.
    pub reserved: [u8; 7],
    /// Two active combatant states `[P1, P2]`.
    pub fighters: [FighterState; MAX_FIGHTERS],
    /// Fixed 4-frame input buffer ring per player.
    pub input_buffer: [[InputPacket; INPUT_BUFFER_FRAMES]; MAX_FIGHTERS],
    /// Fixed-capacity VFX event output buffer for the latest tick.
    pub vfx_events: [VfxEvent; MAX_VFX_EVENTS],
    /// Fixed-capacity SFX event output buffer for the latest tick.
    pub sfx_events: [SfxEvent; MAX_SFX_EVENTS],
    /// Fixed-capacity camera impulse output buffer for the latest tick.
    pub camera_impulses: [CameraImpulse; MAX_CAMERA_IMPULSES],
}

// Compile-time Phase 0 Exit Gate assertion: GameState MUST fit within 64 KiB.
const _: () = assert!(size_of::<GameState>() <= MAX_GAME_STATE_BYTES);

impl GameState {
    /// Construct a fresh 1v1 match state (defaults to Vex-09 vs Kiln-4 starter archetypes).
    pub fn new_match(p1_fighter_id: u32, p2_fighter_id: u32) -> Self {
        let p1 = fighter_preset(
            p1_fighter_id,
            -2 * penance_contracts::FIXED_ONE,
            FacingDirection::FacingRight,
        );
        let p2 = fighter_preset(
            p2_fighter_id,
            2 * penance_contracts::FIXED_ONE,
            FacingDirection::FacingLeft,
        );

        let mut state = Self {
            frame_number: 0,
            checksum: 0,
            round_timer_frames: 99 * TICK_RATE_HZ,
            round_number: 1,
            input_cursor: 0,
            vfx_event_count: 0,
            sfx_event_count: 0,
            camera_impulse_count: 0,
            reserved: [0; 7],
            fighters: [p1, p2],
            input_buffer: [[InputPacket::new(0, 0, 0); INPUT_BUFFER_FRAMES]; MAX_FIGHTERS],
            vfx_events: [VfxEvent::default(); MAX_VFX_EVENTS],
            sfx_events: [SfxEvent::default(); MAX_SFX_EVENTS],
            camera_impulses: [CameraImpulse::default(); MAX_CAMERA_IMPULSES],
        };
        state.checksum = state.compute_checksum();
        state
    }

    /// Compute deterministic rolling FNV-1a `u64` checksum across all gameplay fields.
    pub fn compute_checksum(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_u32(CONTRACT_VERSION);
        h.write_u64(self.frame_number);
        h.write_u32(self.round_timer_frames);
        h.write_u8(self.round_number);
        h.write_u8(self.input_cursor);
        for fighter in &self.fighters {
            fighter.hash_into(&mut h);
        }
        for slot in &self.input_buffer {
            for pkt in slot {
                h.write_u64(pkt.frame_number);
                h.write_u8(pkt.player_index);
                h.write_u16(pkt.buttons);
            }
        }
        h.finish()
    }

    /// Extract an immutable `FrameSnapshot` suitable for C-ABI / GDExtension presentation.
    pub fn to_snapshot(&self) -> FrameSnapshot {
        FrameSnapshot {
            contract_version: CONTRACT_VERSION,
            vfx_event_count: self.vfx_event_count,
            sfx_event_count: self.sfx_event_count,
            camera_impulse_count: self.camera_impulse_count,
            round_number: self.round_number,
            frame_number: self.frame_number,
            checksum: self.checksum,
            round_timer_frames: self.round_timer_frames,
            reserved0: 0,
            fighters: [
                self.fighters[0].to_snapshot(),
                self.fighters[1].to_snapshot(),
            ],
            vfx_events: self.vfx_events,
            sfx_events: self.sfx_events,
            camera_impulses: self.camera_impulses,
        }
    }

    /// Push a VFX event into the fixed per-tick buffer if capacity remains.
    #[inline]
    pub fn push_vfx(&mut self, event: VfxEvent) {
        let idx = self.vfx_event_count as usize;
        if idx < MAX_VFX_EVENTS {
            self.vfx_events[idx] = event;
            self.vfx_event_count += 1;
        }
    }

    /// Push an SFX event into the fixed per-tick buffer if capacity remains.
    #[inline]
    pub fn push_sfx(&mut self, event: SfxEvent) {
        let idx = self.sfx_event_count as usize;
        if idx < MAX_SFX_EVENTS {
            self.sfx_events[idx] = event;
            self.sfx_event_count += 1;
        }
    }

    /// Push a camera impulse into the fixed per-tick buffer if capacity remains.
    #[inline]
    pub fn push_camera_impulse(&mut self, impulse: CameraImpulse) {
        let idx = self.camera_impulse_count as usize;
        if idx < MAX_CAMERA_IMPULSES {
            self.camera_impulses[idx] = impulse;
            self.camera_impulse_count += 1;
        }
    }
}

/// Phase 0 fighter stat presets matching `docs/01-gdd.md` (§5 Archetype Matrix).
const fn fighter_preset(fighter_id: u32, start_x: i32, facing: FacingDirection) -> FighterState {
    match fighter_id {
        // 1: VEX-09 "The Debtor" (10,000 HP, 0.048 / 0.034 u/f)
        1 => FighterState::new_for_round(1, 10_000, 3_146, 2_228, start_x, facing),
        // 2: Sister Null (9,000 HP, 0.062 / 0.046 u/f)
        2 => FighterState::new_for_round(2, 9_000, 4_063, 3_015, start_x, facing),
        // 3: KILN-4 "The Furnace" (11,500 HP, 0.032 / 0.022 u/f)
        3 => FighterState::new_for_round(3, 11_500, 2_097, 1_442, start_x, facing),
        // 4: Archivist Kane (9,500 HP, 0.039 / 0.028 u/f)
        4 => FighterState::new_for_round(4, 9_500, 2_556, 1_835, start_x, facing),
        // Fallback default: Vex-09 baseline
        other => FighterState::new_for_round(other, 10_000, 3_146, 2_228, start_x, facing),
    }
}
