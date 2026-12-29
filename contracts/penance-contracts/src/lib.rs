#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]
#![deny(missing_docs)]

//! Frozen Phase 0 data contracts for **PENANCE**.
//!
//! Every type exported from this crate is a zero-float, zero-allocation,
//! `#[repr(C)]` Plain Old Data (POD) value suitable for C-ABI / GDExtension
//! transport and deterministic rollback snapshots.

#[cfg(test)]
extern crate std;

/// Monotonic contract ABI version checked across the C-ABI / GDExtension boundary.
pub const CONTRACT_VERSION: u32 = 1;

/// Canonical fixed simulation tick rate in Hz.
pub const TICK_RATE_HZ: u32 = 60;

/// Fixed fighter slot count in every 1v1 match snapshot.
pub const MAX_FIGHTERS: usize = 2;

/// Fractional bit count for Q16.16 fixed-point coordinates (`1.0 == 65_536`).
pub const FIXED_FRAC_BITS: u32 = 16;

/// Fixed-point representation of `1.0` in Q16.16 format.
pub const FIXED_ONE: i32 = 1 << FIXED_FRAC_BITS;

/// Maximum Overclock Thermal Core capacity in milli-cells (`6.0` cells).
pub const OVERCLOCK_MAX_MILLICELLS: u16 = 6_000;

/// Single Overclock Thermal Cell in milli-cells (`1.0` cell).
pub const OVERCLOCK_CELL_MILLI: u16 = 1_000;

/// Exact Kinetic Guard drain base per frame (`8` milli-cells/frame, plus `1`
/// every 3rd Kinetic Guard frame = exact `500` milli-cells per 60 frames = `0.5` cells/sec).
pub const KINETIC_GUARD_BASE_DRAIN_PER_FRAME: u16 = 8;

/// Perfect Deflect restore in milli-cells (`1.5` cells).
pub const PERFECT_DEFLECT_RESTORE_MILLICELLS: u16 = 1_500;

/// Maximum Penance Super Gauge capacity in milli-stocks (`3.0` stocks).
pub const PENANCE_MAX_MILLISTOCKS: u16 = 3_000;

/// Single Penance Super stock in milli-stocks (`1.0` stock).
pub const PENANCE_STOCK_MILLI: u16 = 1_000;

/// Mandatory Thermal Meltdown duration in frames (`10` seconds at 60 FPS).
pub const MELTDOWN_DURATION_FRAMES: u16 = 600;

/// Normalized basis-point `1.0` scale for intensity/trauma (`10_000 == 1.0`).
pub const BASIS_POINTS_ONE: u16 = 10_000;

/// Fixed input buffer window depth in frames.
pub const INPUT_BUFFER_FRAMES: usize = 4;

/// Maximum simultaneous active hitboxes per fighter snapshot.
pub const MAX_ACTIVE_HITBOXES: usize = 4;

/// Maximum simultaneous active hurtboxes per fighter snapshot.
pub const MAX_ACTIVE_HURTBOXES: usize = 4;

/// Maximum VFX events emitted in a single frame snapshot.
pub const MAX_VFX_EVENTS: usize = 16;

/// Maximum SFX events emitted in a single frame snapshot.
pub const MAX_SFX_EVENTS: usize = 16;

/// Maximum camera impulses emitted in a single frame snapshot.
pub const MAX_CAMERA_IMPULSES: usize = 4;

/// Deterministic 2D vector using Q16.16 signed fixed-point components.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Vec2Fixed {
    /// Horizontal coordinate or velocity in Q16.16 fixed-point units.
    pub x: i32,
    /// Vertical coordinate or velocity in Q16.16 fixed-point units.
    pub y: i32,
}

impl Vec2Fixed {
    /// Zero vector `(0, 0)`.
    pub const ZERO: Self = Self { x: 0, y: 0 };

    /// Construct a vector directly from raw Q16.16 integer components.
    #[inline]
    pub const fn from_raw(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Construct a vector from whole integer world units.
    #[inline]
    pub const fn from_int(x: i32, y: i32) -> Self {
        Self {
            x: x << FIXED_FRAC_BITS,
            y: y << FIXED_FRAC_BITS,
        }
    }
}

/// Horizontal facing orientation of a fighter.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FacingDirection {
    /// Facing left (`-X`).
    FacingLeft = 0,
    /// Facing right (`+X`).
    #[default]
    FacingRight = 1,
}

/// Axis-aligned 2D bounding box in Q16.16 world coordinates.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BoxBounds {
    /// Minimum X bound (Q16.16).
    pub left: i32,
    /// Maximum Y bound (Q16.16, `+Y` is upward).
    pub top: i32,
    /// Maximum X bound (Q16.16).
    pub right: i32,
    /// Minimum Y bound (Q16.16).
    pub bottom: i32,
}

impl BoxBounds {
    /// Empty zero-area box at origin.
    pub const ZERO: Self = Self {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    /// Returns `true` if `self` and `other` have non-empty AABB intersection.
    #[inline]
    pub const fn intersects(&self, other: &Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.bottom < other.top
            && self.top > other.bottom
    }
}

/// Universal action IDs shared across all fighters.
/// Fighter-specific moves occupy IDs `>= 1000`.
pub mod universal_action {
    /// Neutral standing idle.
    pub const IDLE: u32 = 0;
    /// Forward ground walk.
    pub const WALK_FORWARD: u32 = 1;
    /// Backward ground walk.
    pub const WALK_BACK: u32 = 2;
    /// Crouching neutral.
    pub const CROUCH: u32 = 3;
    /// Neutral jump.
    pub const JUMP_NEUTRAL: u32 = 4;
    /// Forward jump.
    pub const JUMP_FORWARD: u32 = 5;
    /// Backward jump.
    pub const JUMP_BACK: u32 = 6;
    /// Standing guard.
    pub const BLOCK_HIGH: u32 = 7;
    /// Crouching guard.
    pub const BLOCK_LOW: u32 = 8;
    /// Hitstun recoil.
    pub const HITSTUN: u32 = 9;
    /// Grounded knockdown.
    pub const KNOCKDOWN: u32 = 10;
    /// Pneumatic Overclock Surge Dash.
    pub const SURGE_DASH: u32 = 11;
    /// Active Kinetic Guard hold (`MP + MK`).
    pub const KINETIC_GUARD: u32 = 12;
    /// 2-frame Perfect Deflect parry trigger.
    pub const PERFECT_DEFLECT: u32 = 13;
    /// Armored Breach Impact (`HP + HK`).
    pub const BREACH_IMPACT: u32 = 14;
    /// 5-frame universal Throw startup (`LP + LK`).
    pub const THROW_STARTUP: u32 = 15;
    /// Corner Meltdown Breach Impact crumple (82f untechable).
    pub const SYSTEM_LOCKOUT: u32 = 16;
}

/// Bitmask constants for `InputPacket::buttons`.
pub mod input_bits {
    /// Cardinal Up.
    pub const UP: u16 = 1 << 0;
    /// Cardinal Down.
    pub const DOWN: u16 = 1 << 1;
    /// Cardinal Left.
    pub const LEFT: u16 = 1 << 2;
    /// Cardinal Right.
    pub const RIGHT: u16 = 1 << 3;
    /// Light Punch (`LP`).
    pub const LP: u16 = 1 << 4;
    /// Medium Punch (`MP`).
    pub const MP: u16 = 1 << 5;
    /// Heavy Punch (`HP`).
    pub const HP: u16 = 1 << 6;
    /// Light Kick (`LK`).
    pub const LK: u16 = 1 << 7;
    /// Medium Kick (`MK`).
    pub const MK: u16 = 1 << 8;
    /// Heavy Kick (`HK`).
    pub const HK: u16 = 1 << 9;
    /// Optional dedicated Throw macro (`LP + LK`).
    pub const MACRO_THROW: u16 = 1 << 10;
    /// Optional dedicated Cyber-Parry / Kinetic Guard macro (`MP + MK`).
    pub const MACRO_PARRY: u16 = 1 << 11;
    /// Optional dedicated Breach Impact macro (`HP + HK`).
    pub const MACRO_BREACH: u16 = 1 << 12;
    /// Optional dedicated Surge Dash macro.
    pub const MACRO_DASH: u16 = 1 << 13;
}

/// Single-frame player input packet transmitted over local input or rollback netcode.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InputPacket {
    /// Simulation frame index this input applies to.
    pub frame_number: u64,
    /// Player slot index (`0` = P1, `1` = P2).
    pub player_index: u8,
    /// Explicit alignment padding (always `0`).
    pub reserved0: u8,
    /// Bitmask of directional and 6-button/macro flags (`input_bits::*`).
    pub buttons: u16,
    /// Explicit alignment padding (always `0`).
    pub reserved1: u32,
}

impl InputPacket {
    /// Construct a zero-padded input packet.
    #[inline]
    pub const fn new(frame_number: u64, player_index: u8, buttons: u16) -> Self {
        Self {
            frame_number,
            player_index,
            reserved0: 0,
            buttons,
            reserved1: 0,
        }
    }

    /// Apply tournament SOCD cleaning:
    /// - `Left + Right` -> Neutral
    /// - `Up + Down` -> Absolute Neutral
    #[inline]
    pub const fn clean_socd(buttons: u16) -> u16 {
        let mut cleaned = buttons;
        if (cleaned & input_bits::LEFT) != 0 && (cleaned & input_bits::RIGHT) != 0 {
            cleaned &= !(input_bits::LEFT | input_bits::RIGHT);
        }
        if (cleaned & input_bits::UP) != 0 && (cleaned & input_bits::DOWN) != 0 {
            cleaned &= !(input_bits::UP | input_bits::DOWN);
        }
        cleaned
    }
}

/// Standardized visual effect cue identifiers emitted by `sim-core`.
#[repr(u16)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum VfxEffectId {
    /// No effect.
    #[default]
    None = 0,
    /// Light hit spark burst.
    HitSparkLight = 1,
    /// Medium hit spark + directional vapor vent.
    HitSparkMedium = 2,
    /// Heavy / counter-hit flash + deep smear.
    HitSparkHeavy = 3,
    /// Guard spark.
    BlockSpark = 4,
    /// Overclock / EX sodium-amber flash + steam.
    OverclockFlash = 5,
    /// Kinetic Guard barrier shimmer.
    KineticGuardBarrier = 6,
    /// Perfect Deflect radial burst + desaturation cue.
    PerfectDeflectBurst = 7,
    /// Breach Impact white-gold electrical arc lattice.
    BreachImpactArc = 8,
    /// Thermal Meltdown continuous exhaust vent.
    MeltdownSteamVent = 9,
    /// Penance Super freeze dramatic flare.
    SuperFreezeFlare = 10,
    /// Directional hydraulic fluid / ichor splatter.
    HydraulicIchorSplatter = 11,
}

/// Visual effect event emitted into the immutable per-frame snapshot.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VfxEvent {
    /// Effect identifier (`VfxEffectId as u16`).
    pub effect_id: u16,
    /// Severity tier (`0..=10000` basis points or discrete tier).
    pub severity: u16,
    /// World-space Q16.16 spawn coordinate.
    pub location: Vec2Fixed,
    /// Non-zero when horizontally mirrored (`FacingLeft`).
    pub mirror: u8,
    /// Explicit alignment padding (always `0`).
    pub reserved: [u8; 3],
}

/// Standardized audio cue identifiers consumed by WS5 (`client/audio`).
#[repr(u16)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SfxCueId {
    /// Silent / unused slot.
    #[default]
    None = 0,
    /// Light attack whiff whoosh.
    WhooshLight = 1,
    /// Medium attack whiff whoosh.
    WhooshMedium = 2,
    /// Heavy attack whiff whoosh.
    WhooshHeavy = 3,
    /// Light attack impact.
    HitLight = 4,
    /// Medium attack impact.
    HitMedium = 5,
    /// Heavy attack impact.
    HitHeavy = 6,
    /// Counter-hit impact accent.
    CounterHit = 7,
    /// Light guard clank.
    BlockLight = 8,
    /// Heavy guard impact.
    BlockHeavy = 9,
    /// Throw connect grab.
    ThrowConnect = 10,
    /// Throw tech break.
    ThrowTech = 11,
    /// Kinetic Guard active hum.
    KineticGuardHum = 12,
    /// Perfect Deflect metallic clang.
    PerfectDeflectClang = 13,
    /// Pneumatic Surge Dash burst.
    SurgeDashBurst = 14,
    /// Breach Impact armored charge.
    BreachImpactCharge = 15,
    /// Breach Impact heavy crumple connect.
    BreachImpactConnect = 16,
    /// Thermal Meltdown warning siren.
    MeltdownAlarm = 17,
    /// Thermal Meltdown continuous steam hiss.
    MeltdownSteamLoop = 18,
    /// Level 1 Redline Protocol activation.
    SuperActivateL1 = 19,
    /// Level 2 Augment Override activation.
    SuperActivateL2 = 20,
    /// Level 3 Execution Rite activation.
    SuperActivateL3 = 21,
    /// Metallic industrial footstep.
    FootstepMetal = 22,
    /// Round start/end announcer stinger.
    RoundAnnounce = 23,
}

impl SfxCueId {
    /// Complete ordered list of every `SfxCueId` variant for exhaustiveness tests.
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::WhooshLight,
        Self::WhooshMedium,
        Self::WhooshHeavy,
        Self::HitLight,
        Self::HitMedium,
        Self::HitHeavy,
        Self::CounterHit,
        Self::BlockLight,
        Self::BlockHeavy,
        Self::ThrowConnect,
        Self::ThrowTech,
        Self::KineticGuardHum,
        Self::PerfectDeflectClang,
        Self::SurgeDashBurst,
        Self::BreachImpactCharge,
        Self::BreachImpactConnect,
        Self::MeltdownAlarm,
        Self::MeltdownSteamLoop,
        Self::SuperActivateL1,
        Self::SuperActivateL2,
        Self::SuperActivateL3,
        Self::FootstepMetal,
        Self::RoundAnnounce,
    ];

    /// Decode a raw `u16` cue ID into a typed `SfxCueId`.
    #[inline]
    pub const fn from_u16(raw: u16) -> Option<Self> {
        match raw {
            0 => Some(Self::None),
            1 => Some(Self::WhooshLight),
            2 => Some(Self::WhooshMedium),
            3 => Some(Self::WhooshHeavy),
            4 => Some(Self::HitLight),
            5 => Some(Self::HitMedium),
            6 => Some(Self::HitHeavy),
            7 => Some(Self::CounterHit),
            8 => Some(Self::BlockLight),
            9 => Some(Self::BlockHeavy),
            10 => Some(Self::ThrowConnect),
            11 => Some(Self::ThrowTech),
            12 => Some(Self::KineticGuardHum),
            13 => Some(Self::PerfectDeflectClang),
            14 => Some(Self::SurgeDashBurst),
            15 => Some(Self::BreachImpactCharge),
            16 => Some(Self::BreachImpactConnect),
            17 => Some(Self::MeltdownAlarm),
            18 => Some(Self::MeltdownSteamLoop),
            19 => Some(Self::SuperActivateL1),
            20 => Some(Self::SuperActivateL2),
            21 => Some(Self::SuperActivateL3),
            22 => Some(Self::FootstepMetal),
            23 => Some(Self::RoundAnnounce),
            _ => None,
        }
    }
}

/// Sound effect event emitted into the immutable per-frame snapshot.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SfxEvent {
    /// Sound cue identifier (`SfxCueId as u16`).
    pub sound_cue_id: u16,
    /// Normalized intensity in basis points (`0..=10_000`, where `10_000 == 1.0`).
    pub intensity_bps: u16,
    /// World-space Q16.16 emitter position for stereo panning.
    pub location: Vec2Fixed,
}

/// Camera shake/impulse event emitted by `sim-core` for presentation feel.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CameraImpulse {
    /// Normalized camera trauma in basis points (`0..=10_000`, where `10_000 == 1.0`).
    pub trauma_bps: u16,
    /// Decay duration in 60 FPS frames.
    pub decay_frames: u16,
    /// Directional impulse vector in Q16.16 fixed-point units.
    pub direction: Vec2Fixed,
}

/// Visual asset fidelity ladder tier (`AssetManifest::tier`).
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssetTier {
    /// Parametric capsule + colored hit/hurt/pushbox greybox.
    #[default]
    L0Greybox = 0,
    /// Concept/orthographic 2D billboard proxy.
    L1Proxy2D = 1,
    /// Mid-poly 3D blockout + stepped animatic rig.
    L2Blockout3D = 2,
    /// High-res sculpt bake + custom Godot cel/PBR shader.
    L3AaaRig = 3,
    /// Final retail polish, VFX ribbons, and precompiled PSOs.
    L4Final = 4,
}

/// Immutable per-fighter state exported in every `FrameSnapshot`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FighterSnapshot {
    /// Stable numeric fighter ID (`1` = Vex-09, `2` = Sister Null, `3` = Kiln-4, `4` = Archivist Kane).
    pub fighter_id: u32,
    /// World-space Q16.16 anchor position.
    pub position: Vec2Fixed,
    /// World-space Q16.16 velocity per 60 FPS tick.
    pub velocity: Vec2Fixed,
    /// Current horizontal facing orientation.
    pub facing: FacingDirection,
    /// Non-zero when fighter is locked in Thermal Meltdown.
    pub in_meltdown: u8,
    /// Valid entries in `active_hitboxes` (`0..=MAX_ACTIVE_HITBOXES`).
    pub active_hitbox_count: u8,
    /// Valid entries in `active_hurtboxes` (`0..=MAX_ACTIVE_HURTBOXES`).
    pub active_hurtbox_count: u8,
    /// Current action or move identifier.
    pub action_id: u32,
    /// Elapsed 60 FPS frames within `action_id`.
    pub action_frame: u32,
    /// Remaining logical hit-stop freeze frames.
    pub hitstop_remaining: u16,
    /// Overclock Thermal Core in milli-cells (`0..=6_000`, `1_000 == 1 cell`).
    pub overclock_millicells: u16,
    /// Penance Super Gauge in milli-stocks (`0..=3_000`, `1_000 == 1 stock`).
    pub penance_millistocks: u16,
    /// Remaining Thermal Meltdown frames (`0..=600`).
    pub meltdown_timer: u16,
    /// Current health points.
    pub hp: i32,
    /// Maximum health points for HUD normalization.
    pub max_hp: i32,
    /// Signed frame advantage relative to opponent (`+` advantage, `-` disadvantage).
    pub frame_advantage: i16,
    /// Current active hit combo counter.
    pub combo_count: u16,
    /// Ground/body pushbox in Q16.16 world space.
    pub pushbox: BoxBounds,
    /// Fixed-capacity active attack hitboxes in Q16.16 world space.
    pub active_hitboxes: [BoxBounds; MAX_ACTIVE_HITBOXES],
    /// Fixed-capacity active vulnerable hurtboxes in Q16.16 world space.
    pub active_hurtboxes: [BoxBounds; MAX_ACTIVE_HURTBOXES],
}

/// Complete immutable per-frame simulation snapshot exported across the C-ABI / GDExtension boundary.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FrameSnapshot {
    /// Contract ABI version (`CONTRACT_VERSION`).
    pub contract_version: u32,
    /// Valid entries in `vfx_events` (`0..=MAX_VFX_EVENTS`).
    pub vfx_event_count: u8,
    /// Valid entries in `sfx_events` (`0..=MAX_SFX_EVENTS`).
    pub sfx_event_count: u8,
    /// Valid entries in `camera_impulses` (`0..=MAX_CAMERA_IMPULSES`).
    pub camera_impulse_count: u8,
    /// Current round index (`1`-based).
    pub round_number: u8,
    /// Monotonic simulation frame tick counter.
    pub frame_number: u64,
    /// Deterministic rolling FNV-1a `u64` state checksum.
    pub checksum: u64,
    /// Remaining round clock in 60 FPS frames (`99 * 60 == 5940`).
    pub round_timer_frames: u32,
    /// Explicit alignment padding (always `0`).
    pub reserved0: u32,
    /// Fixed 2-fighter array `[P1, P2]`.
    pub fighters: [FighterSnapshot; MAX_FIGHTERS],
    /// Fixed-capacity per-frame VFX event queue.
    pub vfx_events: [VfxEvent; MAX_VFX_EVENTS],
    /// Fixed-capacity per-frame SFX event queue.
    pub sfx_events: [SfxEvent; MAX_SFX_EVENTS],
    /// Fixed-capacity per-frame camera impulse queue.
    pub camera_impulses: [CameraImpulse; MAX_CAMERA_IMPULSES],
}

impl Default for FrameSnapshot {
    fn default() -> Self {
        Self {
            contract_version: CONTRACT_VERSION,
            vfx_event_count: 0,
            sfx_event_count: 0,
            camera_impulse_count: 0,
            round_number: 1,
            frame_number: 0,
            checksum: 0,
            round_timer_frames: 99 * TICK_RATE_HZ,
            reserved0: 0,
            fighters: [FighterSnapshot::default(); MAX_FIGHTERS],
            vfx_events: [VfxEvent::default(); MAX_VFX_EVENTS],
            sfx_events: [SfxEvent::default(); MAX_SFX_EVENTS],
            camera_impulses: [CameraImpulse::default(); MAX_CAMERA_IMPULSES],
        }
    }
}

/// Deterministic 64-bit FNV-1a hasher (endian-invariant via explicit little-endian encoding).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Fnv1a64 {
    state: u64,
}

impl Fnv1a64 {
    /// Standard 64-bit FNV-1a offset basis.
    pub const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// Standard 64-bit FNV-1a prime.
    pub const PRIME: u64 = 0x0000_0100_0000_01b3;

    /// Create a fresh FNV-1a hasher.
    #[inline]
    pub const fn new() -> Self {
        Self {
            state: Self::OFFSET_BASIS,
        }
    }

    /// Mix a byte slice into the running digest.
    #[inline]
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(Self::PRIME);
        }
    }

    /// Mix a `u8`.
    #[inline]
    pub fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    /// Mix a `u16` in little-endian byte order.
    #[inline]
    pub fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Mix an `i16` in little-endian byte order.
    #[inline]
    pub fn write_i16(&mut self, v: i16) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Mix a `u32` in little-endian byte order.
    #[inline]
    pub fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Mix an `i32` in little-endian byte order.
    #[inline]
    pub fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Mix a `u64` in little-endian byte order.
    #[inline]
    pub fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Finalize and return the `u64` digest.
    #[inline]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, size_of};

    #[test]
    fn pod_sizes_and_c_abi_layout() {
        assert_eq!(size_of::<Vec2Fixed>(), 8);
        assert_eq!(size_of::<BoxBounds>(), 16);
        assert_eq!(size_of::<InputPacket>(), 16);
        assert_eq!(size_of::<VfxEvent>(), 16);
        assert_eq!(size_of::<SfxEvent>(), 12);
        assert_eq!(size_of::<CameraImpulse>(), 12);
        assert_eq!(align_of::<FrameSnapshot>(), 8);
        assert!(size_of::<FrameSnapshot>() < 4096);
    }

    #[test]
    fn socd_cleaning_matches_gdd() {
        let lr = input_bits::LEFT | input_bits::RIGHT | input_bits::LP;
        assert_eq!(InputPacket::clean_socd(lr), input_bits::LP);

        let ud = input_bits::UP | input_bits::DOWN | input_bits::HK;
        assert_eq!(InputPacket::clean_socd(ud), input_bits::HK);
    }

    #[test]
    fn sfx_cue_roundtrip_is_exhaustive() {
        for &cue in SfxCueId::ALL {
            assert_eq!(SfxCueId::from_u16(cue as u16), Some(cue));
        }
        assert_eq!(SfxCueId::from_u16(u16::MAX), None);
    }

    #[test]
    fn fnv1a_is_deterministic() {
        let mut h1 = Fnv1a64::new();
        h1.write_u64(42);
        h1.write_i32(-123_456);

        let mut h2 = Fnv1a64::new();
        h2.write_u64(42);
        h2.write_i32(-123_456);

        assert_eq!(h1.finish(), h2.finish());
        assert_ne!(h1.finish(), Fnv1a64::OFFSET_BASIS);
    }
}
