//! Pure-Rust presentation telemetry converters for `FrameSnapshot` (`WS4`).
//!
//! Strictly console-ready: zero OS calls, zero filesystem paths, zero desktop
//! assumptions. Float conversions from Q16.16 fixed-point happen exclusively
//! here at the rendering boundary — never inside `sim-core` or `contracts`.

#![forbid(unsafe_code)]

use penance_contracts::{
    BASIS_POINTS_ONE, BoxBounds, CameraImpulse, FIXED_ONE, FacingDirection, FighterSnapshot,
    FrameSnapshot, MAX_ACTIVE_HITBOXES, MAX_ACTIVE_HURTBOXES, MAX_CAMERA_IMPULSES, MAX_FIGHTERS,
    MAX_SFX_EVENTS, MAX_VFX_EVENTS, OVERCLOCK_CELL_MILLI, PENANCE_STOCK_MILLI, SfxCueId, SfxEvent,
    Vec2Fixed, VfxEffectId, VfxEvent, universal_action,
};

/// World-space 2D rectangle aligned with Godot's `+X` right / `+Y` upward combat plane.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct WorldRect {
    /// Minimum X coordinate in Godot world units.
    pub left: f32,
    /// Minimum Y coordinate in Godot world units (`+Y` is upward).
    pub bottom: f32,
    /// Non-negative width (`right - left`) in Godot world units.
    pub width: f32,
    /// Non-negative height (`top - bottom`) in Godot world units.
    pub height: f32,
}

impl WorldRect {
    /// Convert a Q16.16 `BoxBounds` (`left, top, right, bottom`) into a Godot world `WorldRect`.
    #[inline]
    pub fn from_box_bounds(bounds: BoxBounds) -> Self {
        let left = fixed_to_world(bounds.left);
        let right = fixed_to_world(bounds.right);
        let bottom = fixed_to_world(bounds.bottom);
        let top = fixed_to_world(bounds.top);
        Self {
            left,
            bottom,
            width: (right - left).max(0.0),
            height: (top - bottom).max(0.0),
        }
    }

    /// Return `[center_x, center_y]` in Godot world coordinates.
    #[inline]
    pub fn center(&self) -> [f32; 2] {
        [
            self.left + self.width * 0.5,
            self.bottom + self.height * 0.5,
        ]
    }
}

/// Aggregated per-frame camera trauma and directional impulse summary.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct CameraTraumaSummary {
    /// Highest `trauma_bps` emitted this tick (`0..=10_000`).
    pub max_trauma_bps: u16,
    /// Normalized trauma in `[0.0, 1.0]`.
    pub max_trauma_norm: f32,
    /// Longest decay duration in 60 FPS frames across active impulses.
    pub max_decay_frames: u16,
    /// Summed directional impulse vector in Godot world units.
    pub net_direction_world: [f32; 2],
    /// Number of valid camera impulses in the current snapshot.
    pub impulse_count: usize,
}

/// Read-only cinematic super-freeze / L3 Execution Rite camera hook extracted
/// strictly from an immutable `FrameSnapshot` (never mutates simulation state).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct SuperCameraHook {
    /// `true` when an L1/L2/L3 super activation or super-freeze flare is active this tick.
    pub active: bool,
    /// Super level (`0` = none, `1` = Redline Protocol, `2` = Augment Override, `3` = Execution Rite).
    pub super_level: u8,
    /// `true` when a Level 3 Execution Rite camera sequence should trigger.
    pub is_execution_rite: bool,
    /// `true` when Level 3 Execution Rite is activated at or below 25% remaining vitality (Critical Rite).
    pub is_critical_rite: bool,
    /// Attacking fighter slot index (`0` = P1, `1` = P2).
    pub attacker_slot: u8,
    /// Attacking fighter world-space position `[x, y]`.
    pub attacker_position_world: [f32; 2],
    /// Defending fighter world-space position `[x, y]`.
    pub defender_position_world: [f32; 2],
    /// Attacking fighter horizontal facing sign (`-1` or `+1`).
    pub facing_sign: i32,
    /// Recommended cinematic camera sequence duration in seconds.
    pub suggested_duration_sec: f32,
}

/// Clamp an arbitrary Godot `i64` player slot into `0..MAX_FIGHTERS`.
#[inline]
pub fn clamp_player_index(player_index: i64) -> usize {
    if player_index <= 0 {
        0
    } else {
        (player_index as usize).min(MAX_FIGHTERS - 1)
    }
}

/// Convert a single Q16.16 fixed-point coordinate to Godot world units.
#[inline]
pub fn fixed_to_world(raw: i32) -> f32 {
    raw as f32 / FIXED_ONE as f32
}

/// Convert a Q16.16 `Vec2Fixed` into `[x, y]` Godot world units.
#[inline]
pub fn vec2_fixed_to_world(v: Vec2Fixed) -> [f32; 2] {
    [fixed_to_world(v.x), fixed_to_world(v.y)]
}

/// Normalize basis points (`0..=10_000`) into `[0.0, 1.0]`.
#[inline]
pub fn bps_to_norm(bps: u16) -> f32 {
    f32::from(bps.min(BASIS_POINTS_ONE)) / f32::from(BASIS_POINTS_ONE)
}

/// Convert Overclock milli-cells (`0..=6_000`) into cell units (`0.0..=6.0`).
#[inline]
pub fn overclock_millicells_to_cells(millicells: u16) -> f32 {
    f32::from(millicells) / f32::from(OVERCLOCK_CELL_MILLI)
}

/// Convert Penance milli-stocks (`0..=3_000`) into stock units (`0.0..=3.0`).
#[inline]
pub fn penance_millistocks_to_stocks(millistocks: u16) -> f32 {
    f32::from(millistocks) / f32::from(PENANCE_STOCK_MILLI)
}

/// Compute clamped `[0.0, 1.0]` health ratio without dividing by zero.
#[inline]
pub fn hp_ratio(hp: i32, max_hp: i32) -> f32 {
    if max_hp <= 0 {
        return 0.0;
    }
    (hp as f32 / max_hp as f32).clamp(0.0, 1.0)
}

/// Returns `true` when fighter vitality is at or below 25% (Critical Rite threshold).
#[inline]
pub const fn is_critical_rite_vitality(hp: i32, max_hp: i32) -> bool {
    hp > 0 && max_hp > 0 && (hp as i64) * 4 <= (max_hp as i64)
}

/// Map stable numeric `fighter_id` to canonical manifest slug.
#[inline]
pub const fn fighter_slug(fighter_id: u32) -> &'static str {
    match fighter_id {
        1 => "vex-09",
        2 => "sister-null",
        3 => "kiln-4",
        4 => "archivist-kane",
        _ => "vex-09",
    }
}

/// Canonical string name for `FacingDirection` matching `sample_frame_snapshot.json`.
#[inline]
pub const fn facing_name(facing: FacingDirection) -> &'static str {
    match facing {
        FacingDirection::FacingLeft => "FacingLeft",
        FacingDirection::FacingRight => "FacingRight",
    }
}

/// Signed horizontal facing multiplier (`-1` for left, `+1` for right).
#[inline]
pub const fn facing_sign(facing: FacingDirection) -> i32 {
    match facing {
        FacingDirection::FacingLeft => -1,
        FacingDirection::FacingRight => 1,
    }
}

/// Human-readable canonical action name for universal action IDs.
#[inline]
pub const fn action_name(action_id: u32) -> &'static str {
    match action_id {
        universal_action::IDLE => "idle",
        universal_action::WALK_FORWARD => "walk_forward",
        universal_action::WALK_BACK => "walk_back",
        universal_action::CROUCH => "crouch",
        universal_action::JUMP_NEUTRAL => "jump_neutral",
        universal_action::JUMP_FORWARD => "jump_forward",
        universal_action::JUMP_BACK => "jump_back",
        universal_action::BLOCK_HIGH => "block_high",
        universal_action::BLOCK_LOW => "block_low",
        universal_action::HITSTUN => "hitstun",
        universal_action::KNOCKDOWN => "knockdown",
        universal_action::SURGE_DASH => "surge_dash",
        universal_action::KINETIC_GUARD => "kinetic_guard",
        universal_action::PERFECT_DEFLECT => "perfect_deflect",
        universal_action::BREACH_IMPACT => "breach_impact",
        universal_action::THROW_STARTUP => "throw_startup",
        universal_action::SYSTEM_LOCKOUT => "system_lockout",
        17 => "dash_forward",
        18 => "dash_back",
        19 => "landing",
        20 => "throw_hold",
        21 => "thrown",
        22 => "throw_tech",
        23 => "ko",
        _ if action_id >= 1_000 => "fighter_move",
        _ => "unknown",
    }
}

/// Returns `true` when the fighter is currently in 82-frame Thermal Meltdown System Lockout.
#[inline]
pub const fn is_system_lockout(fighter: &FighterSnapshot) -> bool {
    fighter.action_id == universal_action::SYSTEM_LOCKOUT
}

/// Map a raw `SfxCueId` `u16` to its canonical variant name matching `sample_frame_snapshot.json`.
#[inline]
pub const fn sfx_cue_name(raw_cue_id: u16) -> &'static str {
    match SfxCueId::from_u16(raw_cue_id) {
        Some(SfxCueId::None) => "None",
        Some(SfxCueId::WhooshLight) => "WhooshLight",
        Some(SfxCueId::WhooshMedium) => "WhooshMedium",
        Some(SfxCueId::WhooshHeavy) => "WhooshHeavy",
        Some(SfxCueId::HitLight) => "HitLight",
        Some(SfxCueId::HitMedium) => "HitMedium",
        Some(SfxCueId::HitHeavy) => "HitHeavy",
        Some(SfxCueId::CounterHit) => "CounterHit",
        Some(SfxCueId::BlockLight) => "BlockLight",
        Some(SfxCueId::BlockHeavy) => "BlockHeavy",
        Some(SfxCueId::ThrowConnect) => "ThrowConnect",
        Some(SfxCueId::ThrowTech) => "ThrowTech",
        Some(SfxCueId::KineticGuardHum) => "KineticGuardHum",
        Some(SfxCueId::PerfectDeflectClang) => "PerfectDeflectClang",
        Some(SfxCueId::SurgeDashBurst) => "SurgeDashBurst",
        Some(SfxCueId::BreachImpactCharge) => "BreachImpactCharge",
        Some(SfxCueId::BreachImpactConnect) => "BreachImpactConnect",
        Some(SfxCueId::MeltdownAlarm) => "MeltdownAlarm",
        Some(SfxCueId::MeltdownSteamLoop) => "MeltdownSteamLoop",
        Some(SfxCueId::SuperActivateL1) => "SuperActivateL1",
        Some(SfxCueId::SuperActivateL2) => "SuperActivateL2",
        Some(SfxCueId::SuperActivateL3) => "SuperActivateL3",
        Some(SfxCueId::FootstepMetal) => "FootstepMetal",
        Some(SfxCueId::RoundAnnounce) => "RoundAnnounce",
        None => "None",
    }
}

/// Map a raw `VfxEffectId` `u16` to its canonical variant name matching `sample_frame_snapshot.json`.
#[inline]
pub const fn vfx_effect_name(raw_effect_id: u16) -> &'static str {
    match raw_effect_id {
        x if x == VfxEffectId::None as u16 => "None",
        x if x == VfxEffectId::HitSparkLight as u16 => "HitSparkLight",
        x if x == VfxEffectId::HitSparkMedium as u16 => "HitSparkMedium",
        x if x == VfxEffectId::HitSparkHeavy as u16 => "HitSparkHeavy",
        x if x == VfxEffectId::BlockSpark as u16 => "BlockSpark",
        x if x == VfxEffectId::OverclockFlash as u16 => "OverclockFlash",
        x if x == VfxEffectId::KineticGuardBarrier as u16 => "KineticGuardBarrier",
        x if x == VfxEffectId::PerfectDeflectBurst as u16 => "PerfectDeflectBurst",
        x if x == VfxEffectId::BreachImpactArc as u16 => "BreachImpactArc",
        x if x == VfxEffectId::MeltdownSteamVent as u16 => "MeltdownSteamVent",
        x if x == VfxEffectId::SuperFreezeFlare as u16 => "SuperFreezeFlare",
        x if x == VfxEffectId::HydraulicIchorSplatter as u16 => "HydraulicIchorSplatter",
        _ => "None",
    }
}

/// Safe bounded slice of active hitboxes for a fighter snapshot.
#[inline]
pub fn active_hitboxes_slice(fighter: &FighterSnapshot) -> &[BoxBounds] {
    let count = usize::from(fighter.active_hitbox_count).min(MAX_ACTIVE_HITBOXES);
    &fighter.active_hitboxes[..count]
}

/// Safe bounded slice of active hurtboxes for a fighter snapshot.
#[inline]
pub fn active_hurtboxes_slice(fighter: &FighterSnapshot) -> &[BoxBounds] {
    let count = usize::from(fighter.active_hurtbox_count).min(MAX_ACTIVE_HURTBOXES);
    &fighter.active_hurtboxes[..count]
}

/// Safe bounded slice of active VFX events in a `FrameSnapshot`.
#[inline]
pub fn active_vfx_events_slice(snapshot: &FrameSnapshot) -> &[VfxEvent] {
    let count = usize::from(snapshot.vfx_event_count).min(MAX_VFX_EVENTS);
    &snapshot.vfx_events[..count]
}

/// Safe bounded slice of active SFX events in a `FrameSnapshot`.
#[inline]
pub fn active_sfx_events_slice(snapshot: &FrameSnapshot) -> &[SfxEvent] {
    let count = usize::from(snapshot.sfx_event_count).min(MAX_SFX_EVENTS);
    &snapshot.sfx_events[..count]
}

/// Safe bounded slice of active camera impulses in a `FrameSnapshot`.
#[inline]
pub fn active_camera_impulses_slice(snapshot: &FrameSnapshot) -> &[CameraImpulse] {
    let count = usize::from(snapshot.camera_impulse_count).min(MAX_CAMERA_IMPULSES);
    &snapshot.camera_impulses[..count]
}

/// Summarize all camera impulses emitted in the current tick.
pub fn summarize_camera_impulses(snapshot: &FrameSnapshot) -> CameraTraumaSummary {
    let impulses = active_camera_impulses_slice(snapshot);
    let mut max_trauma_bps: u16 = 0;
    let mut max_decay_frames: u16 = 0;
    let mut dir_x = 0.0_f32;
    let mut dir_y = 0.0_f32;

    for imp in impulses {
        if imp.trauma_bps > max_trauma_bps {
            max_trauma_bps = imp.trauma_bps;
        }
        if imp.decay_frames > max_decay_frames {
            max_decay_frames = imp.decay_frames;
        }
        let [dx, dy] = vec2_fixed_to_world(imp.direction);
        dir_x += dx;
        dir_y += dy;
    }

    CameraTraumaSummary {
        max_trauma_bps,
        max_trauma_norm: bps_to_norm(max_trauma_bps),
        max_decay_frames,
        net_direction_world: [dir_x, dir_y],
        impulse_count: impulses.len(),
    }
}

/// Inspect an immutable `FrameSnapshot` and derive a read-only super-freeze /
/// L3 Execution Rite camera choreography hook without mutating `sim-core` state.
pub fn detect_super_camera_hook(snapshot: &FrameSnapshot) -> SuperCameraHook {
    let mut super_level: u8 = 0;
    let mut cue_location: Option<[f32; 2]> = None;

    for evt in active_sfx_events_slice(snapshot) {
        let lvl = match SfxCueId::from_u16(evt.sound_cue_id) {
            Some(SfxCueId::SuperActivateL3) => 3,
            Some(SfxCueId::SuperActivateL2) => 2,
            Some(SfxCueId::SuperActivateL1) => 1,
            _ => 0,
        };
        if lvl > super_level {
            super_level = lvl;
            cue_location = Some(vec2_fixed_to_world(evt.location));
        }
    }

    let mut flare_critical = false;
    let mut flare_super_level: u8 = 0;
    for evt in active_vfx_events_slice(snapshot) {
        if evt.effect_id == VfxEffectId::SuperFreezeFlare as u16 {
            if evt.severity >= 10_000 {
                flare_super_level = 3;
                flare_critical = true;
            } else if evt.severity >= 9_000 {
                flare_super_level = 3;
            } else if evt.severity >= 7_500 {
                flare_super_level = 2;
            } else {
                flare_super_level = 1;
            }
            if cue_location.is_none() {
                cue_location = Some(vec2_fixed_to_world(evt.location));
            }
            break;
        }
    }
    if flare_super_level > super_level {
        super_level = flare_super_level;
    }

    if super_level == 0 {
        return SuperCameraHook::default();
    }

    let p0_pos = vec2_fixed_to_world(snapshot.fighters[0].position);
    let p1_pos = vec2_fixed_to_world(snapshot.fighters[1].position);

    let attacker_slot: usize = if let Some([cx, cy]) = cue_location {
        let d0 = (p0_pos[0] - cx).powi(2) + (p0_pos[1] - cy).powi(2);
        let d1 = (p1_pos[0] - cx).powi(2) + (p1_pos[1] - cy).powi(2);
        if d1 + 1e-4 < d0 { 1 } else { 0 }
    } else if snapshot.fighters[1].action_id >= 1_000 && snapshot.fighters[0].action_id < 1_000 {
        1
    } else {
        0
    };
    let defender_slot = 1 - attacker_slot;
    let attacker = &snapshot.fighters[attacker_slot];
    let defender = &snapshot.fighters[defender_slot];

    let is_execution_rite = super_level >= 3;
    let is_critical_rite = is_execution_rite
        && (flare_critical || is_critical_rite_vitality(attacker.hp, attacker.max_hp));
    let suggested_duration_sec = match (super_level, is_critical_rite) {
        (3, true) => 2.6,
        (3, false) => 2.2,
        (2, _) => 0.65,
        _ => 0.45,
    };

    SuperCameraHook {
        active: true,
        super_level,
        is_execution_rite,
        is_critical_rite,
        attacker_slot: attacker_slot as u8,
        attacker_position_world: vec2_fixed_to_world(attacker.position),
        defender_position_world: vec2_fixed_to_world(defender.position),
        facing_sign: facing_sign(attacker.facing),
        suggested_duration_sec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn q16_box_bounds_convert_accurately_to_world_rect() {
        let bounds = BoxBounds {
            left: -98_304,  // -1.5
            top: 98_304,    // +1.5
            right: -32_768, // -0.5
            bottom: 32_768, // +0.5
        };
        let rect = WorldRect::from_box_bounds(bounds);
        assert!((rect.left - (-1.5)).abs() < 1e-5);
        assert!((rect.bottom - 0.5).abs() < 1e-5);
        assert!((rect.width - 1.0).abs() < 1e-5);
        assert!((rect.height - 1.0).abs() < 1e-5);
        let center = rect.center();
        assert!((center[0] - (-1.0)).abs() < 1e-5);
        assert!((center[1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn inverted_box_bounds_clamp_non_negative_dimensions() {
        let inverted = BoxBounds {
            left: 65_536,
            top: 0,
            right: -65_536,
            bottom: 65_536,
        };
        let rect = WorldRect::from_box_bounds(inverted);
        assert_eq!(rect.width, 0.0);
        assert_eq!(rect.height, 0.0);
    }

    #[test]
    fn sfx_cue_names_cover_every_contract_variant() {
        for &cue in SfxCueId::ALL {
            let name = sfx_cue_name(cue as u16);
            assert!(!name.is_empty());
            if cue != SfxCueId::None {
                assert_ne!(name, "None");
            }
        }
    }

    #[test]
    fn vfx_effect_names_cover_every_contract_variant() {
        let variants = [
            (VfxEffectId::None, "None"),
            (VfxEffectId::HitSparkLight, "HitSparkLight"),
            (VfxEffectId::HitSparkMedium, "HitSparkMedium"),
            (VfxEffectId::HitSparkHeavy, "HitSparkHeavy"),
            (VfxEffectId::BlockSpark, "BlockSpark"),
            (VfxEffectId::OverclockFlash, "OverclockFlash"),
            (VfxEffectId::KineticGuardBarrier, "KineticGuardBarrier"),
            (VfxEffectId::PerfectDeflectBurst, "PerfectDeflectBurst"),
            (VfxEffectId::BreachImpactArc, "BreachImpactArc"),
            (VfxEffectId::MeltdownSteamVent, "MeltdownSteamVent"),
            (VfxEffectId::SuperFreezeFlare, "SuperFreezeFlare"),
            (
                VfxEffectId::HydraulicIchorSplatter,
                "HydraulicIchorSplatter",
            ),
        ];
        for (variant, expected) in variants {
            assert_eq!(vfx_effect_name(variant as u16), expected);
        }
    }

    #[test]
    fn universal_action_names_and_system_lockout_detection() {
        assert_eq!(action_name(universal_action::IDLE), "idle");
        assert_eq!(
            action_name(universal_action::BREACH_IMPACT),
            "breach_impact"
        );
        assert_eq!(
            action_name(universal_action::SYSTEM_LOCKOUT),
            "system_lockout"
        );
        assert_eq!(action_name(17), "dash_forward");
        assert_eq!(action_name(22), "throw_tech");
        assert_eq!(action_name(23), "ko");
        assert_eq!(action_name(1002), "fighter_move");

        let mut f = FighterSnapshot::default();
        assert!(!is_system_lockout(&f));
        f.action_id = universal_action::SYSTEM_LOCKOUT;
        assert!(is_system_lockout(&f));
    }

    #[test]
    fn clamp_player_index_handles_extremes_safely() {
        assert_eq!(clamp_player_index(-100), 0);
        assert_eq!(clamp_player_index(0), 0);
        assert_eq!(clamp_player_index(1), 1);
        assert_eq!(clamp_player_index(999), 1);
    }

    #[test]
    fn camera_trauma_summary_aggregates_impulses() {
        let mut snap = FrameSnapshot {
            camera_impulse_count: 2,
            ..FrameSnapshot::default()
        };
        snap.camera_impulses[0] = CameraImpulse {
            trauma_bps: 3_500,
            decay_frames: 10,
            direction: Vec2Fixed::from_raw(FIXED_ONE, 0),
        };
        snap.camera_impulses[1] = CameraImpulse {
            trauma_bps: 7_500,
            decay_frames: 18,
            direction: Vec2Fixed::from_raw(0, -FIXED_ONE / 2),
        };

        let summary = summarize_camera_impulses(&snap);
        assert_eq!(summary.impulse_count, 2);
        assert_eq!(summary.max_trauma_bps, 7_500);
        assert!((summary.max_trauma_norm - 0.75).abs() < 1e-5);
        assert_eq!(summary.max_decay_frames, 18);
        assert!((summary.net_direction_world[0] - 1.0).abs() < 1e-5);
        assert!((summary.net_direction_world[1] - (-0.5)).abs() < 1e-5);
    }

    #[test]
    fn super_camera_hook_detects_l3_execution_and_critical_rite() {
        let mut snap = FrameSnapshot::default();
        snap.fighters[0].position = Vec2Fixed::from_int(-2, 0);
        snap.fighters[0].hp = 10_000;
        snap.fighters[0].max_hp = 10_000;
        snap.fighters[0].facing = FacingDirection::FacingRight;

        snap.fighters[1].position = Vec2Fixed::from_int(2, 0);
        snap.fighters[1].hp = 2_000; // 20% vitality -> Critical Rite eligible
        snap.fighters[1].max_hp = 10_000;
        snap.fighters[1].facing = FacingDirection::FacingLeft;

        // No super active initially.
        let idle_hook = detect_super_camera_hook(&snap);
        assert!(!idle_hook.active);
        assert_eq!(idle_hook.super_level, 0);

        // P1 triggers standard L3 Execution Rite (above 25% HP).
        snap.sfx_event_count = 1;
        snap.sfx_events[0] = SfxEvent {
            sound_cue_id: SfxCueId::SuperActivateL3 as u16,
            intensity_bps: BASIS_POINTS_ONE,
            location: Vec2Fixed::from_int(-2, 1),
        };
        let p1_l3 = detect_super_camera_hook(&snap);
        assert!(p1_l3.active);
        assert_eq!(p1_l3.super_level, 3);
        assert!(p1_l3.is_execution_rite);
        assert!(!p1_l3.is_critical_rite);
        assert_eq!(p1_l3.attacker_slot, 0);
        assert_eq!(p1_l3.facing_sign, 1);
        assert!((p1_l3.suggested_duration_sec - 2.2).abs() < 1e-5);

        // P2 triggers Critical Rite (<= 25% HP).
        snap.sfx_events[0].location = Vec2Fixed::from_int(2, 1);
        let p2_crit = detect_super_camera_hook(&snap);
        assert!(p2_crit.active);
        assert_eq!(p2_crit.super_level, 3);
        assert!(p2_crit.is_execution_rite);
        assert!(p2_crit.is_critical_rite);
        assert_eq!(p2_crit.attacker_slot, 1);
        assert_eq!(p2_crit.facing_sign, -1);
        assert!((p2_crit.suggested_duration_sec - 2.6).abs() < 1e-5);

        // VFX fallback when only SuperFreezeFlare is emitted.
        snap.sfx_event_count = 0;
        snap.vfx_event_count = 1;
        snap.vfx_events[0] = VfxEvent {
            effect_id: VfxEffectId::SuperFreezeFlare as u16,
            severity: 9_500,
            location: Vec2Fixed::from_int(-2, 1),
            mirror: 0,
            reserved: [0; 3],
        };
        let flare_hook = detect_super_camera_hook(&snap);
        assert!(flare_hook.active);
        assert_eq!(flare_hook.super_level, 3);
        assert!(flare_hook.is_execution_rite);
        assert_eq!(flare_hook.attacker_slot, 0);
    }
}
