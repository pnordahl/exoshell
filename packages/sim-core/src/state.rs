//! Flat, stack-allocated POD `GameState` (`<= 64 KB`) for instant rollback snapshots.

use crate::moves::{FighterMoveset, NO_MOVE_INDEX, default_moveset};
use crate::projectile::{MAX_PROJECTILES, ProjectileEntity, ProjectileKind};
use core::mem::size_of;
use exoshell_contracts::{
    BASIS_POINTS_ONE, BoxBounds, CONTRACT_VERSION, CameraImpulse, FacingDirection, FighterSnapshot,
    Fnv1a64, FrameSnapshot, INPUT_BUFFER_FRAMES, InputPacket, MAX_ACTIVE_HITBOXES,
    MAX_ACTIVE_HURTBOXES, MAX_CAMERA_IMPULSES, MAX_FIGHTERS, MAX_SFX_EVENTS, MAX_VFX_EVENTS,
    OVERCLOCK_MAX_MILLICELLS, SfxCueId, SfxEvent, TICK_RATE_HZ, Vec2Fixed, VfxEffectId, VfxEvent,
    universal_action,
};

/// Maximum permitted size of `GameState` in bytes (64 KiB budget for <15 us rollback copies).
pub const MAX_GAME_STATE_BYTES: usize = 65_536;

/// Stage left/right playable floor bounds in Q16.16 world units (`[-8.0, +8.0]`).
pub const STAGE_HALF_WIDTH_FIXED: i32 = 8 * exoshell_contracts::FIXED_ONE;

/// Default gravity acceleration per 60 FPS tick in Q16.16 (tuned for exact 42-45f jump arcs).
pub const GRAVITY_FIXED: i32 = -1_400;

/// Default jump launch vertical velocity in Q16.16 (44-frame total arc with 4f squat + 3f landing).
pub const JUMP_VELOCITY_Y_FIXED: i32 = 24_850;

/// Grounded jump squat (pre-jump) duration in frames.
pub const JUMP_SQUAT_FRAMES: u16 = 4;

/// Grounded jump landing recovery duration in frames.
pub const JUMP_LANDING_FRAMES: u16 = 3;

/// Grounded lateral pushback friction per tick in Q16.16.
pub const GROUND_FRICTION_FIXED: i32 = 960;

/// Universal throw tech window duration in frames (9f per GDD).
pub const THROW_TECH_WINDOW_FRAMES: u16 = 9;

/// Post-wakeup / post-blockstun throw invulnerability frames.
pub const THROW_INVULN_GRACE_FRAMES: u16 = 5;

/// Corner Meltdown Breach Impact System Lockout duration in frames (82f per GDD).
pub const SYSTEM_LOCKOUT_FRAMES: u16 = 82;

/// Perfect Deflect active window on Kinetic Guard startup (2f per GDD).
pub const PERFECT_DEFLECT_WINDOW_FRAMES: u32 = 2;

/// Perfect Deflect freeze duration in frames (11f per GDD).
pub const PERFECT_DEFLECT_FREEZE_FRAMES: u16 = 11;

/// Surge Dash duration in frames (18f pneumatic forward sprint).
pub const SURGE_DASH_FRAMES: u8 = 18;

/// Standard forward dash duration in frames (18f per Roadmap).
pub const FORWARD_DASH_FRAMES: u8 = 18;

/// Standard backdash duration in frames (20f).
pub const BACK_DASH_FRAMES: u8 = 20;

/// Directional history depth in frames for motion input recognition.
pub const DIR_HISTORY_LEN: usize = 24;

/// Minimum airborne height in Q16.16 required to initiate an air special (`0.40` world units).
pub const AIR_SPECIAL_MIN_HEIGHT_FIXED: i32 = 26_214;

/// Landing recovery frames when landing out of a whiffed air special.
pub const AIR_SPECIAL_LANDING_WHIFF_FRAMES: u8 = 10;

/// Landing recovery frames when landing out of a connected (hit/blocked) air special.
pub const AIR_SPECIAL_LANDING_CONNECT_FRAMES: u8 = 6;

/// 45-degree dive-cutter speed per tick for standard air dive specials (Q16.16).
pub const DIVE_SPEED_FIXED: i32 = 14_000;

/// 45-degree dive-cutter speed per tick for EX air dive specials (Q16.16).
pub const DIVE_EX_SPEED_FIXED: i32 = 17_000;

/// Logical freeze duration for Level 1 Override Super (`Flashpoint`).
pub const SUPER_FREEZE_L1_FRAMES: u16 = 16;

/// Logical freeze duration for Level 2 Override Super (`Root Override`).
pub const SUPER_FREEZE_L2_FRAMES: u16 = 20;

/// Logical freeze duration for Level 3 Override Super (`Flatline`).
pub const SUPER_FREEZE_L3_FRAMES: u16 = 26;

/// Logical freeze duration for Level 3 Critical Flatline (`<25%` HP escalation).
pub const SUPER_FREEZE_CRITICAL_RITE_FRAMES: u16 = 30;

/// Deterministic `VfxEffectId::SuperFreezeFlare` severity for Level 1 Super.
pub const SUPER_FREEZE_SEVERITY_L1: u16 = 6_000;

/// Deterministic `VfxEffectId::SuperFreezeFlare` severity for Level 2 Super.
pub const SUPER_FREEZE_SEVERITY_L2: u16 = 8_000;

/// Deterministic `VfxEffectId::SuperFreezeFlare` severity for Level 3 Flatline.
pub const SUPER_FREEZE_SEVERITY_L3: u16 = 9_500;

/// Deterministic `VfxEffectId::SuperFreezeFlare` severity for Level 3 Critical Flatline.
pub const SUPER_FREEZE_SEVERITY_CRITICAL: u16 = 10_000;

/// Deterministic L1–L3 Override super-freeze camera tier.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum SuperFreezeTier {
    /// No super freeze active.
    #[default]
    None = 0,
    /// Level 1: Flashpoint (`16f` freeze).
    Level1Redline = 1,
    /// Level 2: Root Override (`20f` freeze).
    Level2Augment = 2,
    /// Level 3: Flatline (`26f` freeze + cinematic camera sequence).
    Level3Flatline = 3,
    /// Level 3 Critical Flatline (`<25%` vitality, `30f` freeze + catastrophic hydraulic stage cues).
    Level3CriticalFlatline = 4,
}

impl SuperFreezeTier {
    /// Canonical super level (`0` = none, `1` = L1, `2` = L2, `3` = L3 / Critical Flatline).
    #[inline]
    pub const fn super_level(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Level1Redline => 1,
            Self::Level2Augment => 2,
            Self::Level3Flatline | Self::Level3CriticalFlatline => 3,
        }
    }

    /// Canonical camera zoom multiplier in basis points (`10_000 == 1.0x`).
    #[inline]
    pub const fn zoom_bps(self) -> u16 {
        match self {
            Self::None => BASIS_POINTS_ONE,
            Self::Level1Redline => 12_500,
            Self::Level2Augment => 14_000,
            Self::Level3Flatline => 17_500,
            Self::Level3CriticalFlatline => 19_000,
        }
    }

    /// Canonical dramatic camera pitch/roll intensity in basis points (`0..=10_000`).
    #[inline]
    pub const fn dramatic_angle_bps(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Level1Redline => 3_500,
            Self::Level2Augment => 5_500,
            Self::Level3Flatline => 8_500,
            Self::Level3CriticalFlatline => 10_000,
        }
    }
}

/// Deterministic super-freeze & Flatline camera hook state stored flat in `GameState`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SuperFreezeCameraHook {
    /// Active super freeze tier (`SuperFreezeTier`).
    pub tier: SuperFreezeTier,
    /// Player slot index (`0` = P1, `1` = P2) who triggered the super freeze.
    pub caster_slot: u8,
    /// Non-zero when the caster triggered Critical Flatline (`hp * 4 <= max_hp`).
    pub is_critical_flatline: u8,
    /// Non-zero only on the exact activation tick when cinematic camera sequences trigger.
    pub just_triggered: u8,
    /// Numeric fighter ID of the caster (`1..=4`).
    pub caster_fighter_id: u32,
    /// Numeric move/action ID of the activated super.
    pub move_action_id: u32,
    /// Total freeze duration in 60 FPS frames (`16`, `20`, `26`, or `30`).
    pub total_freeze_frames: u16,
    /// Remaining logical freeze frames (`0` when inactive).
    pub remaining_freeze_frames: u16,
    /// Target camera zoom multiplier in basis points (`10_000 == 1.0x`).
    pub zoom_bps: u16,
    /// Target dramatic camera angle intensity in basis points (`0..=10_000`).
    pub dramatic_angle_bps: u16,
    /// World-space Q16.16 focus anchor (caster chest/face focal point).
    pub focus_point: Vec2Fixed,
    /// Caster facing direction for camera side framing.
    pub caster_facing: FacingDirection,
    /// Explicit alignment padding (always `0`).
    pub reserved: [u8; 3],
}

impl SuperFreezeCameraHook {
    /// Inactive default camera hook.
    pub const INACTIVE: Self = Self {
        tier: SuperFreezeTier::None,
        caster_slot: 0,
        is_critical_flatline: 0,
        just_triggered: 0,
        caster_fighter_id: 0,
        move_action_id: 0,
        total_freeze_frames: 0,
        remaining_freeze_frames: 0,
        zoom_bps: BASIS_POINTS_ONE,
        dramatic_angle_bps: 0,
        focus_point: Vec2Fixed::ZERO,
        caster_facing: FacingDirection::FacingRight,
        reserved: [0; 3],
    };

    /// Returns `true` while a super freeze camera hook is active.
    #[inline]
    pub const fn is_active(&self) -> bool {
        !matches!(self.tier, SuperFreezeTier::None) && self.remaining_freeze_frames > 0
    }

    /// Deterministic integer progress through the freeze in basis points (`0..=10_000`).
    #[inline]
    pub const fn progress_bps(&self) -> u16 {
        if self.total_freeze_frames == 0 || !self.is_active() {
            return 0;
        }
        let elapsed = self
            .total_freeze_frames
            .saturating_sub(self.remaining_freeze_frames) as u32;
        let total = self.total_freeze_frames as u32;
        ((elapsed * BASIS_POINTS_ONE as u32) / total) as u16
    }

    /// Mix all deterministic super-freeze hook fields into a running FNV-1a checksum.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u8(self.tier as u8);
        hasher.write_u8(self.caster_slot);
        hasher.write_u8(self.is_critical_flatline);
        hasher.write_u8(self.just_triggered);
        hasher.write_u32(self.caster_fighter_id);
        hasher.write_u32(self.move_action_id);
        hasher.write_u16(self.total_freeze_frames);
        hasher.write_u16(self.remaining_freeze_frames);
        hasher.write_u16(self.zoom_bps);
        hasher.write_u16(self.dramatic_angle_bps);
        hasher.write_i32(self.focus_point.x);
        hasher.write_i32(self.focus_point.y);
        hasher.write_u8(self.caster_facing as u8);
    }
}

/// Super-freeze camera cue decoded strictly from a frozen [`FrameSnapshot`].
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SuperFreezeSnapshotCue {
    /// Decoded super freeze tier (`L1`, `L2`, `L3`, or `L3 Critical Flatline`).
    pub tier: SuperFreezeTier,
    /// Caster player slot (`0` = P1, `1` = P2).
    pub caster_slot: u8,
    /// Non-zero when triggered as Critical Flatline (`<25%` vitality).
    pub is_critical_flatline: u8,
    /// Caster facing orientation.
    pub caster_facing: FacingDirection,
    /// Freeze duration in 60 FPS frames.
    pub freeze_frames: u16,
    /// Deterministic zoom target in basis points (`10_000 == 1.0x`).
    pub zoom_bps: u16,
    /// Deterministic dramatic angle intensity in basis points (`0..=10_000`).
    pub dramatic_angle_bps: u16,
    /// Explicit alignment padding.
    pub reserved: u16,
    /// World-space Q16.16 focus point.
    pub focus_point: Vec2Fixed,
}

/// Decode an L1–L3 / Critical Flatline super-freeze camera trigger purely from a frozen
/// [`FrameSnapshot`] without requiring any changes to `/contracts/`.
pub fn decode_super_freeze_from_snapshot(
    snapshot: &FrameSnapshot,
) -> Option<SuperFreezeSnapshotCue> {
    let sfx_len = usize::from(snapshot.sfx_event_count).min(MAX_SFX_EVENTS);
    let mut base_tier = SuperFreezeTier::None;
    let mut sfx_loc = Vec2Fixed::ZERO;
    for evt in &snapshot.sfx_events[..sfx_len] {
        match SfxCueId::from_u16(evt.sound_cue_id) {
            Some(SfxCueId::SuperActivateL1) => {
                base_tier = SuperFreezeTier::Level1Redline;
                sfx_loc = evt.location;
                break;
            }
            Some(SfxCueId::SuperActivateL2) => {
                base_tier = SuperFreezeTier::Level2Augment;
                sfx_loc = evt.location;
                break;
            }
            Some(SfxCueId::SuperActivateL3) => {
                base_tier = SuperFreezeTier::Level3Flatline;
                sfx_loc = evt.location;
                break;
            }
            _ => {}
        }
    }
    if matches!(base_tier, SuperFreezeTier::None) {
        return None;
    }

    let vfx_len = usize::from(snapshot.vfx_event_count).min(MAX_VFX_EVENTS);
    let mut flare_severity: u16 = 0;
    let mut focus_point = sfx_loc;
    let mut flare_mirror: u8 = 0;
    for evt in &snapshot.vfx_events[..vfx_len] {
        if evt.effect_id == VfxEffectId::SuperFreezeFlare as u16 {
            flare_severity = evt.severity;
            focus_point = evt.location;
            flare_mirror = evt.mirror;
            break;
        }
    }

    let tier = if matches!(base_tier, SuperFreezeTier::Level3Flatline)
        && flare_severity >= SUPER_FREEZE_SEVERITY_CRITICAL
    {
        SuperFreezeTier::Level3CriticalFlatline
    } else {
        base_tier
    };

    // Match caster slot by comparing active move frame 1 + super hitstop, breaking ties by X proximity.
    let f0 = &snapshot.fighters[0];
    let f1 = &snapshot.fighters[1];
    let f0_cast = f0.action_frame == 1
        && f0.action_id >= 1_000
        && f0.hitstop_remaining >= SUPER_FREEZE_L1_FRAMES;
    let f1_cast = f1.action_frame == 1
        && f1.action_id >= 1_000
        && f1.hitstop_remaining >= SUPER_FREEZE_L1_FRAMES;
    let caster_slot: u8 = if f0_cast && !f1_cast {
        0
    } else if f1_cast && !f0_cast {
        1
    } else {
        let d0 = (f0.position.x as i64 - focus_point.x as i64).abs();
        let d1 = (f1.position.x as i64 - focus_point.x as i64).abs();
        u8::from(d1 < d0)
    };

    let freeze_frames = match tier {
        SuperFreezeTier::None => 0,
        SuperFreezeTier::Level1Redline => SUPER_FREEZE_L1_FRAMES,
        SuperFreezeTier::Level2Augment => SUPER_FREEZE_L2_FRAMES,
        SuperFreezeTier::Level3Flatline => SUPER_FREEZE_L3_FRAMES,
        SuperFreezeTier::Level3CriticalFlatline => SUPER_FREEZE_CRITICAL_RITE_FRAMES,
    };

    let caster_facing = if flare_mirror != 0 {
        FacingDirection::FacingLeft
    } else {
        snapshot.fighters[caster_slot as usize].facing
    };

    Some(SuperFreezeSnapshotCue {
        tier,
        caster_slot,
        is_critical_flatline: u8::from(matches!(tier, SuperFreezeTier::Level3CriticalFlatline)),
        caster_facing,
        freeze_frames,
        zoom_bps: tier.zoom_bps(),
        dramatic_angle_bps: tier.dramatic_angle_bps(),
        reserved: 0,
        focus_point,
    })
}

/// Additional universal simulation action IDs (`17..=23`, strictly `< 1000` fighter move range).
pub mod sim_action {
    /// Standard forward dash (`66`).
    pub const DASH_FORWARD: u32 = 17;
    /// Standard backdash (`44`).
    pub const DASH_BACK: u32 = 18;
    /// Jump landing recovery.
    pub const LANDING: u32 = 19;
    /// Attacker holding defender during 9f throw tech window.
    pub const THROW_HOLD: u32 = 20;
    /// Defender caught in throw during 9f throw tech window.
    pub const THROWN: u32 = 21;
    /// Synchronized push-apart recoil on throw tech.
    pub const THROW_TECH: u32 = 22;
    /// Knocked out (`hp == 0`).
    pub const KO: u32 = 23;
}

/// Per-fighter deterministic simulation state stored flat inside `GameState`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FighterState {
    /// Stable fighter numeric ID (`1` = Vex-09, `2` = NULL-0, `3` = Kiln-4, `4` = OPTIC KANE).
    pub fighter_id: u32,
    /// Current Q16.16 anchor position.
    pub position: Vec2Fixed,
    /// Current Q16.16 velocity per tick.
    pub velocity: Vec2Fixed,
    /// Forward walk speed per tick in Q16.16.
    pub forward_walk_speed: i32,
    /// Backward walk speed per tick in Q16.16.
    pub back_walk_speed: i32,
    /// Grounded pushback horizontal velocity decaying via friction (Q16.16).
    pub pushback_vx: i32,
    /// Pending throw damage waiting on the 9f throw tech window.
    pub throw_pending_damage: i32,
    /// Last simulation frame whose buffered button edge was consumed.
    pub consumed_buffer_frame: u64,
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
    /// Override Super Gauge in milli-stocks (`0..=3_000`).
    pub override_millistocks: u16,
    /// Remaining Meltdown timer in frames (`0..=600`).
    pub meltdown_timer: u16,
    /// Total jump arc frames for this fighter (`42..=45`).
    pub jump_arc_frames: u16,
    /// Remaining hitstun / blockstun / knockdown / system lockout / throw tech recoil frames.
    pub stun_remaining: u16,
    /// Remaining 9f throw tech window frames while caught in `sim_action::THROWN`.
    pub throw_tech_timer: u16,
    /// Remaining throw invulnerability frames (wakeup / blockstun / hitstun / backdash).
    pub throw_invuln_frames: u16,
    /// Cooldown frames before passive Overclock regeneration resumes.
    pub overclock_regen_cooldown: u16,
    /// Previous frame's SOCD-cleaned buttons for edge detection.
    pub prev_buttons: u16,
    /// Pending throw advantage on completion.
    pub throw_pending_adv: i16,
    /// Pending throw Override meter gain.
    pub throw_pending_override: u16,
    /// Combo hit count taken by this fighter in the current uninterrupted combo.
    pub combo_hits_taken: u16,
    /// Sub-frame accumulator for exact Kinetic Guard `0.5 cells/sec` drain (`0, 1, 2` mod 3).
    pub kinetic_guard_subtick: u8,
    /// Index into active `FighterMoveset::moves`, or `NO_MOVE_INDEX` (`255`) if universal/idle.
    pub current_move_index: u8,
    /// Remaining hits of armor on the active move (`0..=4`).
    pub armor_remaining: u8,
    /// Hit connection state for the active move (`0=none, 1=hit, 2=blocked, 3=parried`).
    pub move_hit_state: u8,
    /// Remaining jump squat (pre-jump) frames (`0..=4`).
    pub prejump_frames: u8,
    /// Remaining jump landing recovery frames (`0..=3`).
    pub landing_frames: u8,
    /// Non-zero when a normal initiated out of Surge Dash gains `+4` advantage.
    pub surge_dash_buff: u8,
    /// Remaining active dash frames (forward, back, or surge dash).
    pub dash_timer: u8,
    /// Active dash kind (`0=none, 1=forward, 2=back, 3=surge`).
    pub dash_kind: u8,
    /// Non-zero if currently holding opponent in `sim_action::THROW_HOLD`.
    pub throw_hold_timer: u8,
    /// Periodic footstep SFX cadence counter.
    pub walk_step_timer: u8,
    /// Cursor into `dir_history` (`0..DIR_HISTORY_LEN`).
    pub dir_cursor: u8,
    /// Fixed 24-frame facing-relative numpad directional history (`1..=9`).
    pub dir_history: [u8; DIR_HISTORY_LEN],
    /// Signed frame advantage for Training Mode telemetry.
    pub frame_advantage: i16,
    /// Current offensive combo hit counter.
    pub combo_count: u16,
    /// Non-zero once this fighter has executed an air special during the current jump.
    pub air_special_used: u8,
    /// Non-zero if the last hit landed was a counter-hit.
    pub last_hit_was_counter: u8,
    /// Non-zero once the current move has spawned its projectile/hazard/trap entity.
    pub move_spawned_projectile: u8,
    /// Explicit alignment padding (always `0`).
    pub reserved1: u8,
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
        let jump_arc_frames = match fighter_id {
            2 => 42,
            3 => 45,
            _ => 44,
        };
        let mut s = Self {
            fighter_id,
            position: Vec2Fixed::from_raw(start_x, 0),
            velocity: Vec2Fixed::ZERO,
            forward_walk_speed,
            back_walk_speed,
            pushback_vx: 0,
            throw_pending_damage: 0,
            consumed_buffer_frame: 0,
            facing,
            in_meltdown: 0,
            active_hitbox_count: 0,
            active_hurtbox_count: 1,
            action_id: universal_action::IDLE,
            action_frame: 0,
            hitstop_remaining: 0,
            overclock_millicells: OVERCLOCK_MAX_MILLICELLS,
            override_millistocks: 0,
            meltdown_timer: 0,
            jump_arc_frames,
            stun_remaining: 0,
            throw_tech_timer: 0,
            throw_invuln_frames: 0,
            overclock_regen_cooldown: 0,
            prev_buttons: 0,
            throw_pending_adv: 0,
            throw_pending_override: 0,
            combo_hits_taken: 0,
            kinetic_guard_subtick: 0,
            current_move_index: NO_MOVE_INDEX,
            armor_remaining: 0,
            move_hit_state: 0,
            prejump_frames: 0,
            landing_frames: 0,
            surge_dash_buff: 0,
            dash_timer: 0,
            dash_kind: 0,
            throw_hold_timer: 0,
            walk_step_timer: 0,
            dir_cursor: 0,
            dir_history: [5; DIR_HISTORY_LEN],
            frame_advantage: 0,
            combo_count: 0,
            air_special_used: 0,
            last_hit_was_counter: 0,
            move_spawned_projectile: 0,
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

    /// Create a fresh fighter state directly from a `FighterMoveset`.
    pub const fn from_moveset(
        moveset: &FighterMoveset,
        start_x: i32,
        facing: FacingDirection,
    ) -> Self {
        let mut s = Self::new_for_round(
            moveset.fighter_id,
            moveset.max_hp,
            moveset.forward_walk_fixed,
            moveset.back_walk_fixed,
            start_x,
            facing,
        );
        s.jump_arc_frames = moveset.jump_arc_frames;
        s.refresh_boxes_with_moveset(moveset);
        s
    }

    /// Recompute deterministic pushbox and standing/crouching hurtbox from current Q16.16 position.
    #[inline]
    pub const fn refresh_boxes(&mut self) {
        let half_w = 26_214; // 0.40 units in Q16.16
        let push_h = if self.action_id == universal_action::CROUCH
            || self.action_id == universal_action::BLOCK_LOW
        {
            78_643 // 1.20 units
        } else {
            117_965 // 1.80 units
        };
        let hurt_h = if self.action_id == universal_action::CROUCH
            || self.action_id == universal_action::BLOCK_LOW
        {
            85_197 // 1.30 units
        } else {
            124_518 // 1.90 units
        };
        self.pushbox = BoxBounds {
            left: self.position.x.saturating_sub(half_w),
            top: self.position.y.saturating_add(push_h),
            right: self.position.x.saturating_add(half_w),
            bottom: self.position.y,
        };
        self.active_hurtboxes[0] = BoxBounds {
            left: self.position.x.saturating_sub(32_768),
            top: self.position.y.saturating_add(hurt_h),
            right: self.position.x.saturating_add(32_768),
            bottom: self.position.y,
        };
        self.active_hurtbox_count = 1;
    }

    /// Recompute pushbox and default hurtbox using the fighter's `FighterMoveset` dimensions.
    #[inline]
    pub const fn refresh_boxes_with_moveset(&mut self, moveset: &FighterMoveset) {
        self.pushbox = moveset.default_pushbox.to_world(self.position, self.facing);
        let hurt_local = if self.action_id == universal_action::CROUCH
            || self.action_id == universal_action::BLOCK_LOW
        {
            moveset.default_crouching_hurtbox
        } else {
            moveset.default_standing_hurtbox
        };
        self.active_hurtboxes[0] = hurt_local.to_world(self.position, self.facing);
        self.active_hurtbox_count = 1;
    }

    /// Push a facing-relative numpad direction (`1..=9`) into the 24-frame directional ring.
    #[inline]
    pub fn push_direction(&mut self, dir: u8) {
        let idx = (self.dir_cursor as usize) % DIR_HISTORY_LEN;
        self.dir_history[idx] = dir;
        self.dir_cursor = ((idx + 1) % DIR_HISTORY_LEN) as u8;
    }

    /// Returns `true` if this fighter is currently in a grounded neutral/actionable state.
    #[inline]
    pub const fn is_actionable_grounded(&self) -> bool {
        self.position.y <= 0
            && self.prejump_frames == 0
            && self.landing_frames == 0
            && self.stun_remaining == 0
            && self.throw_tech_timer == 0
            && self.throw_hold_timer == 0
            && self.dash_timer == 0
            && self.current_move_index == NO_MOVE_INDEX
            && self.action_id != sim_action::KO
    }

    /// Returns `true` if this fighter is currently in an active attack move.
    #[inline]
    pub const fn is_attacking(&self) -> bool {
        self.current_move_index != NO_MOVE_INDEX
    }

    /// Returns `true` if this fighter is currently throw-invulnerable.
    #[inline]
    pub const fn is_throw_invulnerable(&self) -> bool {
        self.position.y > 0
            || self.prejump_frames > 0
            || self.throw_invuln_frames > 0
            || self.action_id == universal_action::BLOCK_HIGH
            || self.action_id == universal_action::BLOCK_LOW
            || self.action_id == universal_action::HITSTUN
            || self.action_id == universal_action::KNOCKDOWN
            || self.action_id == sim_action::THROWN
            || self.action_id == sim_action::THROW_TECH
            || self.action_id == sim_action::KO
    }

    /// Remaining locked frames before this fighter returns to actionable neutral (for Frame Advantage).
    #[inline]
    pub fn remaining_lock_frames(&self, moveset: &FighterMoveset) -> i32 {
        if self.stun_remaining > 0 {
            return i32::from(self.stun_remaining);
        }
        if self.landing_frames > 0 {
            return i32::from(self.landing_frames);
        }
        if self.dash_timer > 0 {
            return i32::from(self.dash_timer);
        }
        if let Some(mv) = moveset.get_move(self.current_move_index) {
            return (mv.total_frames as i32)
                .saturating_sub(self.action_frame as i32)
                .max(0);
        }
        0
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
            override_millistocks: self.override_millistocks,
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
        hasher.write_i32(self.pushback_vx);
        hasher.write_i32(self.throw_pending_damage);
        hasher.write_u64(self.consumed_buffer_frame);
        hasher.write_u8(self.facing as u8);
        hasher.write_u8(self.in_meltdown);
        hasher.write_u8(self.active_hitbox_count);
        hasher.write_u8(self.active_hurtbox_count);
        hasher.write_u32(self.action_id);
        hasher.write_u32(self.action_frame);
        hasher.write_u16(self.hitstop_remaining);
        hasher.write_u16(self.overclock_millicells);
        hasher.write_u16(self.override_millistocks);
        hasher.write_u16(self.meltdown_timer);
        hasher.write_u16(self.jump_arc_frames);
        hasher.write_u16(self.stun_remaining);
        hasher.write_u16(self.throw_tech_timer);
        hasher.write_u16(self.throw_invuln_frames);
        hasher.write_u16(self.overclock_regen_cooldown);
        hasher.write_u16(self.prev_buttons);
        hasher.write_i16(self.throw_pending_adv);
        hasher.write_u16(self.throw_pending_override);
        hasher.write_u16(self.combo_hits_taken);
        hasher.write_u8(self.kinetic_guard_subtick);
        hasher.write_u8(self.current_move_index);
        hasher.write_u8(self.armor_remaining);
        hasher.write_u8(self.move_hit_state);
        hasher.write_u8(self.prejump_frames);
        hasher.write_u8(self.landing_frames);
        hasher.write_u8(self.surge_dash_buff);
        hasher.write_u8(self.dash_timer);
        hasher.write_u8(self.dash_kind);
        hasher.write_u8(self.throw_hold_timer);
        hasher.write_u8(self.walk_step_timer);
        hasher.write_u8(self.dir_cursor);
        hasher.write_bytes(&self.dir_history);
        hasher.write_i16(self.frame_advantage);
        hasher.write_u16(self.combo_count);
        hasher.write_u8(self.air_special_used);
        hasher.write_u8(self.last_hit_was_counter);
        hasher.write_u8(self.move_spawned_projectile);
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
    /// Monotonic deterministic ID counter for spawned projectiles & traps.
    pub next_projectile_id: u32,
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
    pub reserved: [u8; 3],
    /// Deterministic L1–L3 super-freeze & Flatline camera hook state.
    pub super_freeze: SuperFreezeCameraHook,
    /// Two active combatant states `[P1, P2]`.
    pub fighters: [FighterState; MAX_FIGHTERS],
    /// Fixed-capacity POD projectile, ground hazard, scanline, and trap entity slots.
    pub projectiles: [ProjectileEntity; MAX_PROJECTILES],
    /// Fixed 4-frame input buffer ring per player.
    pub input_buffer: [[InputPacket; INPUT_BUFFER_FRAMES]; MAX_FIGHTERS],
    /// Fixed-capacity VFX event output buffer for the latest tick.
    pub vfx_events: [VfxEvent; MAX_VFX_EVENTS],
    /// Fixed-capacity SFX event output buffer for the latest tick.
    pub sfx_events: [SfxEvent; MAX_SFX_EVENTS],
    /// Fixed-capacity camera impulse output buffer for the latest tick.
    pub camera_impulses: [CameraImpulse; MAX_CAMERA_IMPULSES],
}

// Compile-time Phase 0/1/2 Exit Gate assertion: GameState MUST fit within 64 KiB.
const _: () = assert!(size_of::<GameState>() <= MAX_GAME_STATE_BYTES);

impl GameState {
    /// Construct a fresh 1v1 match state using built-in fighter presets
    /// (`1`=Vex-09, `2`=NULL-0, `3`=Kiln-4, `4`=OPTIC KANE).
    pub fn new_match(p1_fighter_id: u32, p2_fighter_id: u32) -> Self {
        let p1_ms = default_moveset(p1_fighter_id);
        let p2_ms = default_moveset(p2_fighter_id);
        let mut s = Self::new_match_with_movesets(p1_ms, p2_ms);
        s.fighters[0].fighter_id = p1_fighter_id;
        s.fighters[1].fighter_id = p2_fighter_id;
        s.checksum = s.compute_checksum();
        s
    }

    /// Construct a fresh 1v1 match state initialized from explicit `FighterMoveset` definitions.
    pub fn new_match_with_movesets(p1_ms: &FighterMoveset, p2_ms: &FighterMoveset) -> Self {
        let p1 = FighterState::from_moveset(
            p1_ms,
            -2 * exoshell_contracts::FIXED_ONE,
            FacingDirection::FacingRight,
        );
        let p2 = FighterState::from_moveset(
            p2_ms,
            2 * exoshell_contracts::FIXED_ONE,
            FacingDirection::FacingLeft,
        );

        let mut state = Self {
            frame_number: 0,
            checksum: 0,
            round_timer_frames: 99 * TICK_RATE_HZ,
            next_projectile_id: 1,
            round_number: 1,
            input_cursor: 0,
            vfx_event_count: 0,
            sfx_event_count: 0,
            camera_impulse_count: 0,
            reserved: [0; 3],
            super_freeze: SuperFreezeCameraHook::INACTIVE,
            fighters: [p1, p2],
            projectiles: [ProjectileEntity::EMPTY; MAX_PROJECTILES],
            input_buffer: [[InputPacket::new(0, 0, 0); INPUT_BUFFER_FRAMES]; MAX_FIGHTERS],
            vfx_events: [VfxEvent::default(); MAX_VFX_EVENTS],
            sfx_events: [SfxEvent::default(); MAX_SFX_EVENTS],
            camera_impulses: [CameraImpulse::default(); MAX_CAMERA_IMPULSES],
        };
        state.checksum = state.compute_checksum();
        state
    }

    /// Transition to the next round while persisting Override Super Gauge stocks across rounds
    /// (per GDD §4.3) and restoring full 6-cell Overclock Cores and fighter vitality.
    pub fn start_next_round(&mut self, p1_ms: &FighterMoveset, p2_ms: &FighterMoveset) {
        let p1_override = self.fighters[0].override_millistocks;
        let p2_override = self.fighters[1].override_millistocks;
        let next_round = self.round_number.saturating_add(1);

        let mut p1 = FighterState::from_moveset(
            p1_ms,
            -2 * exoshell_contracts::FIXED_ONE,
            FacingDirection::FacingRight,
        );
        let mut p2 = FighterState::from_moveset(
            p2_ms,
            2 * exoshell_contracts::FIXED_ONE,
            FacingDirection::FacingLeft,
        );
        p1.override_millistocks = p1_override;
        p2.override_millistocks = p2_override;

        self.fighters = [p1, p2];
        self.projectiles = [ProjectileEntity::EMPTY; MAX_PROJECTILES];
        self.next_projectile_id = 1;
        self.super_freeze = SuperFreezeCameraHook::INACTIVE;
        self.round_number = next_round;
        self.round_timer_frames = 99 * TICK_RATE_HZ;
        self.vfx_event_count = 0;
        self.sfx_event_count = 0;
        self.camera_impulse_count = 0;
        self.checksum = self.compute_checksum();
    }

    /// Read-only view of the deterministic L1–L3 super-freeze camera hook state.
    #[inline]
    pub const fn super_freeze_hook(&self) -> &SuperFreezeCameraHook {
        &self.super_freeze
    }

    /// Returns `true` while an L1–L3 super freeze is actively pausing simulation progression.
    #[inline]
    pub const fn is_super_freeze_active(&self) -> bool {
        self.super_freeze.is_active()
    }

    /// Normalized deterministic progress through the active super freeze (`0..=10_000` bps).
    #[inline]
    pub const fn super_freeze_progress_bps(&self) -> u16 {
        self.super_freeze.progress_bps()
    }

    /// Count currently live projectile/hazard/scanline/trap entities across all slots.
    pub fn active_projectile_count(&self) -> usize {
        let mut count = 0;
        for p in &self.projectiles {
            if p.is_active() {
                count += 1;
            }
        }
        count
    }

    /// Count live entities of a specific `ProjectileKind` belonging to `owner_slot`.
    pub fn count_projectiles_by_kind(&self, owner_slot: u8, kind: ProjectileKind) -> usize {
        let mut count = 0;
        for p in &self.projectiles {
            if p.is_active() && p.owner_slot == owner_slot && p.kind == kind {
                count += 1;
            }
        }
        count
    }

    /// Clear all active projectile/hazard/trap slots.
    #[inline]
    pub fn clear_projectiles(&mut self) {
        self.projectiles = [ProjectileEntity::EMPTY; MAX_PROJECTILES];
    }

    /// Compute deterministic rolling FNV-1a `u64` checksum across all gameplay fields.
    pub fn compute_checksum(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_u32(CONTRACT_VERSION);
        h.write_u64(self.frame_number);
        h.write_u32(self.round_timer_frames);
        h.write_u32(self.next_projectile_id);
        h.write_u8(self.round_number);
        h.write_u8(self.input_cursor);
        self.super_freeze.hash_into(&mut h);
        for fighter in &self.fighters {
            fighter.hash_into(&mut h);
        }
        for proj in &self.projectiles {
            proj.hash_into(&mut h);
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
    ///
    /// Active damaging projectile, ground fire, scanline, and detonating trap bounds
    /// are mirrored into their owner's `active_hitboxes` (up to `MAX_ACTIVE_HITBOXES`)
    /// so presentation overlays and QA telemetry observe them via the frozen contract.
    pub fn to_snapshot(&self) -> FrameSnapshot {
        let mut fighters = [
            self.fighters[0].to_snapshot(),
            self.fighters[1].to_snapshot(),
        ];

        for p in &self.projectiles {
            if !p.is_damaging() {
                continue;
            }
            let owner = (p.owner_slot as usize).min(MAX_FIGHTERS - 1);
            let slot = fighters[owner].active_hitbox_count as usize;
            if slot < MAX_ACTIVE_HITBOXES {
                fighters[owner].active_hitboxes[slot] = p.bounds;
                fighters[owner].active_hitbox_count = (slot + 1) as u8;
            }
        }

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
            fighters,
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
