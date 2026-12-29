//! Fixed-capacity POD projectile, ground hazard, scanline, and trap simulation.
//!
//! Strictly `#![no_std]`, zero floats, zero heap allocations, and deterministic
//! slot-ordered iteration for bit-for-bit rollback parity.

use crate::combat::{add_override, box_overlap_center, pushback_dir};
use crate::fixed::scale_bps_i32;
use crate::input::is_holding_back;
use crate::moves::{
    FighterMoveset, HitHeight, InvulnKind, MoveDef, NO_MOVE_INDEX, ProjectileSpawnKind,
};
use crate::state::{
    GameState, PERFECT_DEFLECT_FREEZE_FRAMES, PERFECT_DEFLECT_WINDOW_FRAMES,
    STAGE_HALF_WIDTH_FIXED, THROW_INVULN_GRACE_FRAMES, sim_action,
};
use exoshell_contracts::{
    BoxBounds, CameraImpulse, FIXED_ONE, FacingDirection, Fnv1a64, MAX_FIGHTERS,
    OVERCLOCK_MAX_MILLICELLS, PERFECT_DEFLECT_RESTORE_MILLICELLS, SfxCueId, SfxEvent, Vec2Fixed,
    VfxEffectId, VfxEvent, input_bits, universal_action,
};

/// Maximum simultaneous projectile, hazard, scanline, and trap entities in `GameState`.
pub const MAX_PROJECTILES: usize = 16;

/// Horizontal travel speed for Vex-09 standard Arc Bolt (Q16.16 units per 60 FPS tick).
pub const ARC_BOLT_SPEED_FIXED: i32 = 12_288;

/// Horizontal travel speed for Vex-09 Overclock (EX) Arc Bolt (Q16.16 units per tick).
pub const ARC_BOLT_EX_SPEED_FIXED: i32 = 15_360;

/// Frame spacing between the 1st and 2nd piercing bolts of EX Arc Bolt.
pub const ARC_BOLT_EX_SECOND_BOLT_DELAY: u16 = 4;

/// Maximum lifetime in frames for an Arc Bolt projectile before despawning.
pub const ARC_BOLT_MAX_FRAMES: u16 = 120;

/// Exact active ground-fire hazard duration for Kiln-4 Thermal Vent (45 frames per GDD).
pub const THERMAL_VENT_DURATION_FRAMES: u16 = 45;

/// Cooldown frames between successive burn hits of Thermal Vent ground fire.
pub const THERMAL_VENT_HIT_COOLDOWN_FRAMES: u16 = 15;

/// Minimum active duration in frames for OPTIC KANE's Scanline Beam scanline.
pub const SCANLINE_BEAM_ACTIVE_FRAMES: u16 = 4;

/// Exact armed countdown duration for OPTIC KANE's Survey Trap (120 frames per GDD).
pub const SURVEY_TRAP_COUNTDOWN_FRAMES: u16 = 120;

/// Active explosion hitbox duration in frames when a Survey Trap detonates.
pub const SURVEY_TRAP_BLAST_FRAMES: u16 = 6;

/// Default horizontal deployment offset for Survey Trap in front of caster (`3.0` world units).
pub const SURVEY_TRAP_DEPLOY_OFFSET_X: i32 = 3 * FIXED_ONE;

/// Default vertical anchor height for floating Survey Trap (`1.20` world units; intersects Scanline Beam).
pub const SURVEY_TRAP_DEPLOY_Y: i32 = 78_643;

/// Base half-width of a detonating Survey Trap explosion (`1.30` world units).
pub const SURVEY_TRAP_BLAST_HALF_WIDTH: i32 = 85_197;

/// Vertical blast ceiling of a detonating Survey Trap (`2.00` world units from ground `y = 0`).
pub const SURVEY_TRAP_BLAST_HEIGHT: i32 = 2 * FIXED_ONE;

/// Maximum simultaneously armed Survey Traps per fighter.
pub const MAX_SURVEY_TRAPS_PER_FIGHTER: usize = 2;

/// Archetype of a projectile, ground hazard, scanline beam, or deployable trap.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectileKind {
    /// Empty / inactive slot.
    #[default]
    None = 0,
    /// Vex-09 Arc Bolt (`236_P` / `236_2P`) horizontal plasma slug.
    ArcBolt = 1,
    /// Kiln-4 Thermal Vent (`236_P` / `236_2P`) 45-frame molten ground fire hazard.
    ThermalVent = 2,
    /// OPTIC KANE Scanline Beam (`236_P` / `236_2P`) instant full-screen horizontal scanline.
    ScanlineBeam = 3,
    /// OPTIC KANE Survey Trap (`214_P` / `214_2P`) 120f countdown / laser-detonated drone.
    SurveyTrap = 4,
}

/// Lifecycle phase of a `ProjectileEntity`.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectilePhase {
    /// Slot is unused.
    #[default]
    Inactive = 0,
    /// Active damaging projectile, ground hazard, or scanline.
    Active = 1,
    /// Armed stationary sensor drone counting down to detonation.
    Armed = 2,
    /// Detonating trap blast emitting active explosion hitbox.
    Detonating = 3,
    /// Waiting `spawn_delay_frames` before becoming active (EX Arc Bolt 2nd bolt).
    PendingSpawn = 4,
}

/// Bitflag constants for [`ProjectileEntity::flags`].
pub mod projectile_flags {
    /// Spawned from an Overclock (EX) special.
    pub const IS_EX: u8 = 1 << 0;
    /// Pierces / destroys weaker enemy projectiles without self-destructing.
    pub const PIERCES_PROJECTILES: u8 = 1 << 1;
    /// Incinerates overlapping enemy non-beam projectiles (Thermal Vent).
    pub const INCINERATES_PROJECTILES: u8 = 1 << 2;
    /// Hits grounded targets only (`position.y <= 0`).
    pub const GROUND_ONLY: u8 = 1 << 3;
    /// Scanline beam that triggers immediate detonation of intersecting friendly Survey Traps.
    pub const DETONATES_TRAPS: u8 = 1 << 4;
    /// Trap detonation was triggered early by a friendly Scanline Beam scanline.
    pub const LASER_DETONATED: u8 = 1 << 5;
    /// Causes grounded knockdown on hit.
    pub const CAUSES_KNOCKDOWN: u8 = 1 << 6;
}

/// Flat `Copy + #[repr(C)]` POD slot for projectiles, hazards, scanlines, and traps.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectileEntity {
    /// Monotonic deterministic entity ID (`0` when inactive).
    pub entity_id: u32,
    /// Source move numeric ID (`1020`, `1023`, `3022`, `3026`, `4020`, `4021`, etc.).
    pub source_move_id: u32,
    /// World-space Q16.16 anchor position.
    pub position: Vec2Fixed,
    /// World-space Q16.16 velocity per 60 FPS tick.
    pub velocity: Vec2Fixed,
    /// World-space Q16.16 active bounding box.
    pub bounds: BoxBounds,
    /// Local half-width in Q16.16 (used to rebuild `bounds` around `position.x`).
    pub half_width: i32,
    /// Local vertical extent in Q16.16 (`bottom = position.y`, `top = position.y + height`).
    pub height: i32,
    /// Base hit damage in HP.
    pub damage: i32,
    /// Chip damage dealt when defender is in Thermal Meltdown.
    pub chip_damage: i32,
    /// Horizontal pushback velocity magnitude on connect (Q16.16).
    pub pushback: i32,
    /// Remaining frames in the current phase (`45` for ThermalVent, `120` for armed SurveyTrap).
    pub remaining_frames: u16,
    /// Configured maximum frames for the current phase.
    pub max_frames: u16,
    /// Elapsed frames in the current phase.
    pub elapsed_frames: u16,
    /// Remaining cooldown frames before this entity may connect again.
    pub hit_cooldown: u16,
    /// Hitstun frames applied on clean hit.
    pub hitstun_frames: u16,
    /// Blockstun frames applied on guard.
    pub blockstun_frames: u16,
    /// Hitstop / blockstop freeze frames applied to opponent on connect.
    pub hitstop_frames: u16,
    /// Override meter gained by owner on connect (milli-stocks).
    pub override_gain_millistocks: u16,
    /// Combo hitstun decay in basis points (`>= 1200`).
    pub hitstun_decay_bps: u16,
    /// Countdown before `PendingSpawn` transitions to `Active`.
    pub spawn_delay_frames: u16,
    /// Entity archetype (`ProjectileKind`).
    pub kind: ProjectileKind,
    /// Lifecycle phase (`ProjectilePhase`).
    pub phase: ProjectilePhase,
    /// Owning player slot (`0` = P1, `1` = P2).
    pub owner_slot: u8,
    /// Horizontal orientation.
    pub facing: FacingDirection,
    /// Attack guard height requirement.
    pub hit_height: HitHeight,
    /// Remaining hits before this entity is spent (`0` = non-damaging/exhausted).
    pub hits_remaining: u8,
    /// Behavior bitflags (`projectile_flags::*`).
    pub flags: u8,
    /// Explicit alignment padding (always `0`).
    pub reserved: u8,
}

impl ProjectileEntity {
    /// Empty inactive entity slot.
    pub const EMPTY: Self = Self {
        entity_id: 0,
        source_move_id: 0,
        position: Vec2Fixed::ZERO,
        velocity: Vec2Fixed::ZERO,
        bounds: BoxBounds::ZERO,
        half_width: 0,
        height: 0,
        damage: 0,
        chip_damage: 0,
        pushback: 0,
        remaining_frames: 0,
        max_frames: 0,
        elapsed_frames: 0,
        hit_cooldown: 0,
        hitstun_frames: 0,
        blockstun_frames: 0,
        hitstop_frames: 0,
        override_gain_millistocks: 0,
        hitstun_decay_bps: 1_500,
        spawn_delay_frames: 0,
        kind: ProjectileKind::None,
        phase: ProjectilePhase::Inactive,
        owner_slot: 0,
        facing: FacingDirection::FacingRight,
        hit_height: HitHeight::Mid,
        hits_remaining: 0,
        flags: 0,
        reserved: 0,
    };

    /// Returns `true` if this slot holds a live entity in any non-inactive phase.
    #[inline]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, ProjectilePhase::Inactive)
            && !matches!(self.kind, ProjectileKind::None)
    }

    /// Returns `true` if this entity currently emits a damaging hitbox.
    #[inline]
    pub const fn is_damaging(&self) -> bool {
        matches!(
            self.phase,
            ProjectilePhase::Active | ProjectilePhase::Detonating
        ) && self.hits_remaining > 0
    }

    /// Returns `true` if the specified `projectile_flags::*` bit is set.
    #[inline]
    pub const fn has_flag(&self, flag: u8) -> bool {
        (self.flags & flag) != 0
    }

    /// Recompute `bounds` from `position`, `half_width`, and `height`.
    #[inline]
    pub const fn recompute_bounds(&mut self) {
        self.bounds = BoxBounds {
            left: self.position.x.saturating_sub(self.half_width),
            top: self.position.y.saturating_add(self.height),
            right: self.position.x.saturating_add(self.half_width),
            bottom: self.position.y,
        };
    }

    /// Mix all deterministic entity fields into a running FNV-1a checksum.
    pub fn hash_into(&self, hasher: &mut Fnv1a64) {
        hasher.write_u32(self.entity_id);
        hasher.write_u32(self.source_move_id);
        hasher.write_i32(self.position.x);
        hasher.write_i32(self.position.y);
        hasher.write_i32(self.velocity.x);
        hasher.write_i32(self.velocity.y);
        hasher.write_i32(self.bounds.left);
        hasher.write_i32(self.bounds.top);
        hasher.write_i32(self.bounds.right);
        hasher.write_i32(self.bounds.bottom);
        hasher.write_i32(self.half_width);
        hasher.write_i32(self.height);
        hasher.write_i32(self.damage);
        hasher.write_i32(self.chip_damage);
        hasher.write_i32(self.pushback);
        hasher.write_u16(self.remaining_frames);
        hasher.write_u16(self.max_frames);
        hasher.write_u16(self.elapsed_frames);
        hasher.write_u16(self.hit_cooldown);
        hasher.write_u16(self.hitstun_frames);
        hasher.write_u16(self.blockstun_frames);
        hasher.write_u16(self.hitstop_frames);
        hasher.write_u16(self.override_gain_millistocks);
        hasher.write_u16(self.hitstun_decay_bps);
        hasher.write_u16(self.spawn_delay_frames);
        hasher.write_u8(self.kind as u8);
        hasher.write_u8(self.phase as u8);
        hasher.write_u8(self.owner_slot);
        hasher.write_u8(self.facing as u8);
        hasher.write_u8(self.hit_height as u8);
        hasher.write_u8(self.hits_remaining);
        hasher.write_u8(self.flags);
    }
}

/// Allocate the first free slot in `state.projectiles`, or recycle the oldest slot if full.
fn alloc_projectile_slot(state: &mut GameState) -> (usize, u32) {
    let mut chosen = 0usize;
    let mut found_free = false;
    let mut oldest_id = u32::MAX;

    for i in 0..MAX_PROJECTILES {
        if !state.projectiles[i].is_active() {
            chosen = i;
            found_free = true;
            break;
        }
        if state.projectiles[i].entity_id < oldest_id {
            oldest_id = state.projectiles[i].entity_id;
            chosen = i;
        }
    }
    let _ = found_free;

    let id = state.next_projectile_id.max(1);
    state.next_projectile_id = id.wrapping_add(1).max(1);
    (chosen, id)
}

/// Enforce per-fighter trap cap by recycling the oldest armed Survey Trap if at capacity.
fn enforce_trap_limit(state: &mut GameState, owner_slot: u8) {
    let mut count = 0usize;
    let mut oldest_idx = None;
    let mut oldest_id = u32::MAX;

    for i in 0..MAX_PROJECTILES {
        let p = &state.projectiles[i];
        if p.is_active()
            && p.owner_slot == owner_slot
            && p.kind == ProjectileKind::SurveyTrap
            && p.phase == ProjectilePhase::Armed
        {
            count += 1;
            if p.entity_id < oldest_id {
                oldest_id = p.entity_id;
                oldest_idx = Some(i);
            }
        }
    }

    if count >= MAX_SURVEY_TRAPS_PER_FIGHTER
        && let Some(idx) = oldest_idx
    {
        state.projectiles[idx] = ProjectileEntity::EMPTY;
    }
}

/// Spawn any projectile, ground hazard, scanline, or trap associated with `mv`
/// when the owning fighter reaches its spawn frame (`startup_frames + 1`).
pub fn spawn_move_projectile(state: &mut GameState, owner_idx: usize, mv: &MoveDef) {
    let spawn = mv.projectile_spawn;
    if spawn == ProjectileSpawnKind::None {
        return;
    }

    let owner = state.fighters[owner_idx];
    let facing = owner.facing;
    let facing_sign: i32 = match facing {
        FacingDirection::FacingRight => 1,
        FacingDirection::FacingLeft => -1,
    };
    let mirror = u8::from(facing == FacingDirection::FacingLeft);
    let remaining_move = mv.total_frames.saturating_sub(owner.action_frame as u16) as i32;
    let hitstun = (remaining_move + i32::from(mv.on_hit_adv)).clamp(14, 48) as u16;
    let blockstun = (remaining_move + i32::from(mv.on_block_adv)).clamp(10, 36) as u16;
    let hitstop = mv.hitstop_frames.clamp(6, 18);
    let decay = mv.hitstun_decay_bps.clamp(1_200, 10_000);

    match spawn {
        ProjectileSpawnKind::None => {}
        ProjectileSpawnKind::ArcBolt => {
            let (slot, id) = alloc_projectile_slot(state);
            let spawn_x = owner
                .position
                .x
                .saturating_add(facing_sign.saturating_mul(65_536));
            let mut p = ProjectileEntity {
                entity_id: id,
                source_move_id: mv.numeric_id,
                position: Vec2Fixed::from_raw(spawn_x, 65_536),
                velocity: Vec2Fixed::from_raw(facing_sign.saturating_mul(ARC_BOLT_SPEED_FIXED), 0),
                bounds: BoxBounds::ZERO,
                half_width: 26_214,
                height: 32_768,
                damage: mv.damage.max(1),
                chip_damage: mv.chip_damage,
                pushback: 7_500,
                remaining_frames: ARC_BOLT_MAX_FRAMES,
                max_frames: ARC_BOLT_MAX_FRAMES,
                elapsed_frames: 0,
                hit_cooldown: 0,
                hitstun_frames: hitstun,
                blockstun_frames: blockstun,
                hitstop_frames: hitstop,
                override_gain_millistocks: mv.override_gain_millistocks,
                hitstun_decay_bps: decay,
                spawn_delay_frames: 0,
                kind: ProjectileKind::ArcBolt,
                phase: ProjectilePhase::Active,
                owner_slot: owner_idx as u8,
                facing,
                hit_height: mv.hit_height,
                hits_remaining: 1,
                flags: 0,
                reserved: 0,
            };
            p.recompute_bounds();
            state.projectiles[slot] = p;
        }
        ProjectileSpawnKind::ArcBoltEx => {
            // EX Arc Bolt fires two consecutive piercing plasma bolts.
            let dmg_first = (mv.damage / 2).max(1);
            let dmg_second = (mv.damage - dmg_first).max(1);
            let chip_first = mv.chip_damage / 2;
            let chip_second = mv.chip_damage - chip_first;
            let spawn_x = owner
                .position
                .x
                .saturating_add(facing_sign.saturating_mul(65_536));
            let flags = projectile_flags::IS_EX | projectile_flags::PIERCES_PROJECTILES;

            let (slot1, id1) = alloc_projectile_slot(state);
            let mut bolt1 = ProjectileEntity {
                entity_id: id1,
                source_move_id: mv.numeric_id,
                position: Vec2Fixed::from_raw(spawn_x, 65_536),
                velocity: Vec2Fixed::from_raw(
                    facing_sign.saturating_mul(ARC_BOLT_EX_SPEED_FIXED),
                    0,
                ),
                bounds: BoxBounds::ZERO,
                half_width: 29_491,
                height: 36_045,
                damage: dmg_first,
                chip_damage: chip_first,
                pushback: 7_500,
                remaining_frames: ARC_BOLT_MAX_FRAMES,
                max_frames: ARC_BOLT_MAX_FRAMES,
                elapsed_frames: 0,
                hit_cooldown: 0,
                hitstun_frames: hitstun.max(20),
                blockstun_frames: blockstun.max(16),
                hitstop_frames: hitstop,
                override_gain_millistocks: mv.override_gain_millistocks / 2,
                hitstun_decay_bps: decay,
                spawn_delay_frames: 0,
                kind: ProjectileKind::ArcBolt,
                phase: ProjectilePhase::Active,
                owner_slot: owner_idx as u8,
                facing,
                hit_height: mv.hit_height,
                hits_remaining: 1,
                flags,
                reserved: 0,
            };
            bolt1.recompute_bounds();
            state.projectiles[slot1] = bolt1;

            let (slot2, id2) = alloc_projectile_slot(state);
            let mut bolt2 = bolt1;
            bolt2.entity_id = id2;
            bolt2.damage = dmg_second;
            bolt2.chip_damage = chip_second;
            bolt2.override_gain_millistocks =
                mv.override_gain_millistocks - (mv.override_gain_millistocks / 2);
            bolt2.phase = ProjectilePhase::PendingSpawn;
            bolt2.spawn_delay_frames = ARC_BOLT_EX_SECOND_BOLT_DELAY;
            bolt2.bounds = BoxBounds::ZERO;
            state.projectiles[slot2] = bolt2;
        }
        ProjectileSpawnKind::ThermalVent | ProjectileSpawnKind::ThermalVentEx => {
            let is_ex = spawn == ProjectileSpawnKind::ThermalVentEx;
            let half_w = if is_ex { 72_090 } else { 52_429 };
            let height = if is_ex { 32_768 } else { 26_214 };
            let raw_x = owner
                .position
                .x
                .saturating_add(facing_sign.saturating_mul(98_304));
            let clamped_x = raw_x.clamp(
                -STAGE_HALF_WIDTH_FIXED + half_w,
                STAGE_HALF_WIDTH_FIXED - half_w,
            );
            let (slot, id) = alloc_projectile_slot(state);
            let mut flags =
                projectile_flags::INCINERATES_PROJECTILES | projectile_flags::GROUND_ONLY;
            if is_ex {
                flags |= projectile_flags::IS_EX;
            }
            let mut hazard = ProjectileEntity {
                entity_id: id,
                source_move_id: mv.numeric_id,
                position: Vec2Fixed::from_raw(clamped_x, 0),
                velocity: Vec2Fixed::ZERO,
                bounds: BoxBounds::ZERO,
                half_width: half_w,
                height,
                damage: if is_ex { 320 } else { 250 },
                chip_damage: if is_ex { 70 } else { 50 },
                pushback: 4_800,
                remaining_frames: THERMAL_VENT_DURATION_FRAMES,
                max_frames: THERMAL_VENT_DURATION_FRAMES,
                elapsed_frames: 0,
                // If Kiln's melee exhaust already hit/blocked on the same tick, delay the
                // first ground burn tick so it doesn't double-hit on frame 17.
                hit_cooldown: if owner.move_hit_state != 0 {
                    THERMAL_VENT_HIT_COOLDOWN_FRAMES
                } else {
                    0
                },
                hitstun_frames: 16,
                blockstun_frames: 12,
                hitstop_frames: 6,
                override_gain_millistocks: 40,
                hitstun_decay_bps: decay,
                spawn_delay_frames: 0,
                kind: ProjectileKind::ThermalVent,
                phase: ProjectilePhase::Active,
                owner_slot: owner_idx as u8,
                facing,
                hit_height: HitHeight::Low,
                hits_remaining: 3,
                flags,
                reserved: 0,
            };
            hazard.recompute_bounds();
            state.projectiles[slot] = hazard;

            state.push_vfx(VfxEvent {
                effect_id: VfxEffectId::MeltdownSteamVent as u16,
                severity: if is_ex { 8_500 } else { 6_500 },
                location: hazard.position,
                mirror,
                reserved: [0; 3],
            });
        }
        ProjectileSpawnKind::ScanlineBeam | ProjectileSpawnKind::ScanlineBeamEx => {
            let is_ex = spawn == ProjectileSpawnKind::ScanlineBeamEx;
            let (slot, id) = alloc_projectile_slot(state);
            let origin_x = owner
                .position
                .x
                .saturating_add(facing_sign.saturating_mul(65_536));
            let (left, right) = match facing {
                FacingDirection::FacingRight => (
                    origin_x.clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED),
                    STAGE_HALF_WIDTH_FIXED,
                ),
                FacingDirection::FacingLeft => (
                    -STAGE_HALF_WIDTH_FIXED,
                    origin_x.clamp(-STAGE_HALF_WIDTH_FIXED, STAGE_HALF_WIDTH_FIXED),
                ),
            };
            let bottom = if is_ex { 72_090 } else { 78_643 };
            let height = if is_ex { 32_768 } else { 19_661 };
            let beam_mid_x = left.saturating_add((right.saturating_sub(left)) / 2);
            let beam_hw = (right.saturating_sub(left)) / 2;
            let active_dur = mv.active_frames.max(SCANLINE_BEAM_ACTIVE_FRAMES);

            let mut flags =
                projectile_flags::PIERCES_PROJECTILES | projectile_flags::DETONATES_TRAPS;
            if is_ex {
                flags |= projectile_flags::IS_EX | projectile_flags::CAUSES_KNOCKDOWN;
            }

            let beam = ProjectileEntity {
                entity_id: id,
                source_move_id: mv.numeric_id,
                position: Vec2Fixed::from_raw(beam_mid_x, bottom),
                velocity: Vec2Fixed::ZERO,
                bounds: BoxBounds {
                    left,
                    top: bottom.saturating_add(height),
                    right,
                    bottom,
                },
                half_width: beam_hw,
                height,
                damage: mv.damage.max(1),
                chip_damage: mv.chip_damage,
                pushback: if is_ex { 10_500 } else { 8_500 },
                remaining_frames: active_dur,
                max_frames: active_dur,
                elapsed_frames: 0,
                hit_cooldown: 0,
                hitstun_frames: hitstun.max(20),
                blockstun_frames: blockstun.max(14),
                hitstop_frames: hitstop,
                override_gain_millistocks: mv.override_gain_millistocks,
                hitstun_decay_bps: decay,
                spawn_delay_frames: 0,
                kind: ProjectileKind::ScanlineBeam,
                phase: ProjectilePhase::Active,
                owner_slot: owner_idx as u8,
                facing,
                hit_height: mv.hit_height,
                hits_remaining: 1,
                flags,
                reserved: 0,
            };
            state.projectiles[slot] = beam;

            state.push_vfx(VfxEvent {
                effect_id: VfxEffectId::BreachImpactArc as u16,
                severity: if is_ex { 9_000 } else { 7_000 },
                location: Vec2Fixed::from_raw(origin_x, bottom),
                mirror,
                reserved: [0; 3],
            });
            state.push_sfx(SfxEvent {
                sound_cue_id: SfxCueId::WhooshHeavy as u16,
                intensity_bps: 8_500,
                location: Vec2Fixed::from_raw(origin_x, bottom),
            });
        }
        ProjectileSpawnKind::SurveyTrap | ProjectileSpawnKind::SurveyTrapEx => {
            let is_ex = spawn == ProjectileSpawnKind::SurveyTrapEx;
            enforce_trap_limit(state, owner_idx as u8);
            let (slot, id) = alloc_projectile_slot(state);
            let deploy_offset = if is_ex {
                SURVEY_TRAP_DEPLOY_OFFSET_X.saturating_add(FIXED_ONE)
            } else {
                SURVEY_TRAP_DEPLOY_OFFSET_X
            };
            let deploy_x = owner
                .position
                .x
                .saturating_add(facing_sign.saturating_mul(deploy_offset))
                .clamp(
                    -STAGE_HALF_WIDTH_FIXED + 32_768,
                    STAGE_HALF_WIDTH_FIXED - 32_768,
                );
            let deploy_pos = Vec2Fixed::from_raw(deploy_x, SURVEY_TRAP_DEPLOY_Y);
            let flags = if is_ex { projectile_flags::IS_EX } else { 0 };

            let mut trap = ProjectileEntity {
                entity_id: id,
                source_move_id: mv.numeric_id,
                position: deploy_pos,
                velocity: Vec2Fixed::ZERO,
                bounds: BoxBounds::ZERO,
                half_width: 26_214,
                height: 32_768,
                damage: if is_ex { 1_050 } else { 850 },
                chip_damage: if is_ex { 180 } else { 140 },
                pushback: 9_000,
                remaining_frames: SURVEY_TRAP_COUNTDOWN_FRAMES,
                max_frames: SURVEY_TRAP_COUNTDOWN_FRAMES,
                elapsed_frames: 0,
                hit_cooldown: 0,
                hitstun_frames: if is_ex { 28 } else { 24 },
                blockstun_frames: if is_ex { 20 } else { 16 },
                hitstop_frames: 12,
                override_gain_millistocks: 120,
                hitstun_decay_bps: 1_600,
                spawn_delay_frames: 0,
                kind: ProjectileKind::SurveyTrap,
                phase: ProjectilePhase::Armed,
                owner_slot: owner_idx as u8,
                facing,
                hit_height: HitHeight::Mid,
                hits_remaining: 1,
                flags,
                reserved: 0,
            };
            trap.recompute_bounds();
            state.projectiles[slot] = trap;

            state.push_vfx(VfxEvent {
                effect_id: VfxEffectId::KineticGuardBarrier as u16,
                severity: 5_000,
                location: deploy_pos,
                mirror,
                reserved: [0; 3],
            });
            state.push_sfx(SfxEvent {
                sound_cue_id: SfxCueId::KineticGuardHum as u16,
                intensity_bps: 6_500,
                location: deploy_pos,
            });
        }
    }
}

/// Trigger detonation of an armed Survey Trap (either on 120f countdown expiry or Scanline Beam hit).
fn detonate_survey_trap(state: &mut GameState, slot: usize, by_laser: bool) {
    let is_ex = state.projectiles[slot].has_flag(projectile_flags::IS_EX);
    let pos = state.projectiles[slot].position;
    let mirror = u8::from(state.projectiles[slot].facing == FacingDirection::FacingLeft);

    let mut blast_hw = if is_ex {
        SURVEY_TRAP_BLAST_HALF_WIDTH.saturating_add(19_661)
    } else {
        SURVEY_TRAP_BLAST_HALF_WIDTH
    };
    if by_laser {
        // Laser detonation expands blast radius by 25%, boosts damage, and causes knockdown.
        blast_hw = blast_hw.saturating_add(blast_hw / 4);
        state.projectiles[slot].flags |=
            projectile_flags::LASER_DETONATED | projectile_flags::CAUSES_KNOCKDOWN;
        state.projectiles[slot].damage = if is_ex { 1_300 } else { 1_100 };
        state.projectiles[slot].chip_damage = if is_ex { 220 } else { 180 };
        state.projectiles[slot].hitstun_frames = 30;
    }

    state.projectiles[slot].phase = ProjectilePhase::Detonating;
    state.projectiles[slot].remaining_frames = SURVEY_TRAP_BLAST_FRAMES;
    state.projectiles[slot].max_frames = SURVEY_TRAP_BLAST_FRAMES;
    state.projectiles[slot].elapsed_frames = 0;
    state.projectiles[slot].half_width = blast_hw;
    state.projectiles[slot].height = SURVEY_TRAP_BLAST_HEIGHT;
    state.projectiles[slot].bounds = BoxBounds {
        left: pos.x.saturating_sub(blast_hw),
        top: SURVEY_TRAP_BLAST_HEIGHT,
        right: pos.x.saturating_add(blast_hw),
        bottom: 0,
    };

    state.push_vfx(VfxEvent {
        effect_id: if by_laser {
            VfxEffectId::OverclockFlash as u16
        } else {
            VfxEffectId::HitSparkHeavy as u16
        },
        severity: if by_laser { 9_500 } else { 8_000 },
        location: pos,
        mirror,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::HitHeavy as u16,
        intensity_bps: if by_laser { 9_500 } else { 8_500 },
        location: pos,
    });
    state.push_camera_impulse(CameraImpulse {
        trauma_bps: if by_laser { 6_000 } else { 4_500 },
        decay_frames: 12,
        direction: Vec2Fixed::from_raw(0, FIXED_ONE / 2),
    });
}

/// Spawn pending move projectiles, advance all active projectiles/hazards/traps,
/// resolve clashes, incinerations, laser-trap detonations, and fighter collisions.
pub fn step_projectiles(
    state: &mut GameState,
    movesets: [&FighterMoveset; MAX_FIGHTERS],
    cleaned_buttons: [u16; MAX_FIGHTERS],
) {
    // Pause all projectile/trap progression during active L1-L3 super freeze.
    if state.super_freeze.remaining_freeze_frames > 0 {
        return;
    }

    // 1. Check fighters reaching their move's projectile/trap spawn frame.
    let mut newly_spawned = [false; MAX_PROJECTILES];
    let mut pre_active = [false; MAX_PROJECTILES];
    for (i, p) in state.projectiles.iter().enumerate() {
        pre_active[i] = p.is_active();
    }

    for (owner_idx, ms) in movesets.iter().enumerate() {
        let f = state.fighters[owner_idx];
        if f.move_spawned_projectile != 0 {
            continue;
        }
        if let Some(mv) = ms.get_move(f.current_move_index).copied()
            && mv.projectile_spawn != ProjectileSpawnKind::None
            && f.action_frame == (mv.startup_frames as u32).saturating_add(1)
        {
            spawn_move_projectile(state, owner_idx, &mv);
            state.fighters[owner_idx].move_spawned_projectile = 1;
        }
    }

    for (i, p) in state.projectiles.iter().enumerate() {
        if p.is_active() && !pre_active[i] {
            newly_spawned[i] = true;
        }
    }

    // 2. Advance existing entities (skip ticking lifetime on entities spawned this exact tick).
    for (i, &was_just_spawned) in newly_spawned.iter().enumerate() {
        if !state.projectiles[i].is_active() || was_just_spawned {
            continue;
        }
        match state.projectiles[i].phase {
            ProjectilePhase::Inactive => {}
            ProjectilePhase::PendingSpawn => {
                if state.projectiles[i].spawn_delay_frames > 0 {
                    state.projectiles[i].spawn_delay_frames -= 1;
                }
                if state.projectiles[i].spawn_delay_frames == 0 {
                    let owner = state.fighters[state.projectiles[i].owner_slot as usize];
                    let sign: i32 = match state.projectiles[i].facing {
                        FacingDirection::FacingRight => 1,
                        FacingDirection::FacingLeft => -1,
                    };
                    state.projectiles[i].position = Vec2Fixed::from_raw(
                        owner.position.x.saturating_add(sign.saturating_mul(65_536)),
                        65_536,
                    );
                    state.projectiles[i].phase = ProjectilePhase::Active;
                    state.projectiles[i].recompute_bounds();
                }
            }
            ProjectilePhase::Active => {
                if state.projectiles[i].hit_cooldown > 0 {
                    state.projectiles[i].hit_cooldown -= 1;
                }
                state.projectiles[i].elapsed_frames =
                    state.projectiles[i].elapsed_frames.saturating_add(1);
                if state.projectiles[i].remaining_frames > 0 {
                    state.projectiles[i].remaining_frames -= 1;
                }
                if state.projectiles[i].remaining_frames == 0
                    || state.projectiles[i].hits_remaining == 0
                {
                    state.projectiles[i] = ProjectileEntity::EMPTY;
                    continue;
                }
                if state.projectiles[i].kind != ProjectileKind::ScanlineBeam {
                    let vx = state.projectiles[i].velocity.x;
                    let vy = state.projectiles[i].velocity.y;
                    state.projectiles[i].position.x =
                        state.projectiles[i].position.x.saturating_add(vx);
                    state.projectiles[i].position.y =
                        state.projectiles[i].position.y.saturating_add(vy);
                    state.projectiles[i].recompute_bounds();

                    if state.projectiles[i].position.x.abs() > STAGE_HALF_WIDTH_FIXED + FIXED_ONE {
                        state.projectiles[i] = ProjectileEntity::EMPTY;
                    }
                }
            }
            ProjectilePhase::Armed => {
                state.projectiles[i].elapsed_frames =
                    state.projectiles[i].elapsed_frames.saturating_add(1);
                if state.projectiles[i].remaining_frames > 0 {
                    state.projectiles[i].remaining_frames -= 1;
                }
                if state.projectiles[i].remaining_frames == 0 {
                    detonate_survey_trap(state, i, false);
                }
            }
            ProjectilePhase::Detonating => {
                state.projectiles[i].elapsed_frames =
                    state.projectiles[i].elapsed_frames.saturating_add(1);
                if state.projectiles[i].remaining_frames > 0 {
                    state.projectiles[i].remaining_frames -= 1;
                }
                if state.projectiles[i].remaining_frames == 0 {
                    state.projectiles[i] = ProjectileEntity::EMPTY;
                }
            }
        }
    }

    // 3. Thermal Vent melee exhaust incinerates overlapping enemy non-beam projectiles.
    for (owner_idx, ms) in movesets.iter().enumerate() {
        let f = state.fighters[owner_idx];
        if f.active_hitbox_count == 0 {
            continue;
        }
        let Some(mv) = ms.get_move(f.current_move_index) else {
            continue;
        };
        if !matches!(
            mv.projectile_spawn,
            ProjectileSpawnKind::ThermalVent | ProjectileSpawnKind::ThermalVentEx
        ) {
            continue;
        }
        for i in 0..MAX_PROJECTILES {
            let p = state.projectiles[i];
            if p.phase != ProjectilePhase::Active
                || p.owner_slot as usize == owner_idx
                || p.has_flag(projectile_flags::DETONATES_TRAPS)
            {
                continue;
            }
            let mut incinerated = false;
            for hb in &f.active_hitboxes[..f.active_hitbox_count as usize] {
                if hb.intersects(&p.bounds) {
                    incinerated = true;
                    break;
                }
            }
            if incinerated {
                let loc = p.position;
                state.projectiles[i] = ProjectileEntity::EMPTY;
                state.push_vfx(VfxEvent {
                    effect_id: VfxEffectId::HitSparkMedium as u16,
                    severity: 6_500,
                    location: loc,
                    mirror: 0,
                    reserved: [0; 3],
                });
                state.push_sfx(SfxEvent {
                    sound_cue_id: SfxCueId::BlockLight as u16,
                    intensity_bps: 6_500,
                    location: loc,
                });
            }
        }
    }

    // 4. Entity-vs-Entity interactions: Scanline Beam -> friendly Survey Trap detonation,
    //    ThermalVent incineration, piercing, and mutual projectile clashes.
    for i in 0..MAX_PROJECTILES {
        if !state.projectiles[i].is_active() {
            continue;
        }
        for j in (i + 1)..MAX_PROJECTILES {
            if !state.projectiles[i].is_active() {
                break;
            }
            if !state.projectiles[j].is_active() {
                continue;
            }

            let pi = state.projectiles[i];
            let pj = state.projectiles[j];

            if !pi.bounds.intersects(&pj.bounds) {
                continue;
            }

            // Friendly Scanline Beam detonates intersecting Armed Survey Trap immediately!
            if pi.owner_slot == pj.owner_slot {
                if pi.phase == ProjectilePhase::Active
                    && pi.has_flag(projectile_flags::DETONATES_TRAPS)
                    && pj.kind == ProjectileKind::SurveyTrap
                    && pj.phase == ProjectilePhase::Armed
                {
                    detonate_survey_trap(state, j, true);
                } else if pj.phase == ProjectilePhase::Active
                    && pj.has_flag(projectile_flags::DETONATES_TRAPS)
                    && pi.kind == ProjectileKind::SurveyTrap
                    && pi.phase == ProjectilePhase::Armed
                {
                    detonate_survey_trap(state, i, true);
                }
                continue;
            }

            // Opposing active projectiles: incineration, piercing, or clash.
            if pi.phase != ProjectilePhase::Active || pj.phase != ProjectilePhase::Active {
                continue;
            }

            let i_incin = pi.has_flag(projectile_flags::INCINERATES_PROJECTILES);
            let j_incin = pj.has_flag(projectile_flags::INCINERATES_PROJECTILES);
            let i_beam = pi.has_flag(projectile_flags::DETONATES_TRAPS);
            let j_beam = pj.has_flag(projectile_flags::DETONATES_TRAPS);
            let i_pierce = pi.has_flag(projectile_flags::PIERCES_PROJECTILES);
            let j_pierce = pj.has_flag(projectile_flags::PIERCES_PROJECTILES);
            let contact = box_overlap_center(&pi.bounds, &pj.bounds);

            if i_incin && !j_beam && !j_incin {
                state.projectiles[j] = ProjectileEntity::EMPTY;
                emit_clash_cues(state, contact);
            } else if j_incin && !i_beam && !i_incin {
                state.projectiles[i] = ProjectileEntity::EMPTY;
                emit_clash_cues(state, contact);
            } else if i_beam || j_beam {
                // Scanline beams pass through non-beam projectiles (destroying non-piercing slugs).
                if i_beam && !j_beam && !j_incin && !j_pierce {
                    state.projectiles[j] = ProjectileEntity::EMPTY;
                    emit_clash_cues(state, contact);
                } else if j_beam && !i_beam && !i_incin && !i_pierce {
                    state.projectiles[i] = ProjectileEntity::EMPTY;
                    emit_clash_cues(state, contact);
                }
            } else if i_pierce && !j_pierce {
                state.projectiles[j] = ProjectileEntity::EMPTY;
                emit_clash_cues(state, contact);
            } else if j_pierce && !i_pierce {
                state.projectiles[i] = ProjectileEntity::EMPTY;
                emit_clash_cues(state, contact);
            } else if pi.kind == ProjectileKind::ArcBolt && pj.kind == ProjectileKind::ArcBolt {
                // Equal-priority projectiles mutually clash and cancel out.
                state.projectiles[i] = ProjectileEntity::EMPTY;
                state.projectiles[j] = ProjectileEntity::EMPTY;
                emit_clash_cues(state, contact);
            }
        }
    }

    // 5. Projectile-vs-Fighter collision resolution.
    for i in 0..MAX_PROJECTILES {
        let p = state.projectiles[i];
        if !p.is_damaging() || p.hit_cooldown > 0 {
            continue;
        }
        let atk_idx = (p.owner_slot as usize).min(MAX_FIGHTERS - 1);
        let def_idx = 1 - atk_idx;

        if let Some(contact) = detect_projectile_hit(state, movesets, &p, def_idx) {
            apply_projectile_connection(
                state,
                i,
                atk_idx,
                def_idx,
                contact,
                cleaned_buttons[def_idx],
            );
        }
    }
}

fn emit_clash_cues(state: &mut GameState, contact: Vec2Fixed) {
    state.push_vfx(VfxEvent {
        effect_id: VfxEffectId::BlockSpark as u16,
        severity: 6_000,
        location: contact,
        mirror: 0,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: SfxCueId::BlockLight as u16,
        intensity_bps: 6_500,
        location: contact,
    });
}

fn detect_projectile_hit(
    state: &GameState,
    movesets: [&FighterMoveset; MAX_FIGHTERS],
    p: &ProjectileEntity,
    def_idx: usize,
) -> Option<Vec2Fixed> {
    let def = &state.fighters[def_idx];
    if def.active_hurtbox_count == 0 {
        return None;
    }
    if p.has_flag(projectile_flags::GROUND_ONLY) && def.position.y > 0 {
        return None;
    }
    if let Some(def_mv) = movesets[def_idx].get_move(def.current_move_index)
        && (def_mv.has_invuln(def.action_frame, InvulnKind::Full)
            || def_mv.has_invuln(def.action_frame, InvulnKind::Projectile))
    {
        return None;
    }

    let hurt_count = def.active_hurtbox_count as usize;
    for ui in 0..hurt_count {
        let ubox = def.active_hurtboxes[ui];
        if p.bounds.intersects(&ubox) {
            return Some(box_overlap_center(&p.bounds, &ubox));
        }
    }
    None
}

fn apply_projectile_connection(
    state: &mut GameState,
    proj_idx: usize,
    atk_idx: usize,
    def_idx: usize,
    contact: Vec2Fixed,
    def_buttons: u16,
) {
    let p = state.projectiles[proj_idx];
    let mirror = u8::from(p.facing == FacingDirection::FacingLeft);

    // Consume 1 hit from the projectile; ThermalVent sets burn cooldown, ArcBolt despawns when spent.
    state.projectiles[proj_idx].hits_remaining =
        state.projectiles[proj_idx].hits_remaining.saturating_sub(1);
    if p.kind == ProjectileKind::ThermalVent {
        state.projectiles[proj_idx].hit_cooldown = THERMAL_VENT_HIT_COOLDOWN_FRAMES;
    } else if state.projectiles[proj_idx].hits_remaining == 0 && p.kind == ProjectileKind::ArcBolt {
        state.projectiles[proj_idx] = ProjectileEntity::EMPTY;
    }

    // 1. Perfect Deflect (2-frame active window on Kinetic Guard startup)
    if state.fighters[def_idx].action_id == universal_action::KINETIC_GUARD
        && state.fighters[def_idx].action_frame <= PERFECT_DEFLECT_WINDOW_FRAMES
        && p.hit_height != HitHeight::Unblockable
    {
        state.fighters[def_idx].action_id = universal_action::PERFECT_DEFLECT;
        state.fighters[def_idx].action_frame = 1;
        state.fighters[def_idx].stun_remaining = 0;
        state.fighters[def_idx].overclock_millicells = state.fighters[def_idx]
            .overclock_millicells
            .saturating_add(PERFECT_DEFLECT_RESTORE_MILLICELLS)
            .min(OVERCLOCK_MAX_MILLICELLS);
        add_override(&mut state.fighters[def_idx], 250);
        state.fighters[def_idx].hitstop_remaining = PERFECT_DEFLECT_FREEZE_FRAMES;
        state.fighters[atk_idx].hitstop_remaining = state.fighters[atk_idx]
            .hitstop_remaining
            .max(PERFECT_DEFLECT_FREEZE_FRAMES);

        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::PerfectDeflectBurst as u16,
            severity: 10_000,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::PerfectDeflectClang as u16,
            intensity_bps: 10_000,
            location: contact,
        });
        return;
    }

    // 2. Armor absorption
    if state.fighters[def_idx].armor_remaining > 0 {
        state.fighters[def_idx].armor_remaining -= 1;
        let armor_dmg = (p.damage / 2).max(1);
        if state.fighters[def_idx].hp > 1 {
            state.fighters[def_idx].hp = (state.fighters[def_idx].hp - armor_dmg).max(1);
        }
        state.fighters[def_idx].hitstop_remaining = p.hitstop_frames.clamp(4, 10);
        state.push_vfx(VfxEvent {
            effect_id: VfxEffectId::BlockSpark as u16,
            severity: 6_500,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::BlockHeavy as u16,
            intensity_bps: 7_500,
            location: contact,
        });
        return;
    }

    // 3. Guard / Kinetic Guard resolution
    let is_kinetic_guard = state.fighters[def_idx].action_id == universal_action::KINETIC_GUARD;
    let holding_back = is_holding_back(def_buttons, state.fighters[def_idx].facing);
    let crouching_guard = (def_buttons & input_bits::DOWN) != 0;

    let def_can_guard_state = is_kinetic_guard
        || (state.fighters[def_idx].position.y <= 0
            && holding_back
            && (state.fighters[def_idx].is_actionable_grounded()
                || state.fighters[def_idx].action_id == universal_action::BLOCK_HIGH
                || state.fighters[def_idx].action_id == universal_action::BLOCK_LOW));

    let guard_matches_height = if p.hit_height == HitHeight::Unblockable {
        false
    } else if is_kinetic_guard {
        true
    } else if p.hit_height == HitHeight::Low {
        crouching_guard
    } else {
        true
    };

    if def_can_guard_state && guard_matches_height {
        let meltdown_bonus: u16 = if state.fighters[def_idx].in_meltdown != 0 {
            4
        } else {
            0
        };
        let blockstun = p.blockstun_frames.saturating_add(meltdown_bonus).max(1);
        state.fighters[def_idx].hitstop_remaining = p.hitstop_frames;

        if is_kinetic_guard {
            state.fighters[def_idx].overclock_millicells = state.fighters[def_idx]
                .overclock_millicells
                .saturating_add(500)
                .min(OVERCLOCK_MAX_MILLICELLS);
            state.fighters[def_idx].stun_remaining = blockstun;
        } else {
            state.fighters[def_idx].action_id = if crouching_guard {
                universal_action::BLOCK_LOW
            } else {
                universal_action::BLOCK_HIGH
            };
            state.fighters[def_idx].action_frame = 1;
            state.fighters[def_idx].stun_remaining = blockstun;
            state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;

            // Thermal Meltdown chip damage on guarded special projectiles/traps.
            if state.fighters[def_idx].in_meltdown != 0 {
                let chip = if p.chip_damage > 0 {
                    p.chip_damage
                } else {
                    (p.damage / 8).max(50)
                };
                state.fighters[def_idx].hp = (state.fighters[def_idx].hp - chip).max(0);
                if state.fighters[def_idx].hp == 0 {
                    state.fighters[def_idx].action_id = sim_action::KO;
                    state.fighters[def_idx].stun_remaining = 120;
                    state.push_sfx(SfxEvent {
                        sound_cue_id: SfxCueId::RoundAnnounce as u16,
                        intensity_bps: 10_000,
                        location: contact,
                    });
                }
            }
        }

        let mut push_mag = p.pushback;
        if is_kinetic_guard {
            push_mag = scale_bps_i32(push_mag, 7_000);
        }
        state.fighters[def_idx].pushback_vx = pushback_dir(p.facing, push_mag);

        add_override(
            &mut state.fighters[atk_idx],
            p.override_gain_millistocks / 2,
        );
        add_override(&mut state.fighters[def_idx], 30);

        state.push_vfx(VfxEvent {
            effect_id: if is_kinetic_guard {
                VfxEffectId::KineticGuardBarrier as u16
            } else {
                VfxEffectId::BlockSpark as u16
            },
            severity: 5_500,
            location: contact,
            mirror,
            reserved: [0; 3],
        });
        state.push_sfx(SfxEvent {
            sound_cue_id: if p.damage >= 700 {
                SfxCueId::BlockHeavy as u16
            } else {
                SfxCueId::BlockLight as u16
            },
            intensity_bps: 7_000,
            location: contact,
        });
        return;
    }

    // 4. Clean Projectile / Hazard / Scanline / Trap Hit
    let counter_hit = state.fighters[def_idx].is_attacking();
    state.fighters[atk_idx].last_hit_was_counter = u8::from(counter_hit);

    let in_combo = matches!(
        state.fighters[def_idx].action_id,
        universal_action::HITSTUN | universal_action::SYSTEM_LOCKOUT
    );
    if in_combo {
        state.fighters[def_idx].combo_hits_taken =
            state.fighters[def_idx].combo_hits_taken.saturating_add(1);
        state.fighters[atk_idx].combo_count = state.fighters[atk_idx].combo_count.saturating_add(1);
    } else {
        state.fighters[def_idx].combo_hits_taken = 1;
        state.fighters[atk_idx].combo_count = 1;
    }

    let step_idx = state.fighters[def_idx].combo_hits_taken.saturating_sub(1);
    let mut scale_bps = 10_000u16
        .saturating_sub(step_idx.saturating_mul(1_000))
        .max(3_000);
    if counter_hit && step_idx == 0 {
        scale_bps = 12_000;
    }
    let final_damage = scale_bps_i32(p.damage, scale_bps).max(1);
    state.fighters[def_idx].hp = (state.fighters[def_idx].hp - final_damage).max(0);

    // Anti-infinite hitstun decay.
    let ch_bonus = if counter_hit { 2 } else { 0 };
    let raw_hitstun = i32::from(p.hitstun_frames) + ch_bonus;
    let decay_bps = p.hitstun_decay_bps.clamp(1_200, 10_000);
    let total_decay = (u32::from(step_idx).saturating_mul(u32::from(decay_bps))).min(7_500) as u16;
    let hitstun = scale_bps_i32(raw_hitstun, 10_000 - total_decay).max(2) as u16;

    state.fighters[def_idx].current_move_index = NO_MOVE_INDEX;
    state.fighters[def_idx].armor_remaining = 0;
    state.fighters[def_idx].prejump_frames = 0;
    state.fighters[def_idx].landing_frames = 0;
    state.fighters[def_idx].dash_timer = 0;
    state.fighters[def_idx].surge_dash_buff = 0;
    state.fighters[def_idx].air_special_used = 0;
    state.fighters[def_idx].velocity.x = 0;
    state.fighters[def_idx].velocity.y = state.fighters[def_idx].velocity.y.min(0);
    state.fighters[def_idx].action_frame = 1;

    if state.fighters[def_idx].hp == 0 {
        state.fighters[def_idx].action_id = sim_action::KO;
        state.fighters[def_idx].stun_remaining = 120;
        state.push_sfx(SfxEvent {
            sound_cue_id: SfxCueId::RoundAnnounce as u16,
            intensity_bps: 10_000,
            location: contact,
        });
    } else if p.has_flag(projectile_flags::CAUSES_KNOCKDOWN) {
        state.fighters[def_idx].action_id = universal_action::KNOCKDOWN;
        state.fighters[def_idx].stun_remaining = hitstun.max(26);
        state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
    } else {
        state.fighters[def_idx].action_id = universal_action::HITSTUN;
        state.fighters[def_idx].stun_remaining = hitstun;
        state.fighters[def_idx].throw_invuln_frames = THROW_INVULN_GRACE_FRAMES;
    }

    state.fighters[def_idx].hitstop_remaining = p.hitstop_frames;
    state.fighters[def_idx].pushback_vx = pushback_dir(p.facing, p.pushback);

    add_override(&mut state.fighters[atk_idx], p.override_gain_millistocks);
    add_override(&mut state.fighters[def_idx], (final_damage / 12) as u16);

    let vfx_id = if final_damage >= 850 || counter_hit {
        VfxEffectId::HitSparkHeavy
    } else if final_damage >= 500 {
        VfxEffectId::HitSparkMedium
    } else {
        VfxEffectId::HitSparkLight
    };
    state.push_vfx(VfxEvent {
        effect_id: vfx_id as u16,
        severity: 7_500,
        location: contact,
        mirror,
        reserved: [0; 3],
    });
    state.push_sfx(SfxEvent {
        sound_cue_id: if counter_hit {
            SfxCueId::CounterHit as u16
        } else if final_damage >= 850 {
            SfxCueId::HitHeavy as u16
        } else {
            SfxCueId::HitMedium as u16
        },
        intensity_bps: 8_500,
        location: contact,
    });
    if final_damage >= 600 || counter_hit {
        state.push_camera_impulse(CameraImpulse {
            trauma_bps: if final_damage >= 900 { 5_000 } else { 3_000 },
            decay_frames: p.hitstop_frames.max(8),
            direction: Vec2Fixed::from_raw(pushback_dir(p.facing, FIXED_ONE), 0),
        });
    }
}
