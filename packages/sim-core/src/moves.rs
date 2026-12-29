//! Zero-allocation fighter move definitions, built-in roster, and `fighter.yaml` parser.
//!
//! All structures in this module are fixed-capacity `#![no_std]` POD types so
//! fighter definitions can be parsed once at startup and referenced during the
//! 60 FPS tick loop with strictly zero heap allocations.

use penance_contracts::{
    BoxBounds, FacingDirection, MAX_ACTIVE_HITBOXES, MAX_ACTIVE_HURTBOXES, SfxCueId, Vec2Fixed,
};

/// Maximum number of moves supported in a single `FighterMoveset`.
pub const MAX_FIGHTER_MOVES: usize = 64;

/// Maximum keyframes stored per box channel on a single move.
pub const MAX_BOX_KEYFRAMES: usize = 8;

/// Maximum invulnerability windows per move.
pub const MAX_INVULN_WINDOWS: usize = 4;

/// Maximum cancel windows per move.
pub const MAX_CANCEL_WINDOWS: usize = 4;

/// Maximum target move indices per cancel window.
pub const MAX_CANCEL_TARGETS: usize = 24;

/// Sentinel indicating no active move index.
pub const NO_MOVE_INDEX: u8 = u8::MAX;

/// Projectile, ground hazard, scanline, or trap spawned when a move becomes active.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ProjectileSpawnKind {
    /// Normal melee/throw move (spawns no separate entity).
    #[default]
    None = 0,
    /// Vex-09 standard Arc Bolt (`236_P`).
    ArcBolt = 1,
    /// Vex-09 Overclock EX Arc Bolt (`236_2P`, 2 consecutive piercing bolts).
    ArcBoltEx = 2,
    /// Kiln-4 Slag Belch (`236_P`, 45f molten ground fire hazard + projectile incineration).
    SlagFire = 3,
    /// Kiln-4 Overclock EX Slag Belch (`236_2P`, wide 45f ground fire hazard).
    SlagFireEx = 4,
    /// Archivist Kane Tithe Laser (`236_P`, instant full-screen scanline + trap detonation).
    TitheLaser = 5,
    /// Archivist Kane Overclock EX Tithe Laser (`236_2P`, enhanced full-screen scanline).
    TitheLaserEx = 6,
    /// Archivist Kane Servo Trap (`214_P`, 120f countdown / laser-detonated floating drone).
    ServoTrap = 7,
    /// Archivist Kane Overclock EX Servo Trap (`214_2P`, enhanced floating drone).
    ServoTrapEx = 8,
}

/// Momentum & gravity rule applied while executing an airborne move.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum AirMoveBehavior {
    /// Standard jump arc momentum + normal gravity (air normals & default air moves).
    #[default]
    StandardArc = 0,
    /// 45-degree descending dive-cutter (Sister Null Synapse Shredder `AIR_214_P`).
    DiveDescent = 1,
    /// Halts aerial momentum during startup & active frames, falls during recovery (Archivist Kane Condemnation `AIR_236_K`).
    MomentumHalt = 2,
}

/// Category of a combat move matching `contracts/schemas/move_definition.json`.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum MoveCategory {
    /// Standard 6-button normal attack.
    #[default]
    Normal = 0,
    /// Directional command normal.
    CommandNormal = 1,
    /// Universal system macro (Breach Impact, etc.).
    UniversalMacro = 2,
    /// Motion special attack.
    Special = 3,
    /// Overclock EX special attack (costs 2000 milli-cells).
    OverclockSpecial = 4,
    /// Normal or command throw.
    Throw = 5,
    /// Level 1 Penance Super (1000 milli-stocks).
    SuperL1 = 6,
    /// Level 2 Penance Super (2000 milli-stocks).
    SuperL2 = 7,
    /// Level 3 Penance Super (3000 milli-stocks).
    SuperL3 = 8,
}

/// Canonical move input motion matching `contracts/schemas/move_definition.json`.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum InputMotion {
    /// Non-motion / scripted action.
    #[default]
    None = 0,
    /// Standing Light Punch (`5LP`).
    StandLP = 1,
    /// Standing Medium Punch (`5MP`).
    StandMP = 2,
    /// Standing Heavy Punch (`5HP`).
    StandHP = 3,
    /// Standing Light Kick (`5LK`).
    StandLK = 4,
    /// Standing Medium Kick (`5MK`).
    StandMK = 5,
    /// Standing Heavy Kick (`5HK`).
    StandHK = 6,
    /// Crouching Light Punch (`2LP`).
    CrouchLP = 7,
    /// Crouching Medium Punch (`2MP`).
    CrouchMP = 8,
    /// Crouching Heavy Punch (`2HP`).
    CrouchHP = 9,
    /// Crouching Light Kick (`2LK`).
    CrouchLK = 10,
    /// Crouching Medium Kick (`2MK`).
    CrouchMK = 11,
    /// Crouching Heavy Kick (`2HK`).
    CrouchHK = 12,
    /// Jumping Light Punch (`j.LP`).
    JumpLP = 13,
    /// Jumping Medium Punch (`j.MP`).
    JumpMP = 14,
    /// Jumping Heavy Punch (`j.HP`).
    JumpHP = 15,
    /// Jumping Light Kick (`j.LK`).
    JumpLK = 16,
    /// Jumping Medium Kick (`j.MK`).
    JumpMK = 17,
    /// Jumping Heavy Kick (`j.HK`).
    JumpHK = 18,
    /// Universal Throw (`LP + LK`).
    Throw = 19,
    /// Kinetic Guard (`MP + MK`).
    KineticGuard = 20,
    /// Perfect Deflect (`MP + MK` 2f).
    PerfectDeflect = 21,
    /// Raw Surge Dash.
    SurgeDashRaw = 22,
    /// Cancel Surge Dash.
    SurgeDashCancel = 23,
    /// Breach Impact (`HP + HK`).
    BreachImpact = 24,
    /// Quarter-circle forward + Punch (`236P`).
    QcfP = 25,
    /// Quarter-circle forward + Kick (`236K`).
    QcfK = 26,
    /// EX Quarter-circle forward + 2P (`236_2P`).
    Qcf2P = 27,
    /// EX Quarter-circle forward + 2K (`236_2K`).
    Qcf2K = 28,
    /// Dragon Punch + Punch (`623P`).
    DpP = 29,
    /// Dragon Punch + Kick (`623K`).
    DpK = 30,
    /// EX Dragon Punch + 2P (`623_2P`).
    Dp2P = 31,
    /// EX Dragon Punch + 2K (`623_2K`).
    Dp2K = 32,
    /// Quarter-circle back + Punch (`214P`).
    QcbP = 33,
    /// Quarter-circle back + Kick (`214K`).
    QcbK = 34,
    /// EX Quarter-circle back + 2P (`214_2P`).
    Qcb2P = 35,
    /// EX Quarter-circle back + 2K (`214_2K`).
    Qcb2K = 36,
    /// 360 Command Grab + Punch (`360P`).
    SpdP = 37,
    /// EX 360 Command Grab + 2P (`360_2P`).
    Spd2P = 38,
    /// Air 214P.
    AirQcbP = 39,
    /// Air EX 214_2P.
    AirQcb2P = 40,
    /// Air 236K.
    AirQcfK = 41,
    /// Air EX 236_2K.
    AirQcf2K = 42,
    /// Double QCF + Punch (`236236P`).
    DoubleQcfP = 43,
    /// Double QCF + Kick (`236236K`).
    DoubleQcfK = 44,
    /// Double QCB + Punch (`214214P`).
    DoubleQcbP = 45,
    /// Double QCB + Kick (`214214K`).
    DoubleQcbK = 46,
}

impl InputMotion {
    /// Returns `true` if this input motion is an aerial move.
    #[inline]
    pub const fn is_air(self) -> bool {
        matches!(
            self,
            Self::JumpLP
                | Self::JumpMP
                | Self::JumpHP
                | Self::JumpLK
                | Self::JumpMK
                | Self::JumpHK
                | Self::AirQcbP
                | Self::AirQcb2P
                | Self::AirQcfK
                | Self::AirQcf2K
        )
    }

    /// Returns `true` if this motion is a jumping normal (acts as overhead against crouching guard).
    #[inline]
    pub const fn is_jump_normal(self) -> bool {
        matches!(
            self,
            Self::JumpLP | Self::JumpMP | Self::JumpHP | Self::JumpLK | Self::JumpMK | Self::JumpHK
        )
    }
}

/// Attack guard height matching `contracts/schemas/move_definition.json`.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum HitHeight {
    /// Standing high (or overhead when paired with air/command normal).
    High = 0,
    /// Mid strike (blocked standing or crouching).
    #[default]
    Mid = 1,
    /// Low strike (must be blocked crouching or via Kinetic Guard).
    Low = 2,
    /// Unblockable throw.
    Throw = 3,
    /// Unblockable strike.
    Unblockable = 4,
    /// Non-hitting utility action.
    None = 5,
}

/// Invulnerability class for a move frame window.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum InvulnKind {
    /// No invulnerability.
    #[default]
    None = 0,
    /// Full strike, projectile, and throw invulnerability.
    Full = 1,
    /// Strike invulnerability.
    Strike = 2,
    /// Projectile invulnerability.
    Projectile = 3,
    /// Throw invulnerability.
    Throw = 4,
    /// Anti-air invulnerability (beats airborne attackers).
    AntiAir = 5,
}

/// Frame window during which a fighter has invulnerability.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct InvulnWindow {
    /// First active invulnerable frame (1-based).
    pub start_frame: u16,
    /// Last active invulnerable frame (1-based, inclusive).
    pub end_frame: u16,
    /// Kind of invulnerability.
    pub kind: InvulnKind,
}

/// Cancel window allowing a move to transition into listed target move indices.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct CancelWindow {
    /// First frame of cancel window (1-based).
    pub start_frame: u16,
    /// Last frame of cancel window (1-based, inclusive).
    pub end_frame: u16,
    /// Allow cancel when move connected on hit.
    pub on_hit: bool,
    /// Allow cancel when move was blocked.
    pub on_block: bool,
    /// Allow cancel on whiff.
    pub on_whiff: bool,
    /// Valid entries in `target_move_indices`.
    pub target_count: u8,
    /// Target indices within `FighterMoveset::moves`.
    pub target_move_indices: [u8; MAX_CANCEL_TARGETS],
}

/// Local fighter-relative 2D box in Q16.16 fixed-point coordinates.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Box2DLocal {
    /// Horizontal offset from fighter anchor (`+X` is forward when facing right).
    pub offset_x: i32,
    /// Vertical offset from fighter anchor (`+Y` is upward).
    pub offset_y: i32,
    /// Width in Q16.16.
    pub width: i32,
    /// Height in Q16.16.
    pub height: i32,
    /// Only hits airborne targets.
    pub air_only: bool,
    /// Only hits grounded targets.
    pub ground_only: bool,
}

impl Box2DLocal {
    /// Empty zero box.
    pub const ZERO: Self = Self {
        offset_x: 0,
        offset_y: 0,
        width: 0,
        height: 0,
        air_only: false,
        ground_only: false,
    };

    /// Construct a standard box that hits both grounded and airborne targets.
    pub const fn new(offset_x: i32, offset_y: i32, width: i32, height: i32) -> Self {
        Self {
            offset_x,
            offset_y,
            width,
            height,
            air_only: false,
            ground_only: false,
        }
    }

    /// Construct a ground-only box (mandatory for throws).
    pub const fn ground_only(offset_x: i32, offset_y: i32, width: i32, height: i32) -> Self {
        Self {
            offset_x,
            offset_y,
            width,
            height,
            air_only: false,
            ground_only: true,
        }
    }

    /// Transform this local box into world-space Q16.16 `BoxBounds` for the given anchor and facing.
    #[inline]
    pub const fn to_world(&self, pos: Vec2Fixed, facing: FacingDirection) -> BoxBounds {
        let bottom = pos.y.saturating_add(self.offset_y);
        let top = bottom.saturating_add(self.height);
        match facing {
            FacingDirection::FacingRight => {
                let left = pos.x.saturating_add(self.offset_x);
                let right = left.saturating_add(self.width);
                BoxBounds {
                    left,
                    top,
                    right,
                    bottom,
                }
            }
            FacingDirection::FacingLeft => {
                let right = pos.x.saturating_sub(self.offset_x);
                let left = right.saturating_sub(self.width);
                BoxBounds {
                    left,
                    top,
                    right,
                    bottom,
                }
            }
        }
    }
}

/// Keyframe specifying up to 4 active boxes starting at `frame` (1-based).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct BoxKeyframe {
    /// 1-based move frame when this box set becomes active.
    pub frame: u16,
    /// Number of valid entries in `boxes` (`0..=4`).
    pub box_count: u8,
    /// Fixed-capacity local boxes.
    pub boxes: [Box2DLocal; MAX_ACTIVE_HITBOXES],
}

impl BoxKeyframe {
    /// Empty keyframe.
    pub const EMPTY: Self = Self {
        frame: 0,
        box_count: 0,
        boxes: [Box2DLocal::ZERO; MAX_ACTIVE_HITBOXES],
    };

    /// Single-box keyframe helper.
    pub const fn single(frame: u16, b: Box2DLocal) -> Self {
        Self {
            frame,
            box_count: 1,
            boxes: [b, Box2DLocal::ZERO, Box2DLocal::ZERO, Box2DLocal::ZERO],
        }
    }
}

/// Complete deterministic definition of a single move (zero heap allocations).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MoveDef {
    /// Stable numeric action ID (`>= 1000` for fighter moves, or universal action ID).
    pub numeric_id: u32,
    /// Move category.
    pub category: MoveCategory,
    /// Input motion trigger.
    pub input_motion: InputMotion,
    /// Guard height requirement.
    pub hit_height: HitHeight,
    /// Startup frames before first active frame.
    pub startup_frames: u16,
    /// Active hitbox frames.
    pub active_frames: u16,
    /// Recovery frames after last active frame.
    pub recovery_frames: u16,
    /// Total duration (`startup + active + recovery`).
    pub total_frames: u16,
    /// Hit-stop freeze frames on hit.
    pub hitstop_frames: u16,
    /// Block-stop freeze frames on guard.
    pub blockstop_frames: u16,
    /// Signed frame advantage on clean hit.
    pub on_hit_adv: i16,
    /// Signed frame advantage on guard.
    pub on_block_adv: i16,
    /// Base damage in health points.
    pub damage: i32,
    /// Chip damage dealt when defender is in Thermal Meltdown.
    pub chip_damage: i32,
    /// Combo hitstun decay in basis points per step (`>= 1200`).
    pub hitstun_decay_bps: u16,
    /// Overclock cost in milli-cells (`0..=6000`).
    pub overclock_cost_millicells: u16,
    /// Overclock gain on connect in milli-cells.
    pub overclock_gain_millicells: u16,
    /// Penance super cost in milli-stocks (`0..=3000`).
    pub penance_cost_millistocks: u16,
    /// Penance super gain on connect in milli-stocks.
    pub penance_gain_millistocks: u16,
    /// Hits of armor absorbed during startup/active frames (`0..=4`).
    pub armor_hits: u8,
    /// Forward momentum per tick during active frames (Q16.16).
    pub forward_velocity: i32,
    /// True if move causes a grounded knockdown on hit.
    pub causes_knockdown: bool,
    /// True if active frames slip through opponent pushboxes (Sister Null Phase Drift).
    pub phase_through_pushbox: bool,
    /// Projectile, hazard, scanline, or trap spawned when this move enters active frames.
    pub projectile_spawn: ProjectileSpawnKind,
    /// Momentum & gravity rule when executed airborne.
    pub air_behavior: AirMoveBehavior,
    /// SFX cue emitted on connect.
    pub sfx_cue: SfxCueId,
    /// Valid entries in `invuln_windows`.
    pub invuln_count: u8,
    /// Invulnerability frame windows.
    pub invuln_windows: [InvulnWindow; MAX_INVULN_WINDOWS],
    /// Valid entries in `cancel_windows`.
    pub cancel_count: u8,
    /// Cancel windows.
    pub cancel_windows: [CancelWindow; MAX_CANCEL_WINDOWS],
    /// Valid entries in `hitbox_keyframes`.
    pub hitbox_kf_count: u8,
    /// Hitbox keyframes.
    pub hitbox_keyframes: [BoxKeyframe; MAX_BOX_KEYFRAMES],
    /// Valid entries in `hurtbox_keyframes`.
    pub hurtbox_kf_count: u8,
    /// Hurtbox keyframes.
    pub hurtbox_keyframes: [BoxKeyframe; MAX_BOX_KEYFRAMES],
    /// Valid entries in `pushbox_keyframes`.
    pub pushbox_kf_count: u8,
    /// Pushbox keyframes.
    pub pushbox_keyframes: [BoxKeyframe; MAX_BOX_KEYFRAMES],
}

impl Default for MoveDef {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl MoveDef {
    /// Blank default move slot.
    pub const EMPTY: Self = Self {
        numeric_id: 0,
        category: MoveCategory::Normal,
        input_motion: InputMotion::None,
        hit_height: HitHeight::Mid,
        startup_frames: 4,
        active_frames: 3,
        recovery_frames: 7,
        total_frames: 14,
        hitstop_frames: 8,
        blockstop_frames: 8,
        on_hit_adv: 2,
        on_block_adv: -2,
        damage: 300,
        chip_damage: 0,
        hitstun_decay_bps: 1_500,
        overclock_cost_millicells: 0,
        overclock_gain_millicells: 0,
        penance_cost_millistocks: 0,
        penance_gain_millistocks: 60,
        armor_hits: 0,
        forward_velocity: 0,
        causes_knockdown: false,
        phase_through_pushbox: false,
        projectile_spawn: ProjectileSpawnKind::None,
        air_behavior: AirMoveBehavior::StandardArc,
        sfx_cue: SfxCueId::HitLight,
        invuln_count: 0,
        invuln_windows: [InvulnWindow {
            start_frame: 0,
            end_frame: 0,
            kind: InvulnKind::None,
        }; MAX_INVULN_WINDOWS],
        cancel_count: 0,
        cancel_windows: [CancelWindow {
            start_frame: 0,
            end_frame: 0,
            on_hit: true,
            on_block: true,
            on_whiff: false,
            target_count: 0,
            target_move_indices: [NO_MOVE_INDEX; MAX_CANCEL_TARGETS],
        }; MAX_CANCEL_WINDOWS],
        hitbox_kf_count: 0,
        hitbox_keyframes: [BoxKeyframe::EMPTY; MAX_BOX_KEYFRAMES],
        hurtbox_kf_count: 0,
        hurtbox_keyframes: [BoxKeyframe::EMPTY; MAX_BOX_KEYFRAMES],
        pushbox_kf_count: 0,
        pushbox_keyframes: [BoxKeyframe::EMPTY; MAX_BOX_KEYFRAMES],
    };

    /// Returns `true` if `action_frame` (1-based) is within the active hit window.
    #[inline]
    pub const fn is_active_frame(&self, action_frame: u32) -> bool {
        if self.active_frames == 0 {
            return false;
        }
        let start = self.startup_frames as u32 + 1;
        let end = start + self.active_frames as u32 - 1;
        action_frame >= start && action_frame <= end
    }

    /// Returns `true` if the move has the specified invulnerability on `action_frame`.
    #[inline]
    pub fn has_invuln(&self, action_frame: u32, check: InvulnKind) -> bool {
        let mut i = 0;
        while i < self.invuln_count as usize && i < MAX_INVULN_WINDOWS {
            let w = self.invuln_windows[i];
            if action_frame >= w.start_frame as u32
                && action_frame <= w.end_frame as u32
                && (w.kind == InvulnKind::Full || w.kind == check)
            {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Returns `true` if this move is an overhead (beats crouching guard).
    #[inline]
    pub const fn is_overhead(&self) -> bool {
        self.input_motion.is_jump_normal()
            || (matches!(
                self.category,
                MoveCategory::CommandNormal
                    | MoveCategory::Special
                    | MoveCategory::OverclockSpecial
            ) && matches!(self.hit_height, HitHeight::High))
    }

    /// Returns `true` if this move is an air special (subject to once-per-jump & min-height rules).
    #[inline]
    pub const fn is_air_special(&self) -> bool {
        self.input_motion.is_air()
            && matches!(
                self.category,
                MoveCategory::Special | MoveCategory::OverclockSpecial
            )
    }

    /// Returns `true` if this move delivers its attack strictly via a spawned projectile,
    /// scanline, or trap entity (suppressing duplicate melee hitbox hits).
    #[inline]
    pub const fn is_projectile_only_attack(&self) -> bool {
        matches!(
            self.projectile_spawn,
            ProjectileSpawnKind::ArcBolt
                | ProjectileSpawnKind::ArcBoltEx
                | ProjectileSpawnKind::TitheLaser
                | ProjectileSpawnKind::TitheLaserEx
                | ProjectileSpawnKind::ServoTrap
                | ProjectileSpawnKind::ServoTrapEx
        )
    }

    /// Returns `true` if this move is a command throw (untechable).
    #[inline]
    pub const fn is_command_throw(&self) -> bool {
        matches!(self.category, MoveCategory::Throw)
            && !matches!(self.input_motion, InputMotion::Throw)
    }

    /// Resolve active hitboxes at `action_frame` into `out`, returning count (`0..=4`).
    pub fn sample_hitboxes(
        &self,
        action_frame: u32,
        pos: Vec2Fixed,
        facing: FacingDirection,
        out: &mut [BoxBounds; MAX_ACTIVE_HITBOXES],
        out_local: &mut [Box2DLocal; MAX_ACTIVE_HITBOXES],
    ) -> u8 {
        if !self.is_active_frame(action_frame) {
            return 0;
        }
        let kf = latest_keyframe(&self.hitbox_keyframes, self.hitbox_kf_count, action_frame);
        let Some(kf) = kf else {
            return 0;
        };
        let count = (kf.box_count as usize).min(MAX_ACTIVE_HITBOXES);
        let mut i = 0;
        while i < count {
            out_local[i] = kf.boxes[i];
            out[i] = kf.boxes[i].to_world(pos, facing);
            i += 1;
        }
        count as u8
    }

    /// Resolve active hurtboxes at `action_frame` into `out`, returning `Some(count)` if
    /// explicit keyframes were defined for this move (or `None` to fall back to default hurtbox).
    pub fn sample_hurtboxes(
        &self,
        action_frame: u32,
        pos: Vec2Fixed,
        facing: FacingDirection,
        out: &mut [BoxBounds; MAX_ACTIVE_HURTBOXES],
    ) -> Option<u8> {
        if self.has_invuln(action_frame, InvulnKind::Full) {
            return Some(0);
        }
        if self.hurtbox_kf_count == 0 {
            return None;
        }
        let kf = latest_keyframe(&self.hurtbox_keyframes, self.hurtbox_kf_count, action_frame)?;
        let count = (kf.box_count as usize).min(MAX_ACTIVE_HURTBOXES);
        let mut i = 0;
        while i < count {
            out[i] = kf.boxes[i].to_world(pos, facing);
            i += 1;
        }
        Some(count as u8)
    }

    /// Resolve active pushbox at `action_frame`, or `None` to fall back to fighter default pushbox.
    pub fn sample_pushbox(
        &self,
        action_frame: u32,
        pos: Vec2Fixed,
        facing: FacingDirection,
    ) -> Option<BoxBounds> {
        let kf = latest_keyframe(&self.pushbox_keyframes, self.pushbox_kf_count, action_frame)?;
        if kf.box_count == 0 {
            return None;
        }
        Some(kf.boxes[0].to_world(pos, facing))
    }

    /// Check if `target_idx` is a valid cancel target at `action_frame` given `hit_state`
    /// (`0 = whiff`, `1 = hit`, `2 = blocked`).
    pub fn can_cancel_into(&self, action_frame: u32, hit_state: u8, target_idx: u8) -> bool {
        let mut i = 0;
        while i < self.cancel_count as usize && i < MAX_CANCEL_WINDOWS {
            let cw = &self.cancel_windows[i];
            if action_frame >= cw.start_frame as u32 && action_frame <= cw.end_frame as u32 {
                let state_ok = match hit_state {
                    1 => cw.on_hit,
                    2 => cw.on_block,
                    _ => cw.on_whiff,
                };
                if state_ok {
                    let mut t = 0;
                    while t < cw.target_count as usize && t < MAX_CANCEL_TARGETS {
                        if cw.target_move_indices[t] == target_idx {
                            return true;
                        }
                        t += 1;
                    }
                }
            }
            i += 1;
        }
        false
    }

    /// Check if Surge Dash Cancel (3 cells) is allowed on `action_frame` when `hit_state` is hit/block.
    pub fn can_surge_dash_cancel(&self, action_frame: u32, hit_state: u8) -> bool {
        if hit_state != 1 && hit_state != 2 {
            return false;
        }
        if !matches!(
            self.category,
            MoveCategory::Normal | MoveCategory::CommandNormal
        ) {
            return false;
        }
        if self.cancel_count > 0 {
            let mut i = 0;
            while i < self.cancel_count as usize && i < MAX_CANCEL_WINDOWS {
                let cw = &self.cancel_windows[i];
                if action_frame >= cw.start_frame as u32 && action_frame <= cw.end_frame as u32 {
                    return true;
                }
                i += 1;
            }
            false
        } else {
            // Allow cancelable window during active + early recovery frames on hit/block.
            let start = self.startup_frames as u32 + 1;
            let end = start + self.active_frames as u32 + 4;
            action_frame >= start && action_frame <= end
        }
    }
}

#[inline]
fn latest_keyframe(
    keyframes: &[BoxKeyframe; MAX_BOX_KEYFRAMES],
    count: u8,
    action_frame: u32,
) -> Option<&BoxKeyframe> {
    let mut best: Option<&BoxKeyframe> = None;
    let mut i = 0;
    while i < count as usize && i < MAX_BOX_KEYFRAMES {
        let kf = &keyframes[i];
        if kf.frame as u32 <= action_frame {
            match best {
                None => best = Some(kf),
                Some(prev) if kf.frame >= prev.frame => best = Some(kf),
                _ => {}
            }
        }
        i += 1;
    }
    best
}

/// Complete fixed-capacity fighter definition and moveset (zero heap allocation).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FighterMoveset {
    /// Numeric fighter ID (`1`=Vex-09, `2`=Sister Null, `3`=Kiln-4, `4`=Archivist Kane).
    pub fighter_id: u32,
    /// Maximum vitality in HP.
    pub max_hp: i32,
    /// Forward ground walk speed per tick in Q16.16.
    pub forward_walk_fixed: i32,
    /// Backward ground walk speed per tick in Q16.16.
    pub back_walk_fixed: i32,
    /// Total grounded jump arc duration in frames (`42..=45`).
    pub jump_arc_frames: u16,
    /// Default standing pushbox (local Q16.16).
    pub default_pushbox: Box2DLocal,
    /// Default standing hurtbox (local Q16.16).
    pub default_standing_hurtbox: Box2DLocal,
    /// Default crouching hurtbox (local Q16.16).
    pub default_crouching_hurtbox: Box2DLocal,
    /// Valid entries in `moves` (`0..=MAX_FIGHTER_MOVES`).
    pub move_count: u8,
    /// Fixed-capacity array of fighter moves.
    pub moves: [MoveDef; MAX_FIGHTER_MOVES],
}

impl FighterMoveset {
    /// Empty moveset skeleton.
    pub const EMPTY: Self = Self {
        fighter_id: 1,
        max_hp: 10_000,
        forward_walk_fixed: 3_146,
        back_walk_fixed: 2_228,
        jump_arc_frames: 44,
        default_pushbox: Box2DLocal::new(-26_214, 0, 52_428, 117_965),
        default_standing_hurtbox: Box2DLocal::new(-32_768, 0, 65_536, 124_518),
        default_crouching_hurtbox: Box2DLocal::new(-32_768, 0, 65_536, 85_197),
        move_count: 0,
        moves: [MoveDef::EMPTY; MAX_FIGHTER_MOVES],
    };

    /// Look up a move index by `InputMotion`.
    #[inline]
    pub fn find_by_motion(&self, motion: InputMotion) -> Option<u8> {
        let mut i = 0;
        while i < self.move_count as usize && i < MAX_FIGHTER_MOVES {
            if self.moves[i].input_motion == motion {
                return Some(i as u8);
            }
            i += 1;
        }
        None
    }

    /// Look up a move index by `numeric_id`.
    #[inline]
    pub fn find_by_numeric_id(&self, numeric_id: u32) -> Option<u8> {
        let mut i = 0;
        while i < self.move_count as usize && i < MAX_FIGHTER_MOVES {
            if self.moves[i].numeric_id == numeric_id {
                return Some(i as u8);
            }
            i += 1;
        }
        None
    }

    /// Look up a move index by `MoveCategory` (first match, e.g. `SuperL1`, `SuperL2`, `SuperL3`).
    #[inline]
    pub fn find_by_category(&self, category: MoveCategory) -> Option<u8> {
        let mut i = 0;
        while i < self.move_count as usize && i < MAX_FIGHTER_MOVES {
            if self.moves[i].category == category {
                return Some(i as u8);
            }
            i += 1;
        }
        None
    }

    /// Borrow a move by index if valid.
    #[inline]
    pub fn get_move(&self, idx: u8) -> Option<&MoveDef> {
        if idx == NO_MOVE_INDEX || (idx as usize) >= (self.move_count as usize) {
            None
        } else {
            Some(&self.moves[idx as usize])
        }
    }

    /// Parse a `data/fighters/<id>/fighter.yaml` document into a `FighterMoveset`
    /// with strictly zero heap allocations (`#![no_std]` compatible).
    pub fn parse_yaml(yaml: &str) -> Result<Self, MovesetParseError> {
        yaml_parser::parse_fighter_yaml(yaml)
    }
}

/// Error returned when parsing a `fighter.yaml` document fails.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MovesetParseError {
    /// Missing required top-level fighter fields (`numeric_id`, `max_hp`, etc.).
    MissingRequiredField,
    /// Invalid integer literal encountered.
    InvalidInteger {
        /// 1-based line number where the parse error occurred.
        line: usize,
    },
    /// Fighter defines zero moves.
    NoMovesDefined,
    /// Invalid `jump_arc_frames` outside `42..=45`.
    InvalidJumpArcFrames,
}

/// Return the built-in static Phase 1 `FighterMoveset` for a given `fighter_id`
/// (`1` = Vex-09, `2` = Sister Null, `3` = Kiln-4, `4` = Archivist Kane).
pub fn default_moveset(fighter_id: u32) -> &'static FighterMoveset {
    match fighter_id {
        1 => &BUILTIN_VEX_09,
        2 => &BUILTIN_SISTER_NULL,
        3 => &BUILTIN_KILN_4,
        4 => &BUILTIN_ARCHIVIST_KANE,
        _ => &BUILTIN_VEX_09,
    }
}

// ---------------------------------------------------------------------------
// Built-in Phase 1 Fighter Movesets (const-constructed, zero heap allocations)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
const fn make_move(
    numeric_id: u32,
    category: MoveCategory,
    input_motion: InputMotion,
    hit_height: HitHeight,
    startup: u16,
    active: u16,
    recovery: u16,
    hitstop: u16,
    blockstop: u16,
    on_hit_adv: i16,
    on_block_adv: i16,
    damage: i32,
    chip_damage: i32,
    overclock_cost: u16,
    penance_cost: u16,
    penance_gain: u16,
    armor_hits: u8,
    forward_velocity: i32,
    causes_knockdown: bool,
    sfx_cue: SfxCueId,
    hitbox: Box2DLocal,
    hurtbox: Box2DLocal,
    pushbox: Box2DLocal,
) -> MoveDef {
    let mut m = MoveDef::EMPTY;
    m.numeric_id = numeric_id;
    m.category = category;
    m.input_motion = input_motion;
    m.hit_height = hit_height;
    m.startup_frames = startup;
    m.active_frames = active;
    m.recovery_frames = recovery;
    m.total_frames = startup + active + recovery;
    m.hitstop_frames = hitstop;
    m.blockstop_frames = blockstop;
    m.on_hit_adv = on_hit_adv;
    m.on_block_adv = on_block_adv;
    m.damage = damage;
    m.chip_damage = chip_damage;
    m.hitstun_decay_bps = 1_500;
    m.overclock_cost_millicells = overclock_cost;
    m.penance_cost_millistocks = penance_cost;
    m.penance_gain_millistocks = penance_gain;
    m.armor_hits = armor_hits;
    m.forward_velocity = forward_velocity;
    m.causes_knockdown = causes_knockdown;
    m.sfx_cue = sfx_cue;
    if active > 0 {
        m.hitbox_kf_count = 1;
        m.hitbox_keyframes[0] = BoxKeyframe::single(startup + 1, hitbox);
    }
    m.hurtbox_kf_count = 1;
    m.hurtbox_keyframes[0] = BoxKeyframe::single(1, hurtbox);
    m.pushbox_kf_count = 1;
    m.pushbox_keyframes[0] = BoxKeyframe::single(1, pushbox);
    m
}

const fn with_invuln(mut m: MoveDef, start: u16, end: u16, kind: InvulnKind) -> MoveDef {
    m.invuln_windows[0] = InvulnWindow {
        start_frame: start,
        end_frame: end,
        kind,
    };
    m.invuln_count = 1;
    m
}

const fn with_projectile_spawn(mut m: MoveDef, spawn: ProjectileSpawnKind) -> MoveDef {
    m.projectile_spawn = spawn;
    m
}

const fn with_air_behavior(mut m: MoveDef, behavior: AirMoveBehavior) -> MoveDef {
    m.air_behavior = behavior;
    m
}

const fn with_phase_through(mut m: MoveDef) -> MoveDef {
    m.phase_through_pushbox = true;
    m
}

const fn with_cancel(
    mut m: MoveDef,
    start: u16,
    end: u16,
    targets: [u8; MAX_CANCEL_TARGETS],
    target_count: u8,
) -> MoveDef {
    m.cancel_windows[0] = CancelWindow {
        start_frame: start,
        end_frame: end,
        on_hit: true,
        on_block: true,
        on_whiff: false,
        target_count,
        target_move_indices: targets,
    };
    m.cancel_count = 1;
    m
}

const fn pad_targets(slice: &[u8]) -> ([u8; MAX_CANCEL_TARGETS], u8) {
    let mut out = [NO_MOVE_INDEX; MAX_CANCEL_TARGETS];
    let mut i = 0;
    while i < slice.len() && i < MAX_CANCEL_TARGETS {
        out[i] = slice[i];
        i += 1;
    }
    (out, i as u8)
}

const fn build_vex_09() -> FighterMoveset {
    let hurt_stand = Box2DLocal::new(-32_768, 0, 65_536, 124_518);
    let hurt_crouch = Box2DLocal::new(-32_768, 0, 65_536, 85_197);
    let push_stand = Box2DLocal::new(-26_214, 0, 52_428, 117_965);
    let push_low = Box2DLocal::new(-26_214, 0, 52_428, 72_090);

    let mut ms = FighterMoveset::EMPTY;
    ms.fighter_id = 1;
    ms.max_hp = 10_000;
    ms.forward_walk_fixed = 3_146;
    ms.back_walk_fixed = 2_228;
    ms.jump_arc_frames = 44;
    ms.default_pushbox = push_stand;
    ms.default_standing_hurtbox = hurt_stand;
    ms.default_crouching_hurtbox = hurt_crouch;

    // Indices:
    // 0: 5_LP, 1: 5_MP, 2: 5_HP, 3: 5_LK, 4: 5_MK, 5: 5_HK
    // 6: 2_LP, 7: 2_MP, 8: 2_HP, 9: 2_LK, 10: 2_MK, 11: 2_HK
    // 12: J_LP, 13: J_MP, 14: J_HP, 15: J_LK, 16: J_MK, 17: J_HK
    // 18: universal_throw, 19: breach_impact
    // 20: arc_bolt, 21: arc_bolt_ex, 22: piston_upper, 23: piston_upper_ex, 24: rail_slide
    // 25: super_l1, 26: super_l2, 27: super_l3
    let (cancel_spec, cancel_spec_n) = pad_targets(&[20, 21, 22, 23, 24, 25, 26, 27]);
    let (cancel_jab, cancel_jab_n) = pad_targets(&[0, 6, 20, 21, 22, 23, 24, 25, 26, 27]);

    ms.moves[0] = with_cancel(
        make_move(
            1001,
            MoveCategory::Normal,
            InputMotion::StandLP,
            HitHeight::High,
            4,
            3,
            7,
            7,
            7,
            4,
            -1,
            300,
            0,
            0,
            0,
            60,
            0,
            0,
            false,
            SfxCueId::HitLight,
            Box2DLocal::new(39_322, 85_197, 45_875, 19_661),
            hurt_stand,
            push_stand,
        ),
        5,
        7,
        cancel_jab,
        cancel_jab_n,
    );
    ms.moves[1] = with_cancel(
        make_move(
            1002,
            MoveCategory::Normal,
            InputMotion::StandMP,
            HitHeight::Mid,
            6,
            4,
            11,
            11,
            10,
            5,
            1,
            650,
            0,
            0,
            0,
            120,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(45_875, 78_643, 58_982, 26_214),
            hurt_stand,
            push_stand,
        ),
        7,
        10,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[2] = with_cancel(
        make_move(
            1003,
            MoveCategory::Normal,
            InputMotion::StandHP,
            HitHeight::Mid,
            9,
            4,
            18,
            14,
            12,
            3,
            -3,
            900,
            0,
            0,
            0,
            160,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(45_875, 72_090, 72_090, 32_768),
            hurt_stand,
            push_stand,
        ),
        10,
        13,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[3] = with_cancel(
        make_move(
            1004,
            MoveCategory::Normal,
            InputMotion::StandLK,
            HitHeight::Mid,
            5,
            3,
            9,
            7,
            7,
            3,
            -2,
            320,
            0,
            0,
            0,
            65,
            0,
            0,
            false,
            SfxCueId::HitLight,
            Box2DLocal::new(39_322, 39_322, 52_429, 26_214),
            hurt_stand,
            push_stand,
        ),
        6,
        8,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[4] = make_move(
        1005,
        MoveCategory::Normal,
        InputMotion::StandMK,
        HitHeight::Mid,
        8,
        4,
        16,
        11,
        10,
        2,
        -4,
        700,
        0,
        0,
        0,
        130,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(45_875, 52_429, 78_643, 26_214),
        hurt_stand,
        push_stand,
    );
    ms.moves[5] = make_move(
        1006,
        MoveCategory::Normal,
        InputMotion::StandHK,
        HitHeight::High,
        11,
        4,
        21,
        15,
        13,
        4,
        -5,
        1_000,
        0,
        0,
        0,
        175,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(45_875, 72_090, 85_197, 39_322),
        hurt_stand,
        push_stand,
    );

    // Crouching normals
    ms.moves[6] = with_cancel(
        make_move(
            1007,
            MoveCategory::Normal,
            InputMotion::CrouchLP,
            HitHeight::Mid,
            4,
            3,
            7,
            7,
            7,
            4,
            -1,
            280,
            0,
            0,
            0,
            55,
            0,
            0,
            false,
            SfxCueId::HitLight,
            Box2DLocal::new(39_322, 45_875, 45_875, 19_661),
            hurt_crouch,
            push_low,
        ),
        5,
        7,
        cancel_jab,
        cancel_jab_n,
    );
    ms.moves[7] = with_cancel(
        make_move(
            1008,
            MoveCategory::Normal,
            InputMotion::CrouchMP,
            HitHeight::Mid,
            6,
            4,
            13,
            11,
            10,
            4,
            -2,
            620,
            0,
            0,
            0,
            115,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(45_875, 45_875, 65_536, 26_214),
            hurt_crouch,
            push_low,
        ),
        7,
        10,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[8] = with_cancel(
        make_move(
            1009,
            MoveCategory::Normal,
            InputMotion::CrouchHP,
            HitHeight::Mid,
            8,
            5,
            20,
            14,
            12,
            2,
            -6,
            880,
            0,
            0,
            0,
            155,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(26_214, 65_536, 52_429, 78_643),
            hurt_crouch,
            push_low,
        ),
        9,
        13,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[9] = make_move(
        1012,
        MoveCategory::Normal,
        InputMotion::CrouchLK,
        HitHeight::Low,
        5,
        3,
        8,
        7,
        7,
        3,
        -2,
        280,
        0,
        0,
        0,
        55,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(39_322, 0, 52_429, 19_661),
        hurt_crouch,
        push_low,
    );
    ms.moves[10] = with_cancel(
        make_move(
            1013,
            MoveCategory::Normal,
            InputMotion::CrouchMK,
            HitHeight::Low,
            7,
            3,
            16,
            11,
            10,
            1,
            -5,
            580,
            0,
            0,
            0,
            110,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(39_322, 0, 78_643, 22_938),
            hurt_crouch,
            push_low,
        ),
        8,
        10,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[11] = make_move(
        1014,
        MoveCategory::Normal,
        InputMotion::CrouchHK,
        HitHeight::Low,
        9,
        4,
        24,
        14,
        12,
        24,
        -11,
        900,
        0,
        0,
        0,
        160,
        0,
        0,
        true,
        SfxCueId::HitHeavy,
        Box2DLocal::new(39_322, 0, 85_197, 26_214),
        hurt_crouch,
        push_low,
    );

    // Jumping normals (overheads)
    ms.moves[12] = make_move(
        1015,
        MoveCategory::Normal,
        InputMotion::JumpLP,
        HitHeight::High,
        4,
        8,
        10,
        8,
        7,
        5,
        2,
        350,
        0,
        0,
        0,
        65,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(26_214, 19_661, 45_875, 32_768),
        hurt_stand,
        push_stand,
    );
    ms.moves[13] = make_move(
        1016,
        MoveCategory::Normal,
        InputMotion::JumpMP,
        HitHeight::High,
        6,
        6,
        12,
        11,
        10,
        7,
        4,
        650,
        0,
        0,
        0,
        110,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(26_214, 19_661, 52_429, 39_322),
        hurt_stand,
        push_stand,
    );
    ms.moves[14] = make_move(
        1017,
        MoveCategory::Normal,
        InputMotion::JumpHP,
        HitHeight::High,
        8,
        6,
        12,
        14,
        12,
        10,
        7,
        850,
        0,
        0,
        0,
        150,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(26_214, 13_107, 58_982, 45_875),
        hurt_stand,
        push_stand,
    );
    ms.moves[15] = make_move(
        1018,
        MoveCategory::Normal,
        InputMotion::JumpLK,
        HitHeight::High,
        5,
        10,
        10,
        8,
        7,
        5,
        2,
        350,
        0,
        0,
        0,
        65,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(19_661, 6_554, 45_875, 32_768),
        hurt_stand,
        push_stand,
    );
    ms.moves[16] = make_move(
        1019,
        MoveCategory::Normal,
        InputMotion::JumpMK,
        HitHeight::High,
        7,
        7,
        12,
        11,
        10,
        8,
        5,
        650,
        0,
        0,
        0,
        110,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(-19_661, 6_554, 72_090, 39_322),
        hurt_stand,
        push_stand,
    );
    ms.moves[17] = make_move(
        1029,
        MoveCategory::Normal,
        InputMotion::JumpHK,
        HitHeight::High,
        9,
        6,
        12,
        14,
        12,
        10,
        7,
        900,
        0,
        0,
        0,
        155,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(26_214, 6_554, 65_536, 45_875),
        hurt_stand,
        push_stand,
    );

    // Universal Throw & Breach Impact
    ms.moves[18] = make_move(
        1010,
        MoveCategory::Throw,
        InputMotion::Throw,
        HitHeight::Throw,
        5,
        3,
        23,
        10,
        0,
        22,
        0,
        1_200,
        0,
        0,
        0,
        150,
        0,
        0,
        true,
        SfxCueId::ThrowConnect,
        Box2DLocal::ground_only(26_214, 39_322, 39_322, 52_429),
        hurt_stand,
        push_stand,
    );
    ms.moves[19] = make_move(
        1011,
        MoveCategory::UniversalMacro,
        InputMotion::BreachImpact,
        HitHeight::Mid,
        26,
        4,
        22,
        22,
        14,
        32,
        -3,
        900,
        0,
        1_000,
        0,
        180,
        2,
        3_200,
        false,
        SfxCueId::BreachImpactConnect,
        Box2DLocal::new(39_322, 52_429, 72_090, 52_429),
        hurt_stand,
        push_stand,
    );

    // Specials & EX
    ms.moves[20] = with_projectile_spawn(
        make_move(
            1020,
            MoveCategory::Special,
            InputMotion::QcfP,
            HitHeight::Mid,
            14,
            4,
            29,
            10,
            10,
            2,
            -5,
            700,
            100,
            0,
            0,
            140,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(52_429, 65_536, 131_072, 32_768),
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::ArcBolt,
    );
    ms.moves[21] = with_projectile_spawn(
        make_move(
            1023,
            MoveCategory::OverclockSpecial,
            InputMotion::Qcf2P,
            HitHeight::Mid,
            11,
            5,
            24,
            13,
            12,
            6,
            2,
            1_100,
            160,
            2_000,
            0,
            140,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(52_429, 65_536, 157_286, 39_322),
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::ArcBoltEx,
    );
    ms.moves[22] = make_move(
        1024,
        MoveCategory::Special,
        InputMotion::DpP,
        HitHeight::Mid,
        5,
        9,
        32,
        14,
        12,
        26,
        -20,
        1_100,
        140,
        0,
        0,
        150,
        0,
        2_000,
        true,
        SfxCueId::HitHeavy,
        Box2DLocal::new(26_214, 65_536, 52_429, 98_304),
        hurt_stand,
        push_stand,
    );
    ms.moves[23] = with_invuln(
        make_move(
            1021,
            MoveCategory::OverclockSpecial,
            InputMotion::Dp2P,
            HitHeight::Mid,
            5,
            10,
            34,
            16,
            14,
            30,
            -24,
            1_400,
            180,
            2_000,
            0,
            100,
            0,
            2_500,
            true,
            SfxCueId::HitHeavy,
            Box2DLocal::new(26_214, 65_536, 52_429, 98_304),
            hurt_stand,
            push_stand,
        ),
        1,
        12,
        InvulnKind::Full,
    );
    ms.moves[24] = make_move(
        1022,
        MoveCategory::Special,
        InputMotion::QcbK,
        HitHeight::Low,
        12,
        10,
        20,
        12,
        10,
        18,
        -8,
        850,
        100,
        0,
        0,
        140,
        0,
        6_400,
        true,
        SfxCueId::HitMedium,
        Box2DLocal::new(32_768, 0, 78_643, 26_214),
        hurt_crouch,
        push_low,
    );

    // Level 1-3 Penance Supers
    ms.moves[25] = with_invuln(
        make_move(
            1030,
            MoveCategory::SuperL1,
            InputMotion::DoubleQcfP,
            HitHeight::Mid,
            7,
            6,
            32,
            18,
            14,
            32,
            -18,
            2_000,
            250,
            0,
            1_000,
            0,
            0,
            4_500,
            true,
            SfxCueId::SuperActivateL1,
            Box2DLocal::new(39_322, 39_322, 98_304, 72_090),
            hurt_stand,
            push_stand,
        ),
        1,
        8,
        InvulnKind::Full,
    );
    ms.moves[26] = with_invuln(
        make_move(
            1031,
            MoveCategory::SuperL2,
            InputMotion::DoubleQcbP,
            HitHeight::Mid,
            9,
            8,
            34,
            20,
            16,
            36,
            -22,
            2_800,
            350,
            0,
            2_000,
            0,
            0,
            5_200,
            true,
            SfxCueId::SuperActivateL2,
            Box2DLocal::new(39_322, 32_768, 117_965, 78_643),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Full,
    );
    ms.moves[27] = with_invuln(
        make_move(
            1032,
            MoveCategory::SuperL3,
            InputMotion::DoubleQcbK,
            HitHeight::Mid,
            8,
            6,
            42,
            24,
            16,
            44,
            -28,
            4_000,
            500,
            0,
            3_000,
            0,
            0,
            6_000,
            true,
            SfxCueId::SuperActivateL3,
            Box2DLocal::new(39_322, 26_214, 104_858, 85_197),
            hurt_stand,
            push_stand,
        ),
        1,
        12,
        InvulnKind::Full,
    );

    ms.move_count = 28;
    ms
}

const fn build_kiln_4() -> FighterMoveset {
    let hurt_stand = Box2DLocal::new(-39_322, 0, 78_643, 144_179);
    let hurt_crouch = Box2DLocal::new(-39_322, 0, 78_643, 98_304);
    let push_stand = Box2DLocal::new(-36_045, 0, 72_090, 137_625);
    let push_low = Box2DLocal::new(-36_045, 0, 72_090, 91_750);

    let mut ms = FighterMoveset::EMPTY;
    ms.fighter_id = 3;
    ms.max_hp = 11_500;
    ms.forward_walk_fixed = 2_097;
    ms.back_walk_fixed = 1_442;
    ms.jump_arc_frames = 45;
    ms.default_pushbox = push_stand;
    ms.default_standing_hurtbox = hurt_stand;
    ms.default_crouching_hurtbox = hurt_crouch;

    let (cancel_spec, cancel_spec_n) = pad_targets(&[20, 21, 22, 23, 24, 25, 26, 27]);

    // Standing normals
    ms.moves[0] = with_cancel(
        make_move(
            3001,
            MoveCategory::Normal,
            InputMotion::StandLP,
            HitHeight::High,
            5,
            3,
            8,
            8,
            7,
            4,
            0,
            360,
            0,
            0,
            0,
            70,
            0,
            0,
            false,
            SfxCueId::HitLight,
            Box2DLocal::new(45_875, 85_197, 52_429, 26_214),
            hurt_stand,
            push_stand,
        ),
        6,
        8,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[1] = with_cancel(
        make_move(
            3002,
            MoveCategory::Normal,
            InputMotion::StandMP,
            HitHeight::Mid,
            8,
            4,
            13,
            12,
            11,
            5,
            0,
            750,
            0,
            0,
            0,
            135,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(45_875, 78_643, 65_536, 32_768),
            hurt_stand,
            push_stand,
        ),
        9,
        12,
        cancel_spec,
        cancel_spec_n,
    );
    // Heavy armored poke
    ms.moves[2] = make_move(
        3003,
        MoveCategory::Normal,
        InputMotion::StandHP,
        HitHeight::Mid,
        14,
        5,
        21,
        16,
        14,
        4,
        -4,
        1_100,
        0,
        0,
        0,
        180,
        1,
        1_800,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(45_875, 72_090, 85_197, 39_322),
        hurt_stand,
        push_stand,
    );
    ms.moves[3] = make_move(
        3004,
        MoveCategory::Normal,
        InputMotion::StandLK,
        HitHeight::Mid,
        6,
        3,
        10,
        8,
        7,
        3,
        -2,
        380,
        0,
        0,
        0,
        75,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(45_875, 39_322, 58_982, 26_214),
        hurt_stand,
        push_stand,
    );
    ms.moves[4] = make_move(
        3005,
        MoveCategory::Normal,
        InputMotion::StandMK,
        HitHeight::Mid,
        10,
        4,
        17,
        12,
        11,
        3,
        -3,
        800,
        0,
        0,
        0,
        140,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(45_875, 52_429, 78_643, 32_768),
        hurt_stand,
        push_stand,
    );
    ms.moves[5] = make_move(
        3006,
        MoveCategory::Normal,
        InputMotion::StandHK,
        HitHeight::High,
        13,
        5,
        22,
        16,
        14,
        5,
        -5,
        1_150,
        0,
        0,
        0,
        190,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(45_875, 78_643, 91_750, 39_322),
        hurt_stand,
        push_stand,
    );

    // Crouching normals
    ms.moves[6] = with_cancel(
        make_move(
            3007,
            MoveCategory::Normal,
            InputMotion::CrouchLP,
            HitHeight::Mid,
            5,
            3,
            8,
            8,
            7,
            4,
            0,
            340,
            0,
            0,
            0,
            65,
            0,
            0,
            false,
            SfxCueId::HitLight,
            Box2DLocal::new(45_875, 45_875, 52_429, 26_214),
            hurt_crouch,
            push_low,
        ),
        6,
        8,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[7] = with_cancel(
        make_move(
            3008,
            MoveCategory::Normal,
            InputMotion::CrouchMP,
            HitHeight::Mid,
            8,
            4,
            14,
            12,
            11,
            4,
            -2,
            720,
            0,
            0,
            0,
            130,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(45_875, 45_875, 72_090, 26_214),
            hurt_crouch,
            push_low,
        ),
        9,
        12,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[8] = make_move(
        3009,
        MoveCategory::Normal,
        InputMotion::CrouchHP,
        HitHeight::Mid,
        10,
        5,
        22,
        15,
        13,
        3,
        -7,
        980,
        0,
        0,
        0,
        165,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(32_768, 72_090, 58_982, 85_197),
        hurt_crouch,
        push_low,
    );
    ms.moves[9] = make_move(
        3012,
        MoveCategory::Normal,
        InputMotion::CrouchLK,
        HitHeight::Low,
        6,
        3,
        9,
        8,
        7,
        3,
        -2,
        320,
        0,
        0,
        0,
        65,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(45_875, 0, 58_982, 22_938),
        hurt_crouch,
        push_low,
    );
    ms.moves[10] = make_move(
        3013,
        MoveCategory::Normal,
        InputMotion::CrouchMK,
        HitHeight::Low,
        9,
        4,
        17,
        12,
        10,
        2,
        -5,
        680,
        0,
        0,
        0,
        125,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(45_875, 0, 78_643, 26_214),
        hurt_crouch,
        push_low,
    );
    ms.moves[11] = make_move(
        3014,
        MoveCategory::Normal,
        InputMotion::CrouchHK,
        HitHeight::Low,
        11,
        5,
        25,
        15,
        13,
        26,
        -12,
        1_050,
        0,
        0,
        0,
        175,
        0,
        0,
        true,
        SfxCueId::HitHeavy,
        Box2DLocal::new(45_875, 0, 91_750, 26_214),
        hurt_crouch,
        push_low,
    );

    // Jumping normals
    ms.moves[12] = make_move(
        3015,
        MoveCategory::Normal,
        InputMotion::JumpLP,
        HitHeight::High,
        5,
        8,
        10,
        8,
        7,
        5,
        2,
        400,
        0,
        0,
        0,
        70,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(26_214, 19_661, 52_429, 32_768),
        hurt_stand,
        push_stand,
    );
    ms.moves[13] = make_move(
        3016,
        MoveCategory::Normal,
        InputMotion::JumpMP,
        HitHeight::High,
        7,
        6,
        12,
        12,
        10,
        8,
        4,
        750,
        0,
        0,
        0,
        125,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(26_214, 19_661, 58_982, 39_322),
        hurt_stand,
        push_stand,
    );
    ms.moves[14] = make_move(
        3017,
        MoveCategory::Normal,
        InputMotion::JumpHP,
        HitHeight::High,
        9,
        7,
        12,
        15,
        13,
        11,
        7,
        1_000,
        0,
        0,
        0,
        165,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(26_214, 13_107, 72_090, 52_429),
        hurt_stand,
        push_stand,
    );
    ms.moves[15] = make_move(
        3018,
        MoveCategory::Normal,
        InputMotion::JumpLK,
        HitHeight::High,
        6,
        10,
        10,
        8,
        7,
        5,
        2,
        400,
        0,
        0,
        0,
        70,
        0,
        0,
        false,
        SfxCueId::HitLight,
        Box2DLocal::new(19_661, 6_554, 52_429, 32_768),
        hurt_stand,
        push_stand,
    );
    ms.moves[16] = make_move(
        3019,
        MoveCategory::Normal,
        InputMotion::JumpMK,
        HitHeight::High,
        8,
        7,
        12,
        12,
        10,
        8,
        5,
        750,
        0,
        0,
        0,
        125,
        0,
        0,
        false,
        SfxCueId::HitMedium,
        Box2DLocal::new(-19_661, 6_554, 78_643, 39_322),
        hurt_stand,
        push_stand,
    );
    ms.moves[17] = make_move(
        3029,
        MoveCategory::Normal,
        InputMotion::JumpHK,
        HitHeight::High,
        10,
        6,
        12,
        15,
        13,
        11,
        7,
        1_050,
        0,
        0,
        0,
        170,
        0,
        0,
        false,
        SfxCueId::HitHeavy,
        Box2DLocal::new(26_214, 6_554, 72_090, 52_429),
        hurt_stand,
        push_stand,
    );

    // Universal Throw & Breach Impact
    ms.moves[18] = make_move(
        3010,
        MoveCategory::Throw,
        InputMotion::Throw,
        HitHeight::Throw,
        5,
        3,
        23,
        10,
        0,
        22,
        0,
        1_250,
        0,
        0,
        0,
        150,
        0,
        0,
        true,
        SfxCueId::ThrowConnect,
        Box2DLocal::ground_only(32_768, 39_322, 45_875, 58_982),
        hurt_stand,
        push_stand,
    );
    ms.moves[19] = make_move(
        3011,
        MoveCategory::UniversalMacro,
        InputMotion::BreachImpact,
        HitHeight::Mid,
        26,
        4,
        22,
        22,
        14,
        32,
        -3,
        950,
        0,
        1_000,
        0,
        180,
        2,
        2_800,
        false,
        SfxCueId::BreachImpactConnect,
        Box2DLocal::new(39_322, 52_429, 78_643, 58_982),
        hurt_stand,
        push_stand,
    );

    // Specials & EX
    ms.moves[20] = make_move(
        3020,
        MoveCategory::Throw,
        InputMotion::SpdP,
        HitHeight::Throw,
        5,
        3,
        44,
        18,
        0,
        28,
        0,
        2_600,
        0,
        0,
        0,
        250,
        0,
        0,
        true,
        SfxCueId::ThrowConnect,
        Box2DLocal::ground_only(32_768, 26_214, 65_536, 78_643),
        hurt_stand,
        push_stand,
    );
    ms.moves[21] = make_move(
        3023,
        MoveCategory::Throw,
        InputMotion::Spd2P,
        HitHeight::Throw,
        5,
        3,
        46,
        20,
        0,
        32,
        0,
        3_100,
        0,
        2_000,
        0,
        250,
        1,
        0,
        true,
        SfxCueId::ThrowConnect,
        Box2DLocal::ground_only(32_768, 26_214, 78_643, 85_197),
        hurt_stand,
        push_stand,
    );
    ms.moves[22] = make_move(
        3021,
        MoveCategory::Special,
        InputMotion::DpP,
        HitHeight::Mid,
        14,
        6,
        26,
        16,
        14,
        24,
        -10,
        1_350,
        160,
        0,
        0,
        190,
        1,
        2_400,
        true,
        SfxCueId::HitHeavy,
        Box2DLocal::new(39_322, 72_090, 78_643, 45_875),
        hurt_stand,
        push_stand,
    );
    ms.moves[23] = with_invuln(
        make_move(
            3024,
            MoveCategory::OverclockSpecial,
            InputMotion::Dp2P,
            HitHeight::Mid,
            10,
            8,
            28,
            18,
            14,
            28,
            -14,
            1_650,
            200,
            2_000,
            0,
            140,
            2,
            3_000,
            true,
            SfxCueId::HitHeavy,
            Box2DLocal::new(39_322, 72_090, 85_197, 52_429),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Projectile,
    );
    ms.moves[24] = with_projectile_spawn(
        make_move(
            3022,
            MoveCategory::Special,
            InputMotion::QcfP,
            HitHeight::Mid,
            16,
            8,
            24,
            12,
            10,
            4,
            -4,
            900,
            140,
            0,
            0,
            150,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(45_875, 52_429, 85_197, 52_429),
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::SlagFire,
    );

    // Level 1-3 Penance Supers
    ms.moves[25] = with_invuln(
        make_move(
            3030,
            MoveCategory::SuperL1,
            InputMotion::DoubleQcfP,
            HitHeight::Mid,
            8,
            6,
            34,
            18,
            14,
            34,
            -20,
            2_200,
            280,
            0,
            1_000,
            0,
            0,
            3_600,
            true,
            SfxCueId::SuperActivateL1,
            Box2DLocal::new(39_322, 39_322, 98_304, 85_197),
            hurt_stand,
            push_stand,
        ),
        1,
        8,
        InvulnKind::Full,
    );
    ms.moves[26] = with_invuln(
        make_move(
            3031,
            MoveCategory::SuperL2,
            InputMotion::DoubleQcbP,
            HitHeight::Mid,
            10,
            8,
            36,
            20,
            16,
            38,
            -24,
            3_000,
            380,
            0,
            2_000,
            0,
            0,
            4_200,
            true,
            SfxCueId::SuperActivateL2,
            Box2DLocal::new(39_322, 32_768, 111_411, 91_750),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Full,
    );
    ms.moves[27] = with_invuln(
        make_move(
            3032,
            MoveCategory::SuperL3,
            InputMotion::DoubleQcbK,
            HitHeight::Throw,
            6,
            4,
            48,
            24,
            0,
            46,
            0,
            4_200,
            0,
            0,
            3_000,
            0,
            0,
            0,
            true,
            SfxCueId::SuperActivateL3,
            Box2DLocal::ground_only(32_768, 26_214, 78_643, 85_197),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Full,
    );

    ms.moves[28] = with_invuln(
        with_projectile_spawn(
            make_move(
                3026,
                MoveCategory::OverclockSpecial,
                InputMotion::Qcf2P,
                HitHeight::Mid,
                13,
                12,
                21,
                15,
                12,
                16,
                2,
                1_250,
                220,
                2_000,
                0,
                120,
                0,
                0,
                false,
                SfxCueId::HitHeavy,
                Box2DLocal::new(45_875, 45_875, 117_965, 65_536),
                hurt_stand,
                push_stand,
            ),
            ProjectileSpawnKind::SlagFireEx,
        ),
        1,
        20,
        InvulnKind::Projectile,
    );

    ms.move_count = 29;
    ms
}

const fn build_sister_null() -> FighterMoveset {
    let hurt_stand = Box2DLocal::new(-29_491, 0, 58_982, 117_965);
    let hurt_crouch = Box2DLocal::new(-29_491, 0, 58_982, 78_643);
    let push_stand = Box2DLocal::new(-22_938, 0, 45_875, 111_411);

    let mut ms = build_vex_09();
    ms.fighter_id = 2;
    ms.max_hp = 9_000;
    ms.forward_walk_fixed = 4_063;
    ms.back_walk_fixed = 3_015;
    ms.jump_arc_frames = 42;
    ms.default_pushbox = push_stand;
    ms.default_standing_hurtbox = hurt_stand;
    ms.default_crouching_hurtbox = hurt_crouch;

    // Remap normals/cancel windows to Sister Null's Phase 2 special/super indices:
    // 20: apostasy_rekka_1 (236P)
    // 21: apostasy_rekka_2_low (236P)
    // 22: apostasy_rekka_2_overhead (236K)
    // 23: apostasy_rekka_3 (236P)
    // 24: phase_drift (214K)
    // 25: synapse_shredder (AIR_214P)
    // 26: synapse_shredder_ex (AIR_214_2P)
    // 27: super_l1 (236236P), 28: super_l2 (214214P), 29: super_l3 (214214K)
    let (cancel_spec, cancel_spec_n) = pad_targets(&[20, 24, 27, 28, 29]);
    let (cancel_jab, cancel_jab_n) = pad_targets(&[0, 6, 20, 24, 27, 28, 29]);
    let (cancel_rekka1, cancel_rekka1_n) = pad_targets(&[21, 22, 27, 28, 29]);
    let (cancel_rekka2, cancel_rekka2_n) = pad_targets(&[23, 27, 28, 29]);
    let (cancel_air, cancel_air_n) = pad_targets(&[25, 26]);

    ms.moves[0].numeric_id = 2001;
    ms.moves[0].startup_frames = 3;
    ms.moves[0].total_frames = 13;
    ms.moves[0].damage = 280;
    ms.moves[0] = with_cancel(ms.moves[0], 4, 6, cancel_jab, cancel_jab_n);
    ms.moves[1] = with_cancel(ms.moves[1], 7, 10, cancel_spec, cancel_spec_n);
    ms.moves[2] = with_cancel(ms.moves[2], 10, 13, cancel_spec, cancel_spec_n);
    ms.moves[3] = with_cancel(ms.moves[3], 6, 8, cancel_spec, cancel_spec_n);
    ms.moves[6] = with_cancel(ms.moves[6], 5, 7, cancel_jab, cancel_jab_n);
    ms.moves[7] = with_cancel(ms.moves[7], 7, 10, cancel_spec, cancel_spec_n);
    ms.moves[8] = with_cancel(ms.moves[8], 9, 13, cancel_spec, cancel_spec_n);
    ms.moves[10] = with_cancel(ms.moves[10], 8, 10, cancel_spec, cancel_spec_n);

    // Allow jumping normals to cancel into Air Synapse Shredder.
    let mut j = 12;
    while j <= 17 {
        let start = ms.moves[j].startup_frames + 1;
        let end = start + ms.moves[j].active_frames;
        ms.moves[j] = with_cancel(ms.moves[j], start, end, cancel_air, cancel_air_n);
        j += 1;
    }

    // Apostasy Rekka Stage 1 (236P, Mid)
    ms.moves[20] = with_cancel(
        make_move(
            2020,
            MoveCategory::Special,
            InputMotion::QcfP,
            HitHeight::Mid,
            10,
            4,
            18,
            10,
            10,
            3,
            -4,
            550,
            80,
            0,
            0,
            110,
            0,
            4_500,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(39_322, 65_536, 65_536, 32_768),
            hurt_stand,
            push_stand,
        ),
        11,
        20,
        cancel_rekka1,
        cancel_rekka1_n,
    );
    // Apostasy Rekka Stage 2 Low (236P follow-up, Low)
    ms.moves[21] = with_cancel(
        make_move(
            2023,
            MoveCategory::Special,
            InputMotion::QcfP,
            HitHeight::Low,
            9,
            4,
            18,
            10,
            10,
            3,
            -5,
            500,
            80,
            0,
            0,
            100,
            0,
            4_800,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(39_322, 0, 72_090, 26_214),
            hurt_crouch,
            push_stand,
        ),
        10,
        19,
        cancel_rekka2,
        cancel_rekka2_n,
    );
    // Apostasy Rekka Stage 2 Overhead (236K follow-up, High overhead)
    ms.moves[22] = with_cancel(
        make_move(
            2024,
            MoveCategory::Special,
            InputMotion::QcfK,
            HitHeight::High,
            18,
            4,
            18,
            12,
            10,
            4,
            -4,
            620,
            90,
            0,
            0,
            110,
            0,
            4_000,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(39_322, 65_536, 65_536, 39_322),
            hurt_stand,
            push_stand,
        ),
        19,
        28,
        cancel_rekka2,
        cancel_rekka2_n,
    );
    // Apostasy Rekka Stage 3 Finisher (236P follow-up, knockdown)
    ms.moves[23] = make_move(
        2025,
        MoveCategory::Special,
        InputMotion::QcfP,
        HitHeight::Mid,
        10,
        5,
        24,
        14,
        12,
        28,
        -12,
        780,
        120,
        0,
        0,
        130,
        0,
        5_400,
        true,
        SfxCueId::HitHeavy,
        Box2DLocal::new(39_322, 52_429, 78_643, 45_875),
        hurt_stand,
        push_stand,
    );
    // Phase Drift (214K): advancing feint dash that slips through opponent pushbox
    ms.moves[24] = with_phase_through(make_move(
        2021,
        MoveCategory::Special,
        InputMotion::QcbK,
        HitHeight::None,
        6,
        10,
        8,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        40,
        0,
        12_000,
        false,
        SfxCueId::SurgeDashBurst,
        Box2DLocal::ZERO,
        hurt_stand,
        push_stand,
    ));
    // Air Synapse Shredder (AIR_214P): 45-degree descending dive-cutter
    ms.moves[25] = with_air_behavior(
        make_move(
            2022,
            MoveCategory::Special,
            InputMotion::AirQcbP,
            HitHeight::High,
            11,
            12,
            14,
            12,
            10,
            6,
            -2,
            780,
            90,
            0,
            0,
            130,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(26_214, 13_107, 58_982, 45_875),
            hurt_stand,
            push_stand,
        ),
        AirMoveBehavior::DiveDescent,
    );
    // EX Air Synapse Shredder (AIR_214_2P)
    ms.moves[26] = with_air_behavior(
        make_move(
            2026,
            MoveCategory::OverclockSpecial,
            InputMotion::AirQcb2P,
            HitHeight::High,
            9,
            14,
            12,
            14,
            12,
            10,
            2,
            1_050,
            140,
            2_000,
            0,
            110,
            0,
            0,
            true,
            SfxCueId::HitHeavy,
            Box2DLocal::new(26_214, 13_107, 65_536, 52_429),
            hurt_stand,
            push_stand,
        ),
        AirMoveBehavior::DiveDescent,
    );
    // Level 1-3 Penance Supers
    ms.moves[27] = with_invuln(
        make_move(
            2030,
            MoveCategory::SuperL1,
            InputMotion::DoubleQcfP,
            HitHeight::Mid,
            6,
            6,
            30,
            18,
            14,
            30,
            -18,
            1_950,
            240,
            0,
            1_000,
            0,
            0,
            6_000,
            true,
            SfxCueId::SuperActivateL1,
            Box2DLocal::new(39_322, 39_322, 98_304, 65_536),
            hurt_stand,
            push_stand,
        ),
        1,
        8,
        InvulnKind::Full,
    );
    ms.moves[28] = with_invuln(
        make_move(
            2031,
            MoveCategory::SuperL2,
            InputMotion::DoubleQcbP,
            HitHeight::Mid,
            8,
            8,
            32,
            20,
            16,
            34,
            -20,
            2_750,
            340,
            0,
            2_000,
            0,
            0,
            6_800,
            true,
            SfxCueId::SuperActivateL2,
            Box2DLocal::new(39_322, 32_768, 111_411, 72_090),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Full,
    );
    ms.moves[29] = with_invuln(
        make_move(
            2032,
            MoveCategory::SuperL3,
            InputMotion::DoubleQcbK,
            HitHeight::Mid,
            7,
            6,
            40,
            24,
            16,
            42,
            -26,
            4_000,
            500,
            0,
            3_000,
            0,
            0,
            7_200,
            true,
            SfxCueId::SuperActivateL3,
            Box2DLocal::new(39_322, 26_214, 104_858, 78_643),
            hurt_stand,
            push_stand,
        ),
        1,
        12,
        InvulnKind::Full,
    );

    ms.move_count = 30;
    ms
}

const fn build_archivist_kane() -> FighterMoveset {
    let hurt_stand = Box2DLocal::new(-29_491, 0, 58_982, 131_072);
    let hurt_crouch = Box2DLocal::new(-29_491, 0, 58_982, 85_197);
    let push_stand = Box2DLocal::new(-24_576, 0, 49_152, 124_518);

    let mut ms = build_vex_09();
    ms.fighter_id = 4;
    ms.max_hp = 9_500;
    ms.forward_walk_fixed = 2_556;
    ms.back_walk_fixed = 1_835;
    ms.jump_arc_frames = 44;
    ms.default_pushbox = push_stand;
    ms.default_standing_hurtbox = hurt_stand;
    ms.default_crouching_hurtbox = hurt_crouch;

    // 20: tithe_laser (236P), 21: tithe_laser_ex (236_2P)
    // 22: servo_trap (214P), 23: servo_trap_ex (214_2P)
    // 24: condemnation (AIR_236K), 25: condemnation_ex (AIR_236_2K)
    // 26: super_l1, 27: super_l2, 28: super_l3
    let (cancel_spec, cancel_spec_n) = pad_targets(&[20, 21, 22, 23, 26, 27, 28]);
    let (cancel_jab, cancel_jab_n) = pad_targets(&[0, 6, 20, 21, 22, 23, 26, 27, 28]);
    let (cancel_air, cancel_air_n) = pad_targets(&[24, 25]);

    // Disjointed cane pokes on 5_MP and 5_HP
    ms.moves[0] = with_cancel(ms.moves[0], 5, 7, cancel_jab, cancel_jab_n);
    ms.moves[1] = with_cancel(
        make_move(
            4001,
            MoveCategory::Normal,
            InputMotion::StandMP,
            HitHeight::Mid,
            7,
            4,
            13,
            10,
            10,
            3,
            -2,
            620,
            0,
            0,
            0,
            110,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(52_429, 72_090, 91_750, 19_661),
            hurt_stand,
            push_stand,
        ),
        8,
        11,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[2] = with_cancel(
        make_move(
            4003,
            MoveCategory::Normal,
            InputMotion::StandHP,
            HitHeight::Mid,
            11,
            4,
            19,
            14,
            12,
            3,
            -5,
            880,
            0,
            0,
            0,
            150,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(58_982, 72_090, 111_411, 26_214),
            hurt_stand,
            push_stand,
        ),
        12,
        15,
        cancel_spec,
        cancel_spec_n,
    );
    ms.moves[3] = with_cancel(ms.moves[3], 6, 8, cancel_spec, cancel_spec_n);
    ms.moves[6] = with_cancel(ms.moves[6], 5, 7, cancel_jab, cancel_jab_n);
    ms.moves[7] = with_cancel(ms.moves[7], 7, 10, cancel_spec, cancel_spec_n);
    ms.moves[8] = with_cancel(ms.moves[8], 9, 13, cancel_spec, cancel_spec_n);
    ms.moves[10] = with_cancel(ms.moves[10], 8, 10, cancel_spec, cancel_spec_n);

    // Allow jumping normals to cancel into Air Condemnation.
    let mut j = 12;
    while j <= 17 {
        let start = ms.moves[j].startup_frames + 1;
        let end = start + ms.moves[j].active_frames;
        ms.moves[j] = with_cancel(ms.moves[j], start, end, cancel_air, cancel_air_n);
        j += 1;
    }

    // Tithe Laser (236P): instant full-screen horizontal scanline
    ms.moves[20] = with_projectile_spawn(
        make_move(
            4020,
            MoveCategory::Special,
            InputMotion::QcfP,
            HitHeight::Mid,
            18,
            4,
            28,
            12,
            10,
            6,
            -6,
            850,
            130,
            0,
            0,
            140,
            0,
            0,
            false,
            SfxCueId::HitHeavy,
            Box2DLocal::new(65_536, 78_643, 393_216, 19_661),
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::TitheLaser,
    );
    // EX Tithe Laser (236_2P)
    ms.moves[21] = with_projectile_spawn(
        make_move(
            4023,
            MoveCategory::OverclockSpecial,
            InputMotion::Qcf2P,
            HitHeight::Mid,
            14,
            6,
            24,
            14,
            12,
            18,
            2,
            1_150,
            200,
            2_000,
            0,
            120,
            0,
            0,
            true,
            SfxCueId::HitHeavy,
            Box2DLocal::new(65_536, 72_090, 393_216, 32_768),
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::TitheLaserEx,
    );
    // Servo Trap (214P): anchors floating sensor drone (120f countdown / laser detonation)
    ms.moves[22] = with_projectile_spawn(
        make_move(
            4021,
            MoveCategory::Special,
            InputMotion::QcbP,
            HitHeight::None,
            16,
            0,
            24,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            60,
            0,
            0,
            false,
            SfxCueId::KineticGuardHum,
            Box2DLocal::ZERO,
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::ServoTrap,
    );
    // EX Servo Trap (214_2P)
    ms.moves[23] = with_projectile_spawn(
        make_move(
            4024,
            MoveCategory::OverclockSpecial,
            InputMotion::Qcb2P,
            HitHeight::None,
            12,
            0,
            20,
            0,
            0,
            0,
            0,
            0,
            0,
            2_000,
            0,
            60,
            0,
            0,
            false,
            SfxCueId::KineticGuardHum,
            Box2DLocal::ZERO,
            hurt_stand,
            push_stand,
        ),
        ProjectileSpawnKind::ServoTrapEx,
    );
    // Air Condemnation (AIR_236K): diagonal beam halting aerial momentum
    ms.moves[24] = with_air_behavior(
        make_move(
            4022,
            MoveCategory::Special,
            InputMotion::AirQcfK,
            HitHeight::High,
            14,
            6,
            22,
            12,
            10,
            8,
            -3,
            800,
            110,
            0,
            0,
            130,
            0,
            0,
            false,
            SfxCueId::HitMedium,
            Box2DLocal::new(39_322, 13_107, 131_072, 65_536),
            hurt_stand,
            push_stand,
        ),
        AirMoveBehavior::MomentumHalt,
    );
    // EX Air Condemnation (AIR_236_2K)
    ms.moves[25] = with_air_behavior(
        make_move(
            4025,
            MoveCategory::OverclockSpecial,
            InputMotion::AirQcf2K,
            HitHeight::High,
            11,
            8,
            18,
            14,
            12,
            14,
            2,
            1_050,
            160,
            2_000,
            0,
            110,
            0,
            0,
            true,
            SfxCueId::HitHeavy,
            Box2DLocal::new(39_322, 6_554, 157_286, 78_643),
            hurt_stand,
            push_stand,
        ),
        AirMoveBehavior::MomentumHalt,
    );
    // Level 1-3 Penance Supers
    ms.moves[26] = with_invuln(
        make_move(
            4030,
            MoveCategory::SuperL1,
            InputMotion::DoubleQcfP,
            HitHeight::Mid,
            8,
            6,
            34,
            18,
            14,
            32,
            -20,
            2_000,
            260,
            0,
            1_000,
            0,
            0,
            2_000,
            true,
            SfxCueId::SuperActivateL1,
            Box2DLocal::new(45_875, 45_875, 196_608, 65_536),
            hurt_stand,
            push_stand,
        ),
        1,
        8,
        InvulnKind::Full,
    );
    ms.moves[27] = with_invuln(
        make_move(
            4031,
            MoveCategory::SuperL2,
            InputMotion::DoubleQcbP,
            HitHeight::Mid,
            10,
            8,
            36,
            20,
            16,
            36,
            -22,
            2_800,
            360,
            0,
            2_000,
            0,
            0,
            2_400,
            true,
            SfxCueId::SuperActivateL2,
            Box2DLocal::new(45_875, 39_322, 229_376, 78_643),
            hurt_stand,
            push_stand,
        ),
        1,
        10,
        InvulnKind::Full,
    );
    ms.moves[28] = with_invuln(
        make_move(
            4032,
            MoveCategory::SuperL3,
            InputMotion::DoubleQcbK,
            HitHeight::Mid,
            8,
            6,
            42,
            24,
            16,
            44,
            -28,
            4_000,
            500,
            0,
            3_000,
            0,
            0,
            3_000,
            true,
            SfxCueId::SuperActivateL3,
            Box2DLocal::new(45_875, 32_768, 262_144, 85_197),
            hurt_stand,
            push_stand,
        ),
        1,
        12,
        InvulnKind::Full,
    );

    ms.move_count = 29;
    ms
}

static BUILTIN_VEX_09: FighterMoveset = build_vex_09();
static BUILTIN_SISTER_NULL: FighterMoveset = build_sister_null();
static BUILTIN_KILN_4: FighterMoveset = build_kiln_4();
static BUILTIN_ARCHIVIST_KANE: FighterMoveset = build_archivist_kane();

// ---------------------------------------------------------------------------
// Zero-allocation `#![no_std]` YAML parser for `data/fighters/*/fighter.yaml`
// ---------------------------------------------------------------------------

mod yaml_parser {
    use super::*;

    const MAX_NAME_LEN: usize = 40;

    #[derive(Copy, Clone)]
    struct FixedName {
        bytes: [u8; MAX_NAME_LEN],
        len: u8,
    }

    impl FixedName {
        const EMPTY: Self = Self {
            bytes: [0; MAX_NAME_LEN],
            len: 0,
        };

        fn from_str(s: &str) -> Self {
            let mut out = Self::EMPTY;
            let raw = s.as_bytes();
            let n = raw.len().min(MAX_NAME_LEN);
            let mut i = 0;
            while i < n {
                out.bytes[i] = raw[i];
                i += 1;
            }
            out.len = n as u8;
            out
        }

        fn eq_str(&self, s: &str) -> bool {
            let raw = s.as_bytes();
            if raw.len() != self.len as usize {
                return false;
            }
            let mut i = 0;
            while i < raw.len() {
                if self.bytes[i] != raw[i] {
                    return false;
                }
                i += 1;
            }
            true
        }

        fn as_str(&self) -> &str {
            core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
        }
    }

    #[derive(Copy, Clone, PartialEq, Eq)]
    enum Section {
        Top,
        Move,
        InvulnList,
        CancelList,
        BoxKfList(BoxChannel),
        BoxList(BoxChannel),
    }

    #[derive(Copy, Clone, PartialEq, Eq)]
    enum BoxChannel {
        Hit,
        Hurt,
        Push,
    }

    #[derive(Copy, Clone)]
    struct PendingCancelTargets {
        names: [[FixedName; MAX_CANCEL_TARGETS]; MAX_CANCEL_WINDOWS],
        counts: [u8; MAX_CANCEL_WINDOWS],
    }

    impl PendingCancelTargets {
        const EMPTY: Self = Self {
            names: [[FixedName::EMPTY; MAX_CANCEL_TARGETS]; MAX_CANCEL_WINDOWS],
            counts: [0; MAX_CANCEL_WINDOWS],
        };
    }

    pub fn parse_fighter_yaml(yaml: &str) -> Result<FighterMoveset, MovesetParseError> {
        let mut ms = FighterMoveset::EMPTY;
        let mut has_numeric_id = false;
        let mut has_max_hp = false;
        let mut has_fwd = false;
        let mut has_back = false;
        let mut has_jump = false;

        let mut move_names = [FixedName::EMPTY; MAX_FIGHTER_MOVES];
        let mut pending_cancels = [PendingCancelTargets::EMPTY; MAX_FIGHTER_MOVES];

        let mut section = Section::Top;
        let mut cur_move: Option<usize> = None;
        let mut section_indent: usize = 0;
        let mut move_indent: usize = 0;

        for (line_idx, raw_line) in yaml.lines().enumerate() {
            let line_no = line_idx + 1;
            let cleaned = strip_comment(raw_line);
            let trimmed = cleaned.trim();
            if trimmed.is_empty() {
                continue;
            }
            let indent = cleaned.len() - cleaned.trim_start_matches(' ').len();

            if indent == 0 {
                section = Section::Top;
                if let Some((k, v)) = split_kv(trimmed) {
                    match k {
                        "numeric_id" => {
                            ms.fighter_id = parse_u32(v, line_no)?;
                            has_numeric_id = true;
                        }
                        "max_hp" => {
                            ms.max_hp = parse_i32(v, line_no)?;
                            has_max_hp = true;
                        }
                        "forward_walk_fixed" => {
                            ms.forward_walk_fixed = parse_i32(v, line_no)?;
                            has_fwd = true;
                        }
                        "back_walk_fixed" => {
                            ms.back_walk_fixed = parse_i32(v, line_no)?;
                            has_back = true;
                        }
                        "jump_arc_frames" => {
                            ms.jump_arc_frames = parse_u16(v, line_no)?;
                            has_jump = true;
                        }
                        "moves" => {
                            section = Section::Move;
                            move_indent = 2;
                        }
                        _ => {}
                    }
                }
                continue;
            }

            // Detect start of a new move item under `moves:`
            if trimmed.starts_with("- move_id:")
                || (section != Section::Top && indent <= move_indent && trimmed.starts_with("- "))
            {
                let idx = ms.move_count as usize;
                if idx < MAX_FIGHTER_MOVES {
                    ms.moves[idx] = MoveDef::EMPTY;
                    ms.moves[idx].numeric_id = 1_000 + idx as u32;
                    ms.move_count += 1;
                    cur_move = Some(idx);
                    move_indent = indent;
                    section = Section::Move;
                    let rest = trimmed.trim_start_matches("- ").trim();
                    if let Some((k, v)) = split_kv(rest) {
                        apply_move_kv(&mut ms.moves[idx], &mut move_names[idx], k, v, line_no)?;
                    }
                } else {
                    cur_move = None;
                }
                continue;
            }

            let Some(m_idx) = cur_move else {
                continue;
            };

            // Pop back to move-level keys if indentation decreased to move key level
            if indent <= move_indent + 2 && !trimmed.starts_with("- ") {
                section = Section::Move;
            }

            match section {
                Section::Move => {
                    if let Some((k, v)) = split_kv(trimmed) {
                        match k {
                            "invulnerable_windows" => {
                                if v != "[]" {
                                    section = Section::InvulnList;
                                    section_indent = indent;
                                }
                            }
                            "cancel_windows" => {
                                if v != "[]" {
                                    section = Section::CancelList;
                                    section_indent = indent;
                                }
                            }
                            "hitbox_keyframes" => {
                                if v != "[]" {
                                    section = Section::BoxKfList(BoxChannel::Hit);
                                    section_indent = indent;
                                }
                            }
                            "hurtbox_keyframes" => {
                                if v != "[]" {
                                    section = Section::BoxKfList(BoxChannel::Hurt);
                                    section_indent = indent;
                                }
                            }
                            "pushbox_keyframes" => {
                                if v != "[]" {
                                    section = Section::BoxKfList(BoxChannel::Push);
                                    section_indent = indent;
                                }
                            }
                            _ => {
                                apply_move_kv(
                                    &mut ms.moves[m_idx],
                                    &mut move_names[m_idx],
                                    k,
                                    v,
                                    line_no,
                                )?;
                            }
                        }
                    }
                }
                Section::InvulnList => {
                    let is_item = trimmed.starts_with("- ");
                    let body = if is_item {
                        let m = &mut ms.moves[m_idx];
                        if (m.invuln_count as usize) < MAX_INVULN_WINDOWS {
                            m.invuln_count += 1;
                        }
                        trimmed.trim_start_matches("- ").trim()
                    } else {
                        trimmed
                    };
                    let m = &mut ms.moves[m_idx];
                    if m.invuln_count > 0 {
                        let w = &mut m.invuln_windows[m.invuln_count as usize - 1];
                        if let Some((k, v)) = split_kv(body) {
                            match k {
                                "start_frame" => w.start_frame = parse_u16(v, line_no)?,
                                "end_frame" => w.end_frame = parse_u16(v, line_no)?,
                                "kind" => w.kind = parse_invuln_kind(unquote(v)),
                                _ => {}
                            }
                        }
                    }
                }
                Section::CancelList => {
                    let is_item = trimmed.starts_with("- ");
                    let body = if is_item {
                        let m = &mut ms.moves[m_idx];
                        if (m.cancel_count as usize) < MAX_CANCEL_WINDOWS {
                            m.cancel_count += 1;
                        }
                        trimmed.trim_start_matches("- ").trim()
                    } else {
                        trimmed
                    };
                    let m = &mut ms.moves[m_idx];
                    if m.cancel_count > 0 {
                        let c_idx = m.cancel_count as usize - 1;
                        let cw = &mut m.cancel_windows[c_idx];
                        if let Some((k, v)) = split_kv(body) {
                            match k {
                                "start_frame" => cw.start_frame = parse_u16(v, line_no)?,
                                "end_frame" => cw.end_frame = parse_u16(v, line_no)?,
                                "on_hit" => cw.on_hit = v == "true",
                                "on_block" => cw.on_block = v == "true",
                                "on_whiff" => cw.on_whiff = v == "true",
                                "target_move_ids" => {
                                    parse_inline_target_list(
                                        v,
                                        &mut pending_cancels[m_idx].names[c_idx],
                                        &mut pending_cancels[m_idx].counts[c_idx],
                                    );
                                }
                                _ => {}
                            }
                        } else if is_item && !body.contains(':') {
                            // Block-style list item under target_move_ids
                            let cnt = pending_cancels[m_idx].counts[c_idx] as usize;
                            if cnt < MAX_CANCEL_TARGETS {
                                pending_cancels[m_idx].names[c_idx][cnt] =
                                    FixedName::from_str(unquote(body));
                                pending_cancels[m_idx].counts[c_idx] += 1;
                            }
                        }
                    }
                }
                Section::BoxKfList(ch) => {
                    let is_item = trimmed.starts_with("- ");
                    let body = if is_item {
                        let (kfs, cnt) = channel_mut(&mut ms.moves[m_idx], ch);
                        if (*cnt as usize) < MAX_BOX_KEYFRAMES {
                            kfs[*cnt as usize] = BoxKeyframe::EMPTY;
                            *cnt += 1;
                        }
                        trimmed.trim_start_matches("- ").trim()
                    } else {
                        trimmed
                    };
                    if let Some((k, v)) = split_kv(body) {
                        match k {
                            "frame" => {
                                let (kfs, cnt) = channel_mut(&mut ms.moves[m_idx], ch);
                                if *cnt > 0 {
                                    kfs[*cnt as usize - 1].frame = parse_u16(v, line_no)?;
                                }
                            }
                            "boxes" if v != "[]" => {
                                section = Section::BoxList(ch);
                            }
                            _ => {}
                        }
                    }
                }
                Section::BoxList(ch) => {
                    if indent <= section_indent + 2 && trimmed.starts_with("- frame:") {
                        section = Section::BoxKfList(ch);
                        let (kfs, cnt) = channel_mut(&mut ms.moves[m_idx], ch);
                        if (*cnt as usize) < MAX_BOX_KEYFRAMES {
                            kfs[*cnt as usize] = BoxKeyframe::EMPTY;
                            *cnt += 1;
                        }
                        let body = trimmed.trim_start_matches("- ").trim();
                        if let Some(("frame", v)) = split_kv(body) {
                            let (kfs, cnt) = channel_mut(&mut ms.moves[m_idx], ch);
                            if *cnt > 0 {
                                kfs[*cnt as usize - 1].frame = parse_u16(v, line_no)?;
                            }
                        }
                        continue;
                    }
                    let is_item = trimmed.starts_with("- ");
                    let (kfs, cnt) = channel_mut(&mut ms.moves[m_idx], ch);
                    if *cnt == 0 {
                        continue;
                    }
                    let kf = &mut kfs[*cnt as usize - 1];
                    let body = if is_item {
                        if (kf.box_count as usize) < MAX_ACTIVE_HITBOXES {
                            kf.boxes[kf.box_count as usize] = Box2DLocal::ZERO;
                            kf.box_count += 1;
                        }
                        trimmed.trim_start_matches("- ").trim()
                    } else {
                        trimmed
                    };
                    if kf.box_count > 0 {
                        let b = &mut kf.boxes[kf.box_count as usize - 1];
                        if let Some((k, v)) = split_kv(body) {
                            match k {
                                "offset_x" => b.offset_x = parse_i32(v, line_no)?,
                                "offset_y" => b.offset_y = parse_i32(v, line_no)?,
                                "width" => b.width = parse_i32(v, line_no)?,
                                "height" => b.height = parse_i32(v, line_no)?,
                                "air_only" => b.air_only = v == "true",
                                "ground_only" => b.ground_only = v == "true",
                                _ => {}
                            }
                        }
                    }
                }
                Section::Top => {}
            }
        }

        if !(has_numeric_id && has_max_hp && has_fwd && has_back && has_jump) {
            return Err(MovesetParseError::MissingRequiredField);
        }
        if !(42..=45).contains(&ms.jump_arc_frames) {
            return Err(MovesetParseError::InvalidJumpArcFrames);
        }
        if ms.move_count == 0 {
            return Err(MovesetParseError::NoMovesDefined);
        }

        // Resolve cancel target names to move indices.
        let total_moves = ms.move_count as usize;
        let mut m_idx = 0;
        while m_idx < total_moves {
            let c_total = ms.moves[m_idx].cancel_count as usize;
            let mut c_idx = 0;
            while c_idx < c_total {
                let t_total = pending_cancels[m_idx].counts[c_idx] as usize;
                let mut t_idx = 0;
                while t_idx < t_total {
                    let target_name = &pending_cancels[m_idx].names[c_idx][t_idx];
                    let target_slice =
                        core::str::from_utf8(&target_name.bytes[..target_name.len as usize])
                            .unwrap_or("");
                    let mut search = 0;
                    while search < total_moves {
                        if move_names[search].eq_str(target_slice) {
                            let cw = &mut ms.moves[m_idx].cancel_windows[c_idx];
                            if (cw.target_count as usize) < MAX_CANCEL_TARGETS {
                                cw.target_move_indices[cw.target_count as usize] = search as u8;
                                cw.target_count += 1;
                            }
                            break;
                        }
                        search += 1;
                    }
                    t_idx += 1;
                }
                c_idx += 1;
            }
            // Populate default pushbox/hurtbox from first standing move if present.
            if ms.moves[m_idx].input_motion == InputMotion::StandLP {
                if ms.moves[m_idx].pushbox_kf_count > 0
                    && ms.moves[m_idx].pushbox_keyframes[0].box_count > 0
                {
                    ms.default_pushbox = ms.moves[m_idx].pushbox_keyframes[0].boxes[0];
                }
                if ms.moves[m_idx].hurtbox_kf_count > 0
                    && ms.moves[m_idx].hurtbox_keyframes[0].box_count > 0
                {
                    let hb = ms.moves[m_idx].hurtbox_keyframes[0].boxes[0];
                    ms.default_standing_hurtbox = hb;
                    ms.default_crouching_hurtbox = Box2DLocal::new(
                        hb.offset_x,
                        hb.offset_y,
                        hb.width,
                        (hb.height as i64 * 68 / 100) as i32,
                    );
                }
            }
            // Derive knockdown property for throws/supers/sweeps/DPs.
            if matches!(
                ms.moves[m_idx].category,
                MoveCategory::Throw
                    | MoveCategory::SuperL1
                    | MoveCategory::SuperL2
                    | MoveCategory::SuperL3
            ) || ms.moves[m_idx].input_motion == InputMotion::CrouchHK
                || ms.moves[m_idx].on_hit_adv >= 20
            {
                ms.moves[m_idx].causes_knockdown = true;
            }

            // Infer Phase 2 projectile/trap spawn, air-special behavior, and pushbox phase-through
            // strictly from frozen-schema fields (`move_id`, `numeric_id`, `fighter_id`, `input_motion`).
            infer_phase2_move_behaviors(
                ms.fighter_id,
                move_names[m_idx].as_str(),
                &mut ms.moves[m_idx],
            );
            m_idx += 1;
        }

        Ok(ms)
    }

    fn infer_phase2_move_behaviors(fighter_id: u32, move_name: &str, mv: &mut MoveDef) {
        let is_ex = mv.category == MoveCategory::OverclockSpecial
            || move_name.ends_with("_ex")
            || matches!(
                mv.input_motion,
                InputMotion::Qcf2P
                    | InputMotion::Qcf2K
                    | InputMotion::Qcb2P
                    | InputMotion::Qcb2K
                    | InputMotion::AirQcb2P
                    | InputMotion::AirQcf2K
            );

        // 1. Projectile / hazard / scanline / trap spawns
        if move_name.starts_with("arc_bolt")
            || (fighter_id == 1
                && matches!(mv.input_motion, InputMotion::QcfP | InputMotion::Qcf2P))
        {
            mv.projectile_spawn = if is_ex {
                ProjectileSpawnKind::ArcBoltEx
            } else {
                ProjectileSpawnKind::ArcBolt
            };
        } else if move_name.starts_with("slag_belch")
            || (fighter_id == 3
                && matches!(mv.input_motion, InputMotion::QcfP | InputMotion::Qcf2P))
        {
            mv.projectile_spawn = if is_ex {
                ProjectileSpawnKind::SlagFireEx
            } else {
                ProjectileSpawnKind::SlagFire
            };
        } else if move_name.starts_with("tithe_laser")
            || (fighter_id == 4
                && matches!(mv.input_motion, InputMotion::QcfP | InputMotion::Qcf2P))
        {
            mv.projectile_spawn = if is_ex {
                ProjectileSpawnKind::TitheLaserEx
            } else {
                ProjectileSpawnKind::TitheLaser
            };
        } else if move_name.starts_with("servo_trap")
            || (fighter_id == 4
                && matches!(mv.input_motion, InputMotion::QcbP | InputMotion::Qcb2P))
        {
            mv.projectile_spawn = if is_ex {
                ProjectileSpawnKind::ServoTrapEx
            } else {
                ProjectileSpawnKind::ServoTrap
            };
        }

        // 2. Air special momentum rules
        if move_name.starts_with("synapse_shredder")
            || matches!(
                mv.input_motion,
                InputMotion::AirQcbP | InputMotion::AirQcb2P
            )
        {
            mv.air_behavior = AirMoveBehavior::DiveDescent;
        } else if move_name.starts_with("condemnation")
            || matches!(
                mv.input_motion,
                InputMotion::AirQcfK | InputMotion::AirQcf2K
            )
        {
            mv.air_behavior = AirMoveBehavior::MomentumHalt;
        }

        // 3. Advancing utility / pushbox phase-through specials
        if move_name.starts_with("phase_drift")
            || (fighter_id == 2
                && matches!(mv.input_motion, InputMotion::QcbK | InputMotion::Qcb2K))
        {
            mv.phase_through_pushbox = true;
            if mv.forward_velocity == 0 {
                mv.forward_velocity = if is_ex { 14_500 } else { 12_000 };
            }
        } else if move_name.starts_with("rail_slide") && mv.forward_velocity == 0 {
            mv.forward_velocity = if is_ex { 7_600 } else { 6_400 };
        }
    }

    fn channel_mut(
        m: &mut MoveDef,
        ch: BoxChannel,
    ) -> (&mut [BoxKeyframe; MAX_BOX_KEYFRAMES], &mut u8) {
        match ch {
            BoxChannel::Hit => (&mut m.hitbox_keyframes, &mut m.hitbox_kf_count),
            BoxChannel::Hurt => (&mut m.hurtbox_keyframes, &mut m.hurtbox_kf_count),
            BoxChannel::Push => (&mut m.pushbox_keyframes, &mut m.pushbox_kf_count),
        }
    }

    fn apply_move_kv(
        m: &mut MoveDef,
        name: &mut FixedName,
        k: &str,
        v: &str,
        line_no: usize,
    ) -> Result<(), MovesetParseError> {
        let u = unquote(v);
        match k {
            "move_id" => *name = FixedName::from_str(u),
            "numeric_id" => m.numeric_id = parse_u32(v, line_no)?,
            "category" => m.category = parse_category(u),
            "input_motion" => m.input_motion = parse_motion(u),
            "hit_height" => m.hit_height = parse_hit_height(u),
            "startup_frames" => m.startup_frames = parse_u16(v, line_no)?,
            "active_frames" => m.active_frames = parse_u16(v, line_no)?,
            "recovery_frames" => m.recovery_frames = parse_u16(v, line_no)?,
            "total_frames" => m.total_frames = parse_u16(v, line_no)?,
            "hitstop_frames" => m.hitstop_frames = parse_u16(v, line_no)?,
            "blockstop_frames" => m.blockstop_frames = parse_u16(v, line_no)?,
            "on_hit_adv" => m.on_hit_adv = parse_i16(v, line_no)?,
            "on_block_adv" => m.on_block_adv = parse_i16(v, line_no)?,
            "damage" => m.damage = parse_i32(v, line_no)?,
            "chip_damage" => m.chip_damage = parse_i32(v, line_no)?,
            "hitstun_decay_bps" => m.hitstun_decay_bps = parse_u16(v, line_no)?,
            "overclock_cost_millicells" => m.overclock_cost_millicells = parse_u16(v, line_no)?,
            "overclock_gain_millicells" => m.overclock_gain_millicells = parse_u16(v, line_no)?,
            "penance_cost_millistocks" => m.penance_cost_millistocks = parse_u16(v, line_no)?,
            "penance_gain_millistocks" => m.penance_gain_millistocks = parse_u16(v, line_no)?,
            "armor_hits" => m.armor_hits = parse_u16(v, line_no)?.min(4) as u8,
            "sfx_cue" => m.sfx_cue = parse_sfx_cue(u),
            _ => {}
        }
        Ok(())
    }

    fn strip_comment(line: &str) -> &str {
        let bytes = line.as_bytes();
        let mut quote: u8 = 0;
        let mut escaped = false;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if escaped {
                escaped = false;
                i += 1;
                continue;
            }
            if b == b'\\' && quote == b'"' {
                escaped = true;
            } else if b == b'"' || b == b'\'' {
                if quote == 0 {
                    quote = b;
                } else if quote == b {
                    quote = 0;
                }
            } else if b == b'#' && quote == 0 {
                return &line[..i];
            }
            i += 1;
        }
        line
    }

    fn split_kv(s: &str) -> Option<(&str, &str)> {
        let pos = s.find(':')?;
        let key = s[..pos].trim();
        let val = s[pos + 1..].trim();
        Some((key, val))
    }

    fn unquote(s: &str) -> &str {
        let t = s.trim();
        if t.len() >= 2
            && ((t.starts_with('"') && t.ends_with('"'))
                || (t.starts_with('\'') && t.ends_with('\'')))
        {
            &t[1..t.len() - 1]
        } else {
            t
        }
    }

    fn parse_inline_target_list(
        v: &str,
        out: &mut [FixedName; MAX_CANCEL_TARGETS],
        count: &mut u8,
    ) {
        let trimmed = v.trim();
        if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
            return;
        }
        let inner = trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return;
        }
        for part in inner.split(',') {
            let name = unquote(part.trim());
            if !name.is_empty() && (*count as usize) < MAX_CANCEL_TARGETS {
                out[*count as usize] = FixedName::from_str(name);
                *count += 1;
            }
        }
    }

    fn parse_i32(v: &str, line: usize) -> Result<i32, MovesetParseError> {
        unquote(v)
            .parse::<i32>()
            .map_err(|_| MovesetParseError::InvalidInteger { line })
    }

    fn parse_u32(v: &str, line: usize) -> Result<u32, MovesetParseError> {
        unquote(v)
            .parse::<u32>()
            .map_err(|_| MovesetParseError::InvalidInteger { line })
    }

    fn parse_u16(v: &str, line: usize) -> Result<u16, MovesetParseError> {
        unquote(v)
            .parse::<u16>()
            .map_err(|_| MovesetParseError::InvalidInteger { line })
    }

    fn parse_i16(v: &str, line: usize) -> Result<i16, MovesetParseError> {
        unquote(v)
            .parse::<i16>()
            .map_err(|_| MovesetParseError::InvalidInteger { line })
    }

    fn parse_category(s: &str) -> MoveCategory {
        match s {
            "NORMAL" => MoveCategory::Normal,
            "COMMAND_NORMAL" => MoveCategory::CommandNormal,
            "UNIVERSAL_MACRO" => MoveCategory::UniversalMacro,
            "SPECIAL" => MoveCategory::Special,
            "OVERCLOCK_SPECIAL" => MoveCategory::OverclockSpecial,
            "THROW" => MoveCategory::Throw,
            "SUPER_L1" => MoveCategory::SuperL1,
            "SUPER_L2" => MoveCategory::SuperL2,
            "SUPER_L3" => MoveCategory::SuperL3,
            _ => MoveCategory::Normal,
        }
    }

    fn parse_motion(s: &str) -> InputMotion {
        match s {
            "5_LP" => InputMotion::StandLP,
            "5_MP" => InputMotion::StandMP,
            "5_HP" => InputMotion::StandHP,
            "5_LK" => InputMotion::StandLK,
            "5_MK" => InputMotion::StandMK,
            "5_HK" => InputMotion::StandHK,
            "2_LP" => InputMotion::CrouchLP,
            "2_MP" => InputMotion::CrouchMP,
            "2_HP" => InputMotion::CrouchHP,
            "2_LK" => InputMotion::CrouchLK,
            "2_MK" => InputMotion::CrouchMK,
            "2_HK" => InputMotion::CrouchHK,
            "J_LP" => InputMotion::JumpLP,
            "J_MP" => InputMotion::JumpMP,
            "J_HP" => InputMotion::JumpHP,
            "J_LK" => InputMotion::JumpLK,
            "J_MK" => InputMotion::JumpMK,
            "J_HK" => InputMotion::JumpHK,
            "THROW" => InputMotion::Throw,
            "KINETIC_GUARD" => InputMotion::KineticGuard,
            "PERFECT_DEFLECT" => InputMotion::PerfectDeflect,
            "SURGE_DASH_RAW" => InputMotion::SurgeDashRaw,
            "SURGE_DASH_CANCEL" => InputMotion::SurgeDashCancel,
            "BREACH_IMPACT" => InputMotion::BreachImpact,
            "236_P" => InputMotion::QcfP,
            "236_K" => InputMotion::QcfK,
            "236_2P" => InputMotion::Qcf2P,
            "236_2K" => InputMotion::Qcf2K,
            "623_P" => InputMotion::DpP,
            "623_K" => InputMotion::DpK,
            "623_2P" => InputMotion::Dp2P,
            "623_2K" => InputMotion::Dp2K,
            "214_P" => InputMotion::QcbP,
            "214_K" => InputMotion::QcbK,
            "214_2P" => InputMotion::Qcb2P,
            "214_2K" => InputMotion::Qcb2K,
            "360_P" => InputMotion::SpdP,
            "360_2P" => InputMotion::Spd2P,
            "AIR_214_P" => InputMotion::AirQcbP,
            "AIR_214_2P" => InputMotion::AirQcb2P,
            "AIR_236_K" => InputMotion::AirQcfK,
            "AIR_236_2K" => InputMotion::AirQcf2K,
            "236236_P" => InputMotion::DoubleQcfP,
            "236236_K" => InputMotion::DoubleQcfK,
            "214214_P" => InputMotion::DoubleQcbP,
            "214214_K" => InputMotion::DoubleQcbK,
            _ => InputMotion::None,
        }
    }

    fn parse_hit_height(s: &str) -> HitHeight {
        match s {
            "HIGH" => HitHeight::High,
            "MID" => HitHeight::Mid,
            "LOW" => HitHeight::Low,
            "THROW" => HitHeight::Throw,
            "UNBLOCKABLE" => HitHeight::Unblockable,
            "NONE" => HitHeight::None,
            _ => HitHeight::Mid,
        }
    }

    fn parse_invuln_kind(s: &str) -> InvulnKind {
        match s {
            "FULL" => InvulnKind::Full,
            "STRIKE" => InvulnKind::Strike,
            "PROJECTILE" => InvulnKind::Projectile,
            "THROW" => InvulnKind::Throw,
            "ANTI_AIR" => InvulnKind::AntiAir,
            _ => InvulnKind::None,
        }
    }

    fn parse_sfx_cue(s: &str) -> SfxCueId {
        match s {
            "WhooshLight" => SfxCueId::WhooshLight,
            "WhooshMedium" => SfxCueId::WhooshMedium,
            "WhooshHeavy" => SfxCueId::WhooshHeavy,
            "HitLight" => SfxCueId::HitLight,
            "HitMedium" => SfxCueId::HitMedium,
            "HitHeavy" => SfxCueId::HitHeavy,
            "CounterHit" => SfxCueId::CounterHit,
            "BlockLight" => SfxCueId::BlockLight,
            "BlockHeavy" => SfxCueId::BlockHeavy,
            "ThrowConnect" => SfxCueId::ThrowConnect,
            "ThrowTech" => SfxCueId::ThrowTech,
            "KineticGuardHum" => SfxCueId::KineticGuardHum,
            "PerfectDeflectClang" => SfxCueId::PerfectDeflectClang,
            "SurgeDashBurst" => SfxCueId::SurgeDashBurst,
            "BreachImpactCharge" => SfxCueId::BreachImpactCharge,
            "BreachImpactConnect" => SfxCueId::BreachImpactConnect,
            "MeltdownAlarm" => SfxCueId::MeltdownAlarm,
            "MeltdownSteamLoop" => SfxCueId::MeltdownSteamLoop,
            "SuperActivateL1" => SfxCueId::SuperActivateL1,
            "SuperActivateL2" => SfxCueId::SuperActivateL2,
            "SuperActivateL3" => SfxCueId::SuperActivateL3,
            "FootstepMetal" => SfxCueId::FootstepMetal,
            "RoundAnnounce" => SfxCueId::RoundAnnounce,
            _ => SfxCueId::HitMedium,
        }
    }
}
