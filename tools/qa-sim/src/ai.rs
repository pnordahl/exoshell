//! Deterministic tiered CPU behavior trees (`Rookie` through `Grandmaster`) for `WS7`.
//!
//! Strictly adheres to PENANCE determinism rules:
//! - Zero floating-point arithmetic (`#![deny(clippy::float_arithmetic)]`)
//! - Zero OS entropy or wall-clock access (pure SplitMix64 seeded PRNG)
//! - Zero per-tick heap allocations (`CpuAgent` is a flat `Copy` struct)
//! - Archetype-aware tactical branches for all 4 vertical-slice fighters
//!   (`vex-09`, `sister-null`, `kiln-4`, `archivist-kane`)

use penance_contracts::{
    FIXED_ONE, FacingDirection, Fnv1a64, InputPacket, MAX_FIGHTERS, OVERCLOCK_CELL_MILLI,
    PENANCE_STOCK_MILLI, SfxCueId, input_bits, universal_action,
};
use sim_core::{
    FighterMoveset, GameState, HitHeight, InputMotion, MoveCategory, NO_MOVE_INDEX,
    STAGE_HALF_WIDTH_FIXED, sim_action, step_with_movesets,
};

/// Maximum frames in a queued facing-relative multi-frame motion sequence.
const MAX_MOTION_QUEUE: usize = 12;

/// Deterministic 64-bit SplitMix64 mixing step (zero floats, zero OS entropy).
#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Five competitive CPU difficulty tiers from `Rookie` to `Grandmaster`.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CpuTier {
    /// Entry-level CPU: slow reactions, minimal blocking, no anti-airs/techs/cancels.
    Rookie = 0,
    /// Developing CPU: basic guard, occasional specials and L1 supers, simple spacing.
    Acolyte = 1,
    /// Intermediate CPU: solid defense, anti-airs, throw techs, basic cancels & Overclock.
    Veteran = 2,
    /// Advanced CPU: fast reactions, frame traps, whiff punishes, Perfect Deflect, safe meter use.
    Master = 3,
    /// Tournament-caliber CPU: frame-sharp defense, optimal spacing, Critical Rite, Corner Meltdown Breach.
    Grandmaster = 4,
}

impl CpuTier {
    /// Complete ordered progression from `Rookie` to `Grandmaster`.
    pub const ALL: &'static [Self] = &[
        Self::Rookie,
        Self::Acolyte,
        Self::Veteran,
        Self::Master,
        Self::Grandmaster,
    ];

    /// Canonical lowercase tier identifier for CLI flags and telemetry reports.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rookie => "rookie",
            Self::Acolyte => "acolyte",
            Self::Veteran => "veteran",
            Self::Master => "master",
            Self::Grandmaster => "grandmaster",
        }
    }

    /// Parse a tier name (case-insensitive; accepts `"initiate"` as an alias for `Acolyte`).
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rookie" | "0" => Some(Self::Rookie),
            "acolyte" | "initiate" | "1" => Some(Self::Acolyte),
            "veteran" | "2" => Some(Self::Veteran),
            "master" | "3" => Some(Self::Master),
            "grandmaster" | "gm" | "4" => Some(Self::Grandmaster),
            _ => None,
        }
    }

    /// Fixed-point integer behavior parameters (`0..=10_000` basis points) for this tier.
    #[inline]
    pub const fn profile(self) -> TierProfile {
        match self {
            Self::Rookie => TierProfile {
                reaction_delay_frames: 18,
                guard_rate_bps: 1_800,
                high_low_accuracy_bps: 3_000,
                perfect_deflect_bps: 0,
                anti_air_bps: 0,
                throw_tech_bps: 0,
                cancel_confirm_bps: 500,
                whiff_punish_bps: 0,
                special_rate_bps: 1_500,
                throw_rate_bps: 800,
                overclock_spend_bps: 0,
                super_spend_bps: 0,
                frame_trap_bps: 0,
                idle_hesitation_bps: 4_200,
                min_overclock_reserve: 6_000,
            },
            Self::Acolyte => TierProfile {
                reaction_delay_frames: 12,
                guard_rate_bps: 4_800,
                high_low_accuracy_bps: 5_500,
                perfect_deflect_bps: 400,
                anti_air_bps: 2_200,
                throw_tech_bps: 1_800,
                cancel_confirm_bps: 2_800,
                whiff_punish_bps: 2_000,
                special_rate_bps: 3_200,
                throw_rate_bps: 1_800,
                overclock_spend_bps: 1_800,
                super_spend_bps: 3_500,
                frame_trap_bps: 1_200,
                idle_hesitation_bps: 2_400,
                min_overclock_reserve: 1_000,
            },
            Self::Veteran => TierProfile {
                reaction_delay_frames: 8,
                guard_rate_bps: 7_200,
                high_low_accuracy_bps: 7_400,
                perfect_deflect_bps: 1_500,
                anti_air_bps: 5_800,
                throw_tech_bps: 4_800,
                cancel_confirm_bps: 5_800,
                whiff_punish_bps: 5_200,
                special_rate_bps: 5_000,
                throw_rate_bps: 2_600,
                overclock_spend_bps: 4_200,
                super_spend_bps: 6_800,
                frame_trap_bps: 4_000,
                idle_hesitation_bps: 1_100,
                min_overclock_reserve: 1_500,
            },
            Self::Master => TierProfile {
                reaction_delay_frames: 4,
                guard_rate_bps: 8_800,
                high_low_accuracy_bps: 9_000,
                perfect_deflect_bps: 3_200,
                anti_air_bps: 8_400,
                throw_tech_bps: 7_400,
                cancel_confirm_bps: 8_200,
                whiff_punish_bps: 8_000,
                special_rate_bps: 6_600,
                throw_rate_bps: 3_200,
                overclock_spend_bps: 6_200,
                super_spend_bps: 8_800,
                frame_trap_bps: 7_000,
                idle_hesitation_bps: 400,
                min_overclock_reserve: 2_000,
            },
            Self::Grandmaster => TierProfile {
                reaction_delay_frames: 2,
                guard_rate_bps: 9_600,
                high_low_accuracy_bps: 9_700,
                perfect_deflect_bps: 5_000,
                anti_air_bps: 9_500,
                throw_tech_bps: 8_800,
                cancel_confirm_bps: 9_600,
                whiff_punish_bps: 9_400,
                special_rate_bps: 7_800,
                throw_rate_bps: 3_600,
                overclock_spend_bps: 7_600,
                super_spend_bps: 9_800,
                frame_trap_bps: 8_800,
                idle_hesitation_bps: 100,
                min_overclock_reserve: 2_000,
            },
        }
    }
}

/// Integer-only behavior tree profile for a CPU tier (`0..=10_000` basis points).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TierProfile {
    /// Minimum opponent-action frames before reactive defense/anti-air fires.
    pub reaction_delay_frames: u8,
    /// Probability (bps) of guarding an incoming threat in range.
    pub guard_rate_bps: u16,
    /// Probability (bps) of choosing the right crouch/stand guard height vs low/overhead.
    pub high_low_accuracy_bps: u16,
    /// Probability (bps) of timing a 2-frame Perfect Deflect against an imminent strike.
    pub perfect_deflect_bps: u16,
    /// Probability (bps) of executing an anti-air against an airborne opponent.
    pub anti_air_bps: u16,
    /// Probability (bps) of teching a throw during the 9-frame tech window.
    pub throw_tech_bps: u16,
    /// Probability (bps) of hit-confirming normal -> special / super / Surge Dash cancel.
    pub cancel_confirm_bps: u16,
    /// Probability (bps) of punishing opponent whiff/recovery frames or System Lockout.
    pub whiff_punish_bps: u16,
    /// Probability (bps) of using archetype specials in appropriate spacing.
    pub special_rate_bps: u16,
    /// Probability (bps) of mixing throws / command grabs at point-blank range.
    pub throw_rate_bps: u16,
    /// Probability (bps) of spending Overclock cells (EX, Surge Dash, Breach Impact).
    pub overclock_spend_bps: u16,
    /// Probability (bps) of spending stocked Penance Super meters (L1/L2/L3).
    pub super_spend_bps: u16,
    /// Probability (bps) of executing staggered frame-trap pressure on block.
    pub frame_trap_bps: u16,
    /// Probability (bps) of neutral hesitation/dropping momentum.
    pub idle_hesitation_bps: u16,
    /// Minimum Overclock milli-cells to keep in reserve (avoiding self-Meltdown unless lethal).
    pub min_overclock_reserve: u16,
}

/// Identifies which Behavior Tree branch selected the input on the current frame.
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum BehaviorNodeKind {
    /// Waiting / neutral idle or locked in stun/hitstop.
    #[default]
    NeutralWait = 0,
    /// Executing a queued multi-frame motion (e.g. `236P`, `623P`, `360P`, `236236P`).
    MotionSequence = 1,
    /// Reacting inside the 9-frame throw tech window (`LP+LK`).
    ThrowTech = 2,
    /// Timing a 2-frame Perfect Deflect (`MP+MK`).
    PerfectDeflect = 3,
    /// Blocking an incoming high/mid/low threat or holding Kinetic Guard.
    GuardDefense = 4,
    /// Anti-airing an approaching airborne opponent (`623P` / `2HP`).
    AntiAir = 5,
    /// Hit-confirming or canceling an active normal into a special, super, or Surge Dash.
    HitConfirmCancel = 6,
    /// Punishing cornered Meltdown defender with Breach Impact for 82f System Lockout.
    CornerMeltdownBreach = 7,
    /// Punishing opponent recovery or System Lockout / dizzy state.
    WhiffPunish = 8,
    /// Executing an airborne special (`Air 214P` / `Air 236K`) or jump-in normal.
    AirOffense = 9,
    /// Deliberate stagger pause before launching a frame-trap follow-up.
    FrameTrapStagger = 10,
    /// Close-range pressure (fast normals, low/mid mix, throws, command grabs, Phase Drift).
    ClosePressure = 11,
    /// Mid-range footsie pokes and advancing specials.
    MidFootsies = 12,
    /// Long-range projectile / laser / trap zoning.
    ZoningSpecial = 13,
    /// Advancing movement (walk, forward dash, Surge Dash, jump-in) to close space.
    Approach = 14,
}

/// Flat POD deterministic Behavior Tree CPU agent (zero heap allocations).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CpuAgent {
    /// Active difficulty tier (`Rookie`..=`Grandmaster`).
    pub tier: CpuTier,
    /// Controlled player slot (`0` = P1, `1` = P2).
    pub player_index: u8,
    /// Deterministic SplitMix64 PRNG state.
    rng_state: u64,
    /// Facing-relative motion button queue.
    motion_queue: [u16; MAX_MOTION_QUEUE],
    /// Number of valid entries in `motion_queue`.
    motion_len: u8,
    /// Current read cursor into `motion_queue`.
    motion_pos: u8,
    /// Last observed opponent action ID (for reaction delay tracking).
    last_opp_action: u32,
    /// Consecutive frames opponent has been in `last_opp_action`.
    opp_action_seen_frames: u16,
    /// Remaining frames to hold defensive guard.
    guard_hold_frames: u8,
    /// Non-zero when holding crouching guard (`Down + Back`).
    guard_crouch: u8,
    /// Remaining stagger delay frames before launching a frame-trap button.
    stagger_frames: u8,
    /// Follow-up button queued after `stagger_frames` reaches zero.
    stagger_followup: u16,
    /// Short neutral commitment timer to prevent 1-frame walk jitter.
    move_commit_frames: u8,
    /// Committed movement buttons (`RIGHT`, `LEFT`, `DOWN`, or `0`).
    move_commit_buttons: u16,
    /// Last Behavior Tree node that fired (exposed for testing & telemetry).
    pub last_node: BehaviorNodeKind,
}

impl CpuAgent {
    /// Construct a fresh deterministic `CpuAgent` for `player_index` (`0` or `1`).
    pub const fn new(tier: CpuTier, player_index: u8, seed: u64, fighter_id: u32) -> Self {
        let init_seed = splitmix64(
            seed ^ ((player_index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15))
                ^ ((tier as u64).wrapping_mul(0x517c_c1b7_2722_0a95))
                ^ ((fighter_id as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)),
        );
        Self {
            tier,
            player_index,
            rng_state: init_seed,
            motion_queue: [0; MAX_MOTION_QUEUE],
            motion_len: 0,
            motion_pos: 0,
            last_opp_action: universal_action::IDLE,
            opp_action_seen_frames: 0,
            guard_hold_frames: 0,
            guard_crouch: 0,
            stagger_frames: 0,
            stagger_followup: 0,
            move_commit_frames: 0,
            move_commit_buttons: 0,
            last_node: BehaviorNodeKind::NeutralWait,
        }
    }

    /// Reset transient round state while advancing the deterministic PRNG deterministically.
    pub fn reset_for_round(&mut self, round_number: u8) {
        self.rng_state = splitmix64(self.rng_state ^ u64::from(round_number));
        self.clear_motion_queue();
        self.last_opp_action = universal_action::IDLE;
        self.opp_action_seen_frames = 0;
        self.guard_hold_frames = 0;
        self.guard_crouch = 0;
        self.stagger_frames = 0;
        self.stagger_followup = 0;
        self.move_commit_frames = 0;
        self.move_commit_buttons = 0;
        self.last_node = BehaviorNodeKind::NeutralWait;
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.rng_state = splitmix64(self.rng_state);
        self.rng_state
    }

    /// Roll a deterministic basis-point check (`0..10_000 < chance_bps`).
    #[inline]
    fn roll_bps(&mut self, chance_bps: u16) -> bool {
        if chance_bps == 0 {
            return false;
        }
        if chance_bps >= 10_000 {
            return true;
        }
        (self.next_u64() % 10_000) < u64::from(chance_bps)
    }

    #[inline]
    fn clear_motion_queue(&mut self) {
        self.motion_len = 0;
        self.motion_pos = 0;
    }

    #[inline]
    fn queue_motion(&mut self, steps: &[u16]) {
        let len = steps.len().min(MAX_MOTION_QUEUE);
        let mut i = 0;
        while i < len {
            self.motion_queue[i] = steps[i];
            i += 1;
        }
        self.motion_len = len as u8;
        self.motion_pos = 0;
    }

    #[inline]
    fn pop_motion(&mut self) -> Option<u16> {
        if self.motion_pos < self.motion_len {
            let b = self.motion_queue[self.motion_pos as usize];
            self.motion_pos += 1;
            if self.motion_pos >= self.motion_len {
                self.clear_motion_queue();
            }
            Some(b)
        } else {
            None
        }
    }

    /// Evaluate the priority Behavior Tree for the next simulation frame (`state.frame_number + 1`).
    ///
    /// Strictly zero heap allocations and zero floating-point operations.
    pub fn next_input(
        &mut self,
        state: &GameState,
        self_ms: &FighterMoveset,
        opp_ms: &FighterMoveset,
    ) -> InputPacket {
        let next_frame = state.frame_number.saturating_add(1);
        let idx = (self.player_index as usize).min(MAX_FIGHTERS - 1);
        let opp_idx = 1 - idx;
        let me = &state.fighters[idx];
        let opp = &state.fighters[opp_idx];
        let profile = self.tier.profile();

        // Track opponent action age for deterministic reaction delay modeling.
        if opp.action_id == self.last_opp_action {
            self.opp_action_seen_frames = self.opp_action_seen_frames.saturating_add(1);
        } else {
            self.last_opp_action = opp.action_id;
            self.opp_action_seen_frames = 1;
        }

        let (fwd, back) = facing_dirs(me.facing);
        let dx = me.position.x.abs_diff(opp.position.x);

        // If KO'd, emit neutral.
        if me.action_id == sim_action::KO || opp.action_id == sim_action::KO {
            self.clear_motion_queue();
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 1: Throw Tech Reaction (9-frame window in THROWN state)
        // ------------------------------------------------------------------
        if me.action_id == sim_action::THROWN && me.throw_tech_timer > 0 {
            self.clear_motion_queue();
            if me.throw_tech_timer <= 7 && self.roll_bps(profile.throw_tech_bps) {
                self.last_node = BehaviorNodeKind::ThrowTech;
                return InputPacket::new(next_frame, self.player_index, input_bits::MACRO_THROW);
            }
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // Clear stale motion queue if struck or knocked down.
        if me.action_id == universal_action::HITSTUN
            || me.action_id == universal_action::KNOCKDOWN
            || me.action_id == universal_action::SYSTEM_LOCKOUT
        {
            self.clear_motion_queue();
            self.stagger_frames = 0;
            // Hold guard on wakeup for higher tiers so we don't eat free meaties.
            if me.stun_remaining <= 4 && self.roll_bps(profile.guard_rate_bps) {
                self.last_node = BehaviorNodeKind::GuardDefense;
                return InputPacket::new(next_frame, self.player_index, back | input_bits::DOWN);
            }
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 2: Active Multi-Frame Motion Queue Sequence
        // ------------------------------------------------------------------
        if let Some(bits) = self.pop_motion() {
            self.last_node = BehaviorNodeKind::MotionSequence;
            return InputPacket::new(next_frame, self.player_index, bits);
        }

        // ------------------------------------------------------------------
        // BT Branch 3: Hit-Confirm / Special / Super / Surge Dash Cancel
        // ------------------------------------------------------------------
        if me.current_move_index != NO_MOVE_INDEX
            && me.hitstop_remaining == 0
            && (me.move_hit_state == 1 || me.move_hit_state == 2)
            && let Some(cur_mv) = self_ms.get_move(me.current_move_index)
        {
            let on_hit = me.move_hit_state == 1;
            if on_hit && self.roll_bps(profile.cancel_confirm_bps) {
                // Prefer L3/L1 Super cancel if stocked and opponent HP is low or Master+.
                if self.can_spend_super(me, opp, 3 * PENANCE_STOCK_MILLI, profile)
                    && let Some(super_idx) = self_ms.find_by_category(MoveCategory::SuperL3)
                    && cur_mv.can_cancel_into(me.action_frame, 1, super_idx)
                {
                    let motion = self_ms.moves[super_idx as usize].input_motion;
                    if let Some(first) = self.enqueue_input_motion(motion, fwd, back) {
                        self.last_node = BehaviorNodeKind::HitConfirmCancel;
                        return InputPacket::new(next_frame, self.player_index, first);
                    }
                }
                // Or Rekka / Special cancel (including Sister Null's 236P/236K overhead/low rekka branch).
                if let Some(target_motion) =
                    pick_cancel_target_motion(cur_mv, self_ms, me, profile, self.next_u64())
                    && let Some(first) = self.enqueue_input_motion(target_motion, fwd, back)
                {
                    self.last_node = BehaviorNodeKind::HitConfirmCancel;
                    return InputPacket::new(next_frame, self.player_index, first);
                }
                // Or Surge Dash Cancel (3 cells) when safely above Overclock reserve.
                if me.in_meltdown == 0
                    && me.overclock_millicells >= 3 * OVERCLOCK_CELL_MILLI + 1_000
                    && cur_mv.can_surge_dash_cancel(me.action_frame, 1)
                    && self.roll_bps(profile.overclock_spend_bps)
                {
                    self.last_node = BehaviorNodeKind::HitConfirmCancel;
                    return InputPacket::new(next_frame, self.player_index, input_bits::MACRO_DASH);
                }
            } else if !on_hit
                && me.position.y <= 0
                && self.roll_bps(profile.frame_trap_bps)
                && self.stagger_frames == 0
            {
                // On block: if a Rekka/special follow-up cancel is available (e.g. Sister Null
                // Apostasy Rekka low/overhead branch), mix into it; otherwise queue a 2f stagger.
                if cur_mv.category == MoveCategory::Special
                    && let Some(target_motion) =
                        pick_cancel_target_motion(cur_mv, self_ms, me, profile, self.next_u64())
                    && let Some(first) = self.enqueue_input_motion(target_motion, fwd, back)
                {
                    self.last_node = BehaviorNodeKind::HitConfirmCancel;
                    return InputPacket::new(next_frame, self.player_index, first);
                }
                self.stagger_frames = 2;
                self.stagger_followup = if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
                    input_bits::MP
                } else {
                    input_bits::LP
                };
            }
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 4: Defensive Guard / Perfect Deflect Sequence
        // ------------------------------------------------------------------
        let opp_mv = opp_ms.get_move(opp.current_move_index);
        let opp_is_threatening = opp_mv.is_some_and(|mv| {
            let active_end = u32::from(mv.startup_frames) + u32::from(mv.active_frames);
            opp.action_frame <= active_end + 1 && dx <= threat_range_for_move(mv)
        });

        let reacted = self.opp_action_seen_frames >= u16::from(profile.reaction_delay_frames);

        if me.position.y <= 0
            && (me.is_actionable_grounded()
                || me.action_id == universal_action::BLOCK_HIGH
                || me.action_id == universal_action::BLOCK_LOW
                || me.action_id == universal_action::KINETIC_GUARD)
        {
            if opp_is_threatening && reacted {
                let mv = opp_mv.expect("checked is_some");
                let frames_to_active =
                    u32::from(mv.startup_frames).saturating_sub(opp.action_frame);

                // 4a. Perfect Deflect on imminent non-throw, non-unblockable strike.
                if mv.hit_height != HitHeight::Throw
                    && mv.hit_height != HitHeight::Unblockable
                    && frames_to_active <= 1
                    && me.in_meltdown == 0
                    && me.overclock_millicells >= OVERCLOCK_CELL_MILLI
                    && me.action_id != universal_action::KINETIC_GUARD
                    && self.roll_bps(profile.perfect_deflect_bps)
                {
                    self.last_node = BehaviorNodeKind::PerfectDeflect;
                    return InputPacket::new(
                        next_frame,
                        self.player_index,
                        input_bits::MACRO_PARRY,
                    );
                }

                // 4b. Standard High/Low Guard (or crouch-block default).
                if mv.hit_height != HitHeight::Throw && self.roll_bps(profile.guard_rate_bps) {
                    let is_overhead = mv.is_overhead()
                        || (matches!(
                            mv.category,
                            MoveCategory::Special | MoveCategory::OverclockSpecial
                        ) && mv.hit_height == HitHeight::High);
                    let want_crouch = if self.roll_bps(profile.high_low_accuracy_bps) {
                        if is_overhead {
                            false
                        } else {
                            mv.hit_height == HitHeight::Low || opp.position.y <= 0
                        }
                    } else {
                        // Lower tiers occasionally guess wrong on high/low mixups.
                        (self.next_u64() & 1) == 0
                    };
                    self.guard_hold_frames = 6;
                    self.guard_crouch = u8::from(want_crouch);
                    let guard_bits = if want_crouch {
                        back | input_bits::DOWN
                    } else {
                        back
                    };
                    self.last_node = BehaviorNodeKind::GuardDefense;
                    return InputPacket::new(next_frame, self.player_index, guard_bits);
                }
            } else if self.guard_hold_frames > 0 {
                self.guard_hold_frames -= 1;
                if opp.is_attacking() || me.stun_remaining > 0 {
                    let guard_bits = if self.guard_crouch != 0 {
                        back | input_bits::DOWN
                    } else {
                        back
                    };
                    self.last_node = BehaviorNodeKind::GuardDefense;
                    return InputPacket::new(next_frame, self.player_index, guard_bits);
                }
                self.guard_hold_frames = 0;
            }
        }

        // ------------------------------------------------------------------
        // BT Branch 5: Surge Dash Early Normal Cancel (+4f buff)
        // ------------------------------------------------------------------
        if me.dash_timer > 0 && me.dash_kind == 3 && me.action_frame >= 6 && dx <= 115_000 {
            let btn = if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
                input_bits::MP
            } else {
                input_bits::LP
            };
            self.last_node = BehaviorNodeKind::ClosePressure;
            return InputPacket::new(next_frame, self.player_index, btn);
        }

        // ------------------------------------------------------------------
        // BT Branch 6: Airborne Offense (Air Specials & Jump-in Normals)
        // ------------------------------------------------------------------
        if me.position.y > 0 && me.current_move_index == NO_MOVE_INDEX {
            // Descending or near apex -> throw air special (min height 0.4u = 26_214) or jump-in normal.
            if me.velocity.y <= 4_000 && dx <= 210_000 {
                // Sister Null: Air 214P (Synapse Shredder)
                if me.position.y >= 26_214
                    && self_ms.find_by_motion(InputMotion::AirQcbP).is_some()
                    && self.roll_bps(profile.special_rate_bps)
                    && let Some(first) = self.enqueue_input_motion(InputMotion::AirQcbP, fwd, back)
                {
                    self.last_node = BehaviorNodeKind::AirOffense;
                    return InputPacket::new(next_frame, self.player_index, first);
                }
                // Archivist Kane: Air 236K (Condemnation)
                if me.position.y >= 26_214
                    && self_ms.find_by_motion(InputMotion::AirQcfK).is_some()
                    && self.roll_bps(profile.special_rate_bps)
                    && let Some(first) = self.enqueue_input_motion(InputMotion::AirQcfK, fwd, back)
                {
                    self.last_node = BehaviorNodeKind::AirOffense;
                    return InputPacket::new(next_frame, self.player_index, first);
                }
                // Jumping normal
                if dx <= 125_000 {
                    let air_btn = if self_ms.find_by_motion(InputMotion::JumpMK).is_some() {
                        input_bits::MK
                    } else if self_ms.find_by_motion(InputMotion::JumpHP).is_some() {
                        input_bits::HP
                    } else if self_ms.find_by_motion(InputMotion::JumpHK).is_some() {
                        input_bits::HK
                    } else {
                        input_bits::LP
                    };
                    self.last_node = BehaviorNodeKind::AirOffense;
                    return InputPacket::new(next_frame, self.player_index, air_btn);
                }
            }
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // Wait if not grounded actionable.
        if !me.is_actionable_grounded() {
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 7: Staggered Frame-Trap Follow-Up Execution
        // ------------------------------------------------------------------
        if self.stagger_frames > 0 {
            self.stagger_frames -= 1;
            if self.stagger_frames == 0 && dx <= 110_000 {
                let btn = self.stagger_followup;
                self.stagger_followup = 0;
                self.last_node = BehaviorNodeKind::FrameTrapStagger;
                return InputPacket::new(next_frame, self.player_index, btn);
            }
            self.last_node = BehaviorNodeKind::FrameTrapStagger;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 8: Anti-Air Sequence (Opponent Airborne in Threat Range)
        // ------------------------------------------------------------------
        if opp.position.y > 24_000
            && dx <= 145_000
            && reacted
            && self.roll_bps(profile.anti_air_bps)
        {
            // Prefer EX DP or DP anti-air if available, else 2HP or 5MP.
            if self.can_spend_overclock(me, opp, 2 * OVERCLOCK_CELL_MILLI, profile)
                && self_ms.find_by_motion(InputMotion::Dp2P).is_some()
                && let Some(first) = self.enqueue_input_motion(InputMotion::Dp2P, fwd, back)
            {
                self.last_node = BehaviorNodeKind::AntiAir;
                return InputPacket::new(next_frame, self.player_index, first);
            }
            if self_ms.find_by_motion(InputMotion::DpP).is_some()
                && let Some(first) = self.enqueue_input_motion(InputMotion::DpP, fwd, back)
            {
                self.last_node = BehaviorNodeKind::AntiAir;
                return InputPacket::new(next_frame, self.player_index, first);
            }
            if self_ms.find_by_motion(InputMotion::CrouchHP).is_some() {
                self.last_node = BehaviorNodeKind::AntiAir;
                return InputPacket::new(
                    next_frame,
                    self.player_index,
                    input_bits::DOWN | input_bits::HP,
                );
            }
            if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
                self.last_node = BehaviorNodeKind::AntiAir;
                return InputPacket::new(next_frame, self.player_index, input_bits::MP);
            }
        }

        // ------------------------------------------------------------------
        // BT Branch 9: Corner Meltdown Breach Impact (82f System Lockout)
        // ------------------------------------------------------------------
        let opp_cornered = opp.position.x.abs() >= STAGE_HALF_WIDTH_FIXED - 98_304;
        if opp.in_meltdown != 0
            && opp_cornered
            && dx <= 115_000
            && me.in_meltdown == 0
            && me.overclock_millicells >= OVERCLOCK_CELL_MILLI
            && self_ms.find_by_motion(InputMotion::BreachImpact).is_some()
            && self.roll_bps(profile.whiff_punish_bps)
        {
            self.last_node = BehaviorNodeKind::CornerMeltdownBreach;
            return InputPacket::new(next_frame, self.player_index, input_bits::MACRO_BREACH);
        }

        // ------------------------------------------------------------------
        // BT Branch 10: Whiff-Punish / System Lockout / Super Finisher
        // ------------------------------------------------------------------
        let opp_recovering = opp_mv.is_some_and(|mv| {
            opp.action_frame > u32::from(mv.startup_frames) + u32::from(mv.active_frames)
        });
        let opp_vulnerable = opp.action_id == universal_action::SYSTEM_LOCKOUT || opp_recovering;

        if opp_vulnerable && dx <= 140_000 && self.roll_bps(profile.whiff_punish_bps) {
            // Level 3 Execution Rite (especially Critical Rite below 25% HP!).
            if self.can_spend_super(me, opp, 3 * PENANCE_STOCK_MILLI, profile)
                && let Some(idx_l3) = self_ms.find_by_category(MoveCategory::SuperL3)
                && let Some(first) = self.enqueue_input_motion(
                    self_ms.moves[idx_l3 as usize].input_motion,
                    fwd,
                    back,
                )
            {
                self.last_node = BehaviorNodeKind::WhiffPunish;
                return InputPacket::new(next_frame, self.player_index, first);
            }
            // Level 1 Redline Protocol punish.
            if self.can_spend_super(me, opp, PENANCE_STOCK_MILLI, profile)
                && let Some(idx_l1) = self_ms.find_by_category(MoveCategory::SuperL1)
                && let Some(first) = self.enqueue_input_motion(
                    self_ms.moves[idx_l1 as usize].input_motion,
                    fwd,
                    back,
                )
            {
                self.last_node = BehaviorNodeKind::WhiffPunish;
                return InputPacket::new(next_frame, self.player_index, first);
            }
            // Fast grounded punish normal.
            let punish_btn = pick_fast_normal_button(self_ms, dx);
            self.last_node = BehaviorNodeKind::WhiffPunish;
            return InputPacket::new(next_frame, self.player_index, punish_btn);
        }

        // ------------------------------------------------------------------
        // BT Branch 11: Neutral Hesitation (prominent in Rookie / Acolyte)
        // ------------------------------------------------------------------
        if self.move_commit_frames > 0 {
            self.move_commit_frames -= 1;
            self.last_node = if self.move_commit_buttons == 0 {
                BehaviorNodeKind::NeutralWait
            } else {
                BehaviorNodeKind::Approach
            };
            return InputPacket::new(next_frame, self.player_index, self.move_commit_buttons);
        }

        if self.roll_bps(profile.idle_hesitation_bps) {
            self.move_commit_frames = 5;
            self.move_commit_buttons = 0;
            self.last_node = BehaviorNodeKind::NeutralWait;
            return InputPacket::new(next_frame, self.player_index, 0);
        }

        // ------------------------------------------------------------------
        // BT Branch 12: Archetype-Aware Spacing Selector (Close / Mid / Far)
        // ------------------------------------------------------------------
        if dx <= 85_000 {
            // CLOSE RANGE (<= 1.30 units)
            let bits = self.select_close_range_action(me, opp, self_ms, fwd, back, profile);
            return InputPacket::new(next_frame, self.player_index, bits);
        }

        if dx <= 195_000 {
            // MID RANGE (1.30..=2.98 units)
            let bits = self.select_mid_range_action(me, opp, self_ms, fwd, back, profile);
            return InputPacket::new(next_frame, self.player_index, bits);
        }

        // FAR RANGE (> 2.98 units)
        let bits = self.select_far_range_action(me, opp, self_ms, fwd, back, profile);
        InputPacket::new(next_frame, self.player_index, bits)
    }

    fn select_close_range_action(
        &mut self,
        me: &sim_core::FighterState,
        opp: &sim_core::FighterState,
        self_ms: &FighterMoveset,
        fwd: u16,
        back: u16,
        profile: TierProfile,
    ) -> u16 {
        // Kiln-4 (Grappler): prioritize 360P Smelter Press command throw when opp isn't throw-invuln!
        if self_ms.fighter_id == 3
            && !opp.is_throw_invulnerable()
            && self_ms.find_by_motion(InputMotion::SpdP).is_some()
            && self.roll_bps(profile.throw_rate_bps.saturating_add(1_800))
            && let Some(first) = self.enqueue_input_motion(InputMotion::SpdP, fwd, back)
        {
            self.last_node = BehaviorNodeKind::ClosePressure;
            return first;
        }

        // Normal throw mixup when defender is not throw-invulnerable.
        if !opp.is_throw_invulnerable()
            && self_ms.find_by_motion(InputMotion::Throw).is_some()
            && self.roll_bps(profile.throw_rate_bps)
        {
            self.last_node = BehaviorNodeKind::ClosePressure;
            return input_bits::MACRO_THROW;
        }

        // Level 1/2/3 Super spend at close range if opponent isn't blocking and HP low.
        if opp.action_id != universal_action::BLOCK_HIGH
            && opp.action_id != universal_action::BLOCK_LOW
            && self.can_spend_super(me, opp, PENANCE_STOCK_MILLI, profile)
            && self.roll_bps(profile.super_spend_bps / 3)
        {
            let super_cat = if me.penance_millistocks >= 3 * PENANCE_STOCK_MILLI
                && self_ms.find_by_category(MoveCategory::SuperL3).is_some()
            {
                MoveCategory::SuperL3
            } else if me.penance_millistocks >= 2 * PENANCE_STOCK_MILLI
                && self_ms.find_by_category(MoveCategory::SuperL2).is_some()
            {
                MoveCategory::SuperL2
            } else {
                MoveCategory::SuperL1
            };
            if let Some(s_idx) = self_ms.find_by_category(super_cat)
                && let Some(first) =
                    self.enqueue_input_motion(self_ms.moves[s_idx as usize].input_motion, fwd, back)
            {
                self.last_node = BehaviorNodeKind::ClosePressure;
                return first;
            }
        }

        // Sister Null Phase Drift mixup (214K) or Apostasy Rekka (236P)
        if self_ms.fighter_id == 2 && self.roll_bps(profile.special_rate_bps) {
            let pick_drift = self.next_u64().is_multiple_of(3);
            let motion = if pick_drift && self_ms.find_by_motion(InputMotion::QcbK).is_some() {
                InputMotion::QcbK
            } else {
                InputMotion::QcfP
            };
            if self_ms.find_by_motion(motion).is_some()
                && let Some(first) = self.enqueue_input_motion(motion, fwd, back)
            {
                self.last_node = BehaviorNodeKind::ClosePressure;
                return first;
            }
        }

        // Close-range strike selection (mix low 2LK / 2MK with fast 5LP / 5MP).
        self.last_node = BehaviorNodeKind::ClosePressure;
        match self.next_u64() % 5 {
            0 => {
                if self_ms.find_by_motion(InputMotion::CrouchLK).is_some() {
                    input_bits::DOWN | input_bits::LK
                } else {
                    pick_fast_normal_button(self_ms, 60_000)
                }
            }
            1 => {
                if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
                    input_bits::MP
                } else {
                    pick_fast_normal_button(self_ms, 60_000)
                }
            }
            2 => {
                if self_ms.find_by_motion(InputMotion::CrouchMK).is_some() {
                    input_bits::DOWN | input_bits::MK
                } else {
                    pick_fast_normal_button(self_ms, 60_000)
                }
            }
            3 => pick_fast_normal_button(self_ms, 60_000),
            _ => {
                // Micro-shimmy walk back for Master/Grandmaster, else fast strike.
                if self.tier >= CpuTier::Master {
                    self.move_commit_frames = 4;
                    self.move_commit_buttons = back;
                    back
                } else {
                    pick_fast_normal_button(self_ms, 60_000)
                }
            }
        }
    }

    fn select_mid_range_action(
        &mut self,
        me: &sim_core::FighterState,
        opp: &sim_core::FighterState,
        self_ms: &FighterMoveset,
        fwd: u16,
        back: u16,
        profile: TierProfile,
    ) -> u16 {
        // Surge Dash approach for Veteran+ when safe on Overclock.
        if self.can_spend_overclock(me, opp, OVERCLOCK_CELL_MILLI, profile)
            && self.roll_bps(profile.overclock_spend_bps / 2)
        {
            self.last_node = BehaviorNodeKind::Approach;
            return input_bits::MACRO_DASH;
        }

        // Archetype mid-range specials:
        // - Vex-09: 214K Rail-Slide or 236P Arc Bolt
        // - Sister Null: 236P Apostasy Rekka or 214K Phase Drift
        // - Kiln-4: 236P Slag Belch or 623P Vapor Lariat
        // - Archivist Kane: 236P Tithe Laser or 214P Servo Trap
        if self.roll_bps(profile.special_rate_bps) {
            let preferred = match self_ms.fighter_id {
                1 => {
                    if (self.next_u64() & 1) == 0 {
                        InputMotion::QcbK
                    } else {
                        InputMotion::QcfP
                    }
                }
                2 => {
                    if (self.next_u64() & 1) == 0 {
                        InputMotion::QcfP
                    } else {
                        InputMotion::QcbK
                    }
                }
                3 => {
                    if (self.next_u64() & 1) == 0 {
                        InputMotion::QcfP
                    } else {
                        InputMotion::DpP
                    }
                }
                4 => {
                    if self.next_u64().is_multiple_of(3) {
                        InputMotion::QcbP
                    } else {
                        InputMotion::QcfP
                    }
                }
                _ => InputMotion::QcfP,
            };
            if self_ms.find_by_motion(preferred).is_some()
                && let Some(first) = self.enqueue_input_motion(preferred, fwd, back)
            {
                self.last_node = BehaviorNodeKind::MidFootsies;
                return first;
            }
        }

        // Mid-range footsie pokes or forward approach / jump-in.
        let roll = self.next_u64() % 10;
        if roll < 3 {
            // Walk forward to tighten spacing.
            self.move_commit_frames = 6;
            self.move_commit_buttons = fwd;
            self.last_node = BehaviorNodeKind::Approach;
            fwd
        } else if roll < 5 {
            // Forward dash (`6 -> 5 -> 6`) for rushdown/grappler closing speed.
            self.queue_motion(&[fwd, 0, fwd]);
            self.last_node = BehaviorNodeKind::Approach;
            self.pop_motion().unwrap_or(fwd)
        } else if roll == 5 {
            // Jump-in approach.
            self.last_node = BehaviorNodeKind::Approach;
            input_bits::UP | fwd
        } else {
            // Long-range grounded poke (`5MP` / `2MK` / `5HK` / `5HP`).
            self.last_node = BehaviorNodeKind::MidFootsies;
            pick_mid_poke_button(self_ms)
        }
    }

    fn select_far_range_action(
        &mut self,
        me: &sim_core::FighterState,
        opp: &sim_core::FighterState,
        self_ms: &FighterMoveset,
        fwd: u16,
        back: u16,
        profile: TierProfile,
    ) -> u16 {
        // Zoners / Shotos (`vex-09`, `archivist-kane`) control far space with 236P / 214P.
        let is_zoner_or_shoto = self_ms.fighter_id == 1 || self_ms.fighter_id == 4;
        if is_zoner_or_shoto && self.roll_bps(profile.special_rate_bps) {
            let prefer_trap = self_ms.fighter_id == 4
                && self.next_u64().is_multiple_of(3)
                && self_ms.find_by_motion(InputMotion::QcbP).is_some();
            let motion = if prefer_trap {
                InputMotion::QcbP
            } else {
                InputMotion::QcfP
            };
            if self_ms.find_by_motion(motion).is_some()
                && let Some(first) = self.enqueue_input_motion(motion, fwd, back)
            {
                self.last_node = BehaviorNodeKind::ZoningSpecial;
                return first;
            }
        }

        // Surge Dash close-in if safely stocked.
        if self.can_spend_overclock(me, opp, OVERCLOCK_CELL_MILLI, profile)
            && self.roll_bps(profile.overclock_spend_bps / 2)
        {
            self.last_node = BehaviorNodeKind::Approach;
            return input_bits::MACRO_DASH;
        }

        // Forward dash or walk forward to close space.
        if self.next_u64().is_multiple_of(3) {
            self.queue_motion(&[fwd, 0, fwd]);
            self.last_node = BehaviorNodeKind::Approach;
            self.pop_motion().unwrap_or(fwd)
        } else {
            self.move_commit_frames = 10;
            self.move_commit_buttons = fwd;
            self.last_node = BehaviorNodeKind::Approach;
            fwd
        }
    }

    #[inline]
    fn can_spend_overclock(
        &self,
        me: &sim_core::FighterState,
        opp: &sim_core::FighterState,
        cost: u16,
        profile: TierProfile,
    ) -> bool {
        if me.in_meltdown != 0 || me.overclock_millicells < cost {
            return false;
        }
        let remaining = me.overclock_millicells.saturating_sub(cost);
        // Allow breaking reserve only if opponent is near KO (< 1500 HP).
        remaining >= profile.min_overclock_reserve || opp.hp <= 1_500
    }

    #[inline]
    fn can_spend_super(
        &self,
        me: &sim_core::FighterState,
        opp: &sim_core::FighterState,
        cost: u16,
        profile: TierProfile,
    ) -> bool {
        if me.penance_millistocks < cost || profile.super_spend_bps == 0 {
            return false;
        }
        // Critical Rite bonus below 25% HP makes L3 super top priority.
        if cost >= 3 * PENANCE_STOCK_MILLI && me.hp.saturating_mul(4) <= me.max_hp {
            return true;
        }
        opp.hp <= 4_500 || self.tier >= CpuTier::Veteran
    }

    /// Enqueue the exact multi-frame facing-relative input sequence for `motion` and pop frame 1.
    fn enqueue_input_motion(&mut self, motion: InputMotion, fwd: u16, back: u16) -> Option<u16> {
        let d = input_bits::DOWN;
        let u = input_bits::UP;
        match motion {
            InputMotion::StandLP => Some(input_bits::LP),
            InputMotion::StandMP => Some(input_bits::MP),
            InputMotion::StandHP => Some(input_bits::HP),
            InputMotion::StandLK => Some(input_bits::LK),
            InputMotion::StandMK => Some(input_bits::MK),
            InputMotion::StandHK => Some(input_bits::HK),
            InputMotion::CrouchLP => Some(d | input_bits::LP),
            InputMotion::CrouchMP => Some(d | input_bits::MP),
            InputMotion::CrouchHP => Some(d | input_bits::HP),
            InputMotion::CrouchLK => Some(d | input_bits::LK),
            InputMotion::CrouchMK => Some(d | input_bits::MK),
            InputMotion::CrouchHK => Some(d | input_bits::HK),
            InputMotion::Throw => Some(input_bits::MACRO_THROW),
            InputMotion::BreachImpact => Some(input_bits::MACRO_BREACH),
            InputMotion::QcfP => {
                self.queue_motion(&[d, d | fwd, fwd | input_bits::LP]);
                self.pop_motion()
            }
            InputMotion::QcfK | InputMotion::AirQcfK => {
                self.queue_motion(&[d, d | fwd, fwd | input_bits::MK]);
                self.pop_motion()
            }
            InputMotion::Qcf2P => {
                self.queue_motion(&[d, d | fwd, fwd | input_bits::LP | input_bits::MP]);
                self.pop_motion()
            }
            InputMotion::Qcf2K | InputMotion::AirQcf2K => {
                self.queue_motion(&[d, d | fwd, fwd | input_bits::LK | input_bits::MK]);
                self.pop_motion()
            }
            InputMotion::QcbP | InputMotion::AirQcbP => {
                self.queue_motion(&[d, d | back, back | input_bits::LP]);
                self.pop_motion()
            }
            InputMotion::QcbK => {
                self.queue_motion(&[d, d | back, back | input_bits::MK]);
                self.pop_motion()
            }
            InputMotion::Qcb2P | InputMotion::AirQcb2P => {
                self.queue_motion(&[d, d | back, back | input_bits::LP | input_bits::MP]);
                self.pop_motion()
            }
            InputMotion::Qcb2K => {
                self.queue_motion(&[d, d | back, back | input_bits::LK | input_bits::MK]);
                self.pop_motion()
            }
            InputMotion::DpP => {
                self.queue_motion(&[fwd, d, d | fwd | input_bits::HP]);
                self.pop_motion()
            }
            InputMotion::DpK => {
                self.queue_motion(&[fwd, d, d | fwd | input_bits::HK]);
                self.pop_motion()
            }
            InputMotion::Dp2P => {
                self.queue_motion(&[fwd, d, d | fwd | input_bits::LP | input_bits::MP]);
                self.pop_motion()
            }
            InputMotion::Dp2K => {
                self.queue_motion(&[fwd, d, d | fwd | input_bits::LK | input_bits::MK]);
                self.pop_motion()
            }
            InputMotion::SpdP => {
                self.queue_motion(&[fwd, d | fwd, d, d | back, back, u | back | input_bits::HP]);
                self.pop_motion()
            }
            InputMotion::Spd2P => {
                self.queue_motion(&[
                    fwd,
                    d | fwd,
                    d,
                    d | back,
                    back,
                    u | back | input_bits::LP | input_bits::MP,
                ]);
                self.pop_motion()
            }
            InputMotion::DoubleQcfP => {
                self.queue_motion(&[d, fwd, d, fwd | input_bits::LP]);
                self.pop_motion()
            }
            InputMotion::DoubleQcfK => {
                self.queue_motion(&[d, fwd, d, fwd | input_bits::HK]);
                self.pop_motion()
            }
            InputMotion::DoubleQcbP => {
                self.queue_motion(&[d, back, d, back | input_bits::MP]);
                self.pop_motion()
            }
            InputMotion::DoubleQcbK => {
                self.queue_motion(&[d, back, d, back | input_bits::HK]);
                self.pop_motion()
            }
            _ => None,
        }
    }
}

#[inline]
const fn facing_dirs(facing: FacingDirection) -> (u16, u16) {
    match facing {
        FacingDirection::FacingRight => (input_bits::RIGHT, input_bits::LEFT),
        FacingDirection::FacingLeft => (input_bits::LEFT, input_bits::RIGHT),
    }
}

/// Estimate horizontal threat envelope (in Q16.16) of an incoming opponent move.
#[inline]
const fn threat_range_for_move(mv: &sim_core::MoveDef) -> u32 {
    if mv.hitbox_kf_count > 0 && mv.hitbox_keyframes[0].box_count > 0 {
        let b = mv.hitbox_keyframes[0].boxes[0];
        let reach = b.offset_x.saturating_add(b.width).unsigned_abs();
        // Add defender hurtbox half-width (~36_000) + safety margin.
        reach.saturating_add(50_000)
    } else {
        (2 * FIXED_ONE) as u32
    }
}

/// Pick the best available cancel target from `cur_mv`'s cancel windows for a hit-confirm or rekka branch.
fn pick_cancel_target_motion(
    cur_mv: &sim_core::MoveDef,
    self_ms: &FighterMoveset,
    me: &sim_core::FighterState,
    profile: TierProfile,
    tie_break_rng: u64,
) -> Option<InputMotion> {
    let mut best: Option<InputMotion> = None;
    let mut best_priority: u8 = 0;
    let on_hit = me.move_hit_state == 1;

    let mut wi = 0;
    while wi < cur_mv.cancel_count as usize && wi < cur_mv.cancel_windows.len() {
        let cw = &cur_mv.cancel_windows[wi];
        let state_ok = if on_hit { cw.on_hit } else { cw.on_block };
        if state_ok
            && me.action_frame >= u32::from(cw.start_frame)
            && me.action_frame <= u32::from(cw.end_frame)
        {
            let mut ti = 0;
            while ti < cw.target_count as usize && ti < cw.target_move_indices.len() {
                let target_idx = cw.target_move_indices[ti];
                if let Some(target_mv) = self_ms.get_move(target_idx) {
                    let can_afford = target_mv.penance_cost_millistocks <= me.penance_millistocks
                        && (target_mv.overclock_cost_millicells == 0
                            || (me.in_meltdown == 0
                                && me.overclock_millicells
                                    >= target_mv
                                        .overclock_cost_millicells
                                        .saturating_add(profile.min_overclock_reserve)));
                    if can_afford && target_mv.input_motion != InputMotion::None {
                        let prio = match target_mv.category {
                            MoveCategory::SuperL3 => 6,
                            MoveCategory::SuperL2 => 5,
                            MoveCategory::SuperL1 => 4,
                            MoveCategory::OverclockSpecial => 3,
                            MoveCategory::Special => 2,
                            _ => 1,
                        };
                        let replace = prio > best_priority
                            || (prio == best_priority && ((tie_break_rng >> (ti % 32)) & 1) == 1);
                        if replace {
                            best_priority = prio;
                            best = Some(target_mv.input_motion);
                        }
                    }
                }
                ti += 1;
            }
        }
        wi += 1;
    }

    best
}

/// Pick a fast close-range normal button actually present in `self_ms`.
fn pick_fast_normal_button(self_ms: &FighterMoveset, dx: u32) -> u16 {
    if dx <= 75_000 && self_ms.find_by_motion(InputMotion::StandLP).is_some() {
        return input_bits::LP;
    }
    if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
        return input_bits::MP;
    }
    if self_ms.find_by_motion(InputMotion::StandLP).is_some() {
        return input_bits::LP;
    }
    if self_ms.find_by_motion(InputMotion::CrouchLK).is_some() {
        return input_bits::DOWN | input_bits::LK;
    }
    if self_ms.find_by_motion(InputMotion::StandLK).is_some() {
        return input_bits::LK;
    }
    input_bits::LP
}

/// Pick a mid-range footsie poke button actually present in `self_ms`.
fn pick_mid_poke_button(self_ms: &FighterMoveset) -> u16 {
    if self_ms.find_by_motion(InputMotion::CrouchMK).is_some() {
        return input_bits::DOWN | input_bits::MK;
    }
    if self_ms.find_by_motion(InputMotion::StandMP).is_some() {
        return input_bits::MP;
    }
    if self_ms.find_by_motion(InputMotion::StandHK).is_some() {
        return input_bits::HK;
    }
    if self_ms.find_by_motion(InputMotion::StandHP).is_some() {
        return input_bits::HP;
    }
    input_bits::LP
}

/// Winner classification of a deterministic AI-vs-AI match.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MatchWinner {
    /// Draw (equal round wins & equal remaining HP percentage on timeout).
    Draw = 0,
    /// Player 1 won the match.
    Player1 = 1,
    /// Player 2 won the match.
    Player2 = 2,
}

impl MatchWinner {
    /// Canonical lowercase label for JSON output.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draw => "draw",
            Self::Player1 => "p1",
            Self::Player2 => "p2",
        }
    }
}

/// Configuration for a headless deterministic CPU-vs-CPU match.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AiMatchConfig {
    /// P1 CPU difficulty tier.
    pub p1_tier: CpuTier,
    /// P2 CPU difficulty tier.
    pub p2_tier: CpuTier,
    /// Deterministic PRNG seed.
    pub seed: u64,
    /// Rounds required to win the match (standard fighting game = `2` for Best-of-3).
    pub rounds_to_win: u8,
    /// Hard ceiling on total simulated frames across the entire match.
    pub max_frames: u64,
}

impl Default for AiMatchConfig {
    fn default() -> Self {
        Self {
            p1_tier: CpuTier::Grandmaster,
            p2_tier: CpuTier::Grandmaster,
            seed: 0,
            rounds_to_win: 2,
            max_frames: 10_000,
        }
    }
}

/// Complete deterministic telemetry summary for an AI-vs-AI match.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AiMatchReport {
    /// Match outcome (`Player1`, `Player2`, or `Draw`).
    pub winner: MatchWinner,
    /// Rounds won by P1.
    pub p1_round_wins: u8,
    /// Rounds won by P2.
    pub p2_round_wins: u8,
    /// Total rounds played.
    pub rounds_played: u8,
    /// Total 60 FPS frames simulated.
    pub frames_simulated: u64,
    /// Final `GameState` FNV-1a checksum.
    pub final_checksum: u64,
    /// Rolling FNV-1a digest across every per-frame snapshot checksum.
    pub rolling_digest: u64,
    /// Total HP damage dealt by P1 across all rounds.
    pub p1_damage_dealt: i64,
    /// Total HP damage dealt by P2 across all rounds.
    pub p2_damage_dealt: i64,
    /// Highest single-combo hit count landed by P1.
    pub p1_max_combo: u16,
    /// Highest single-combo hit count landed by P2.
    pub p2_max_combo: u16,
    /// Count of Thermal Meltdown entries by P1.
    pub p1_meltdowns: u32,
    /// Count of Thermal Meltdown entries by P2.
    pub p2_meltdowns: u32,
    /// Count of Penance Super activations (L1-L3) by P1.
    pub p1_supers: u32,
    /// Count of Penance Super activations (L1-L3) by P2.
    pub p2_supers: u32,
    /// Count of Perfect Deflect triggers by P1.
    pub p1_perfect_deflects: u32,
    /// Count of Perfect Deflect triggers by P2.
    pub p2_perfect_deflects: u32,
    /// Total throw connects / techs observed.
    pub throw_events: u32,
    /// Heap allocations observed inside the tracked tick loop (`0` expected).
    pub tick_heap_allocs: usize,
}

/// Run a complete deterministic CPU-vs-CPU match against `sim-core`, measuring per-tick heap
/// allocations via `measure_allocs`.
pub fn run_ai_match<F>(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    cfg: AiMatchConfig,
    measure_allocs: F,
) -> AiMatchReport
where
    F: FnOnce(&mut dyn FnMut()) -> usize,
{
    let mut state = Box::new(GameState::new_match_with_movesets(p1_ms, p2_ms));
    let movesets = [p1_ms, p2_ms];
    let mut ai_p1 = CpuAgent::new(cfg.p1_tier, 0, cfg.seed, p1_ms.fighter_id);
    let mut ai_p2 = CpuAgent::new(cfg.p2_tier, 1, cfg.seed, p2_ms.fighter_id);

    let mut digest = Fnv1a64::new();
    let mut p1_round_wins = 0u8;
    let mut p2_round_wins = 0u8;
    let mut rounds_played = 1u8;
    let mut frames_simulated = 0u64;

    let mut p1_damage_dealt = 0i64;
    let mut p2_damage_dealt = 0i64;
    let mut p1_max_combo = 0u16;
    let mut p2_max_combo = 0u16;
    let mut p1_meltdowns = 0u32;
    let mut p2_meltdowns = 0u32;
    let mut p1_supers = 0u32;
    let mut p2_supers = 0u32;
    let mut p1_perfect_deflects = 0u32;
    let mut p2_perfect_deflects = 0u32;
    let mut throw_events = 0u32;

    let mut prev_p1_hp = state.fighters[0].hp;
    let mut prev_p2_hp = state.fighters[1].hp;
    let mut prev_p1_melt = 0u8;
    let mut prev_p2_melt = 0u8;
    let mut prev_p1_pen = 0u16;
    let mut prev_p2_pen = 0u16;
    let mut prev_p1_act = universal_action::IDLE;
    let mut prev_p2_act = universal_action::IDLE;

    let rounds_target = cfg.rounds_to_win.max(1);

    let tick_heap_allocs = measure_allocs(&mut || {
        for _ in 0..cfg.max_frames {
            let in_p1 = ai_p1.next_input(&state, p1_ms, p2_ms);
            let in_p2 = ai_p2.next_input(&state, p2_ms, p1_ms);
            let snap = step_with_movesets(&mut state, [in_p1, in_p2], movesets);
            frames_simulated += 1;
            digest.write_u64(snap.checksum);

            // Accumulate damage dealt & max combos.
            if snap.fighters[1].hp < prev_p2_hp {
                p1_damage_dealt += i64::from(prev_p2_hp - snap.fighters[1].hp);
            }
            if snap.fighters[0].hp < prev_p1_hp {
                p2_damage_dealt += i64::from(prev_p1_hp - snap.fighters[0].hp);
            }
            prev_p1_hp = snap.fighters[0].hp;
            prev_p2_hp = snap.fighters[1].hp;

            if snap.fighters[0].combo_count > p1_max_combo {
                p1_max_combo = snap.fighters[0].combo_count;
            }
            if snap.fighters[1].combo_count > p2_max_combo {
                p2_max_combo = snap.fighters[1].combo_count;
            }

            // Detect Meltdown transitions.
            if snap.fighters[0].in_meltdown != 0 && prev_p1_melt == 0 {
                p1_meltdowns += 1;
            }
            if snap.fighters[1].in_meltdown != 0 && prev_p2_melt == 0 {
                p2_meltdowns += 1;
            }
            prev_p1_melt = snap.fighters[0].in_meltdown;
            prev_p2_melt = snap.fighters[1].in_meltdown;

            // Detect Super meter spend (>= 1 stock drop in a single tick).
            if prev_p1_pen.saturating_sub(snap.fighters[0].penance_millistocks)
                >= PENANCE_STOCK_MILLI
            {
                p1_supers += 1;
            }
            if prev_p2_pen.saturating_sub(snap.fighters[1].penance_millistocks)
                >= PENANCE_STOCK_MILLI
            {
                p2_supers += 1;
            }
            prev_p1_pen = snap.fighters[0].penance_millistocks;
            prev_p2_pen = snap.fighters[1].penance_millistocks;

            // Detect Perfect Deflect transitions.
            if snap.fighters[0].action_id == universal_action::PERFECT_DEFLECT
                && prev_p1_act != universal_action::PERFECT_DEFLECT
            {
                p1_perfect_deflects += 1;
            }
            if snap.fighters[1].action_id == universal_action::PERFECT_DEFLECT
                && prev_p2_act != universal_action::PERFECT_DEFLECT
            {
                p2_perfect_deflects += 1;
            }
            prev_p1_act = snap.fighters[0].action_id;
            prev_p2_act = snap.fighters[1].action_id;

            for sfx in &snap.sfx_events[..usize::from(snap.sfx_event_count)] {
                if let Some(cue) = SfxCueId::from_u16(sfx.sound_cue_id)
                    && matches!(cue, SfxCueId::ThrowConnect | SfxCueId::ThrowTech)
                {
                    throw_events += 1;
                }
            }

            // Check round termination (KO or round clock expiration).
            let p1_ko = state.fighters[0].action_id == sim_action::KO || state.fighters[0].hp == 0;
            let p2_ko = state.fighters[1].action_id == sim_action::KO || state.fighters[1].hp == 0;
            if p1_ko || p2_ko || state.round_timer_frames == 0 {
                match judge_round_winner(&state) {
                    MatchWinner::Player1 => p1_round_wins = p1_round_wins.saturating_add(1),
                    MatchWinner::Player2 => p2_round_wins = p2_round_wins.saturating_add(1),
                    MatchWinner::Draw => {
                        // Double KO / exact tie awards neither unless match cap reached.
                    }
                }
                if p1_round_wins >= rounds_target || p2_round_wins >= rounds_target {
                    break;
                }
                state.start_next_round(p1_ms, p2_ms);
                rounds_played = rounds_played.saturating_add(1);
                ai_p1.reset_for_round(state.round_number);
                ai_p2.reset_for_round(state.round_number);
                prev_p1_hp = state.fighters[0].hp;
                prev_p2_hp = state.fighters[1].hp;
                prev_p1_melt = 0;
                prev_p2_melt = 0;
                prev_p1_act = universal_action::IDLE;
                prev_p2_act = universal_action::IDLE;
            }
        }
    });

    let winner = if p1_round_wins > p2_round_wins {
        MatchWinner::Player1
    } else if p2_round_wins > p1_round_wins {
        MatchWinner::Player2
    } else {
        // Tie-breaker on unfinished frame budget: remaining HP percentage in current round.
        judge_round_winner(&state)
    };

    AiMatchReport {
        winner,
        p1_round_wins,
        p2_round_wins,
        rounds_played,
        frames_simulated,
        final_checksum: state.checksum,
        rolling_digest: digest.finish(),
        p1_damage_dealt,
        p2_damage_dealt,
        p1_max_combo,
        p2_max_combo,
        p1_meltdowns,
        p2_meltdowns,
        p1_supers,
        p2_supers,
        p1_perfect_deflects,
        p2_perfect_deflects,
        throw_events,
        tick_heap_allocs,
    }
}

/// Determine round winner purely via integer cross-multiplication of HP ratios (zero floats!).
#[inline]
fn judge_round_winner(state: &GameState) -> MatchWinner {
    let f0 = &state.fighters[0];
    let f1 = &state.fighters[1];
    let lhs = i64::from(f0.hp.max(0)) * i64::from(f1.max_hp.max(1));
    let rhs = i64::from(f1.hp.max(0)) * i64::from(f0.max_hp.max(1));
    if lhs > rhs {
        MatchWinner::Player1
    } else if rhs > lhs {
        MatchWinner::Player2
    } else {
        MatchWinner::Draw
    }
}

/// Run two completely independent AI-vs-AI matches with identical config and assert exact
/// bit-for-bit parity across final checksum, rolling digest, winner, and telemetry.
pub fn verify_ai_match_determinism(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    cfg: AiMatchConfig,
) -> (AiMatchReport, bool) {
    let run_a = run_ai_match(p1_ms, p2_ms, cfg, |f| {
        f();
        0
    });
    let run_b = run_ai_match(p1_ms, p2_ms, cfg, |f| {
        f();
        0
    });
    let deterministic = run_a == run_b;
    (run_a, deterministic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::default_moveset;

    #[test]
    fn cpu_tier_roundtrip_and_strict_progression() {
        for &tier in CpuTier::ALL {
            assert_eq!(CpuTier::parse_str(tier.as_str()), Some(tier));
        }
        assert_eq!(CpuTier::parse_str("initiate"), Some(CpuTier::Acolyte));
        assert_eq!(CpuTier::parse_str("gm"), Some(CpuTier::Grandmaster));
        assert_eq!(CpuTier::parse_str("unknown"), None);

        // Verify key competence parameters scale monotonically from Rookie -> Grandmaster.
        for pair in CpuTier::ALL.windows(2) {
            let lo = pair[0].profile();
            let hi = pair[1].profile();
            assert!(hi.reaction_delay_frames < lo.reaction_delay_frames);
            assert!(hi.guard_rate_bps > lo.guard_rate_bps);
            assert!(hi.anti_air_bps > lo.anti_air_bps);
            assert!(hi.throw_tech_bps > lo.throw_tech_bps);
            assert!(hi.cancel_confirm_bps > lo.cancel_confirm_bps);
            assert!(hi.whiff_punish_bps > lo.whiff_punish_bps);
            assert!(hi.idle_hesitation_bps < lo.idle_hesitation_bps);
        }
    }

    #[test]
    fn ai_match_is_bit_for_bit_deterministic_across_all_tiers() {
        let p1 = default_moveset(1);
        let p2 = default_moveset(3);
        for &tier in CpuTier::ALL {
            let cfg = AiMatchConfig {
                p1_tier: tier,
                p2_tier: tier,
                seed: 42 + u64::from(tier as u8),
                rounds_to_win: 1,
                max_frames: 1_800,
            };
            let (rep, ok) = verify_ai_match_determinism(p1, p2, cfg);
            assert!(ok, "tier {:?} must be strictly deterministic", tier);
            assert!(rep.frames_simulated > 0);
            assert_ne!(rep.final_checksum, 0);
        }
    }

    #[test]
    fn grandmaster_beats_rookie_consistently() {
        let p1 = default_moveset(1);
        let p2 = default_moveset(1);
        let mut gm_wins = 0u32;
        let mut gm_dmg = 0i64;
        let mut rookie_dmg = 0i64;
        let trials = 8u64;

        for seed in 0..trials {
            let cfg = AiMatchConfig {
                p1_tier: CpuTier::Grandmaster,
                p2_tier: CpuTier::Rookie,
                seed: 100 + seed,
                rounds_to_win: 1,
                max_frames: 3_600,
            };
            let rep = run_ai_match(p1, p2, cfg, |f| {
                f();
                0
            });
            if rep.winner == MatchWinner::Player1 {
                gm_wins += 1;
            }
            gm_dmg += rep.p1_damage_dealt;
            rookie_dmg += rep.p2_damage_dealt;
        }

        assert!(
            gm_wins >= 6,
            "Grandmaster must decisively outperform Rookie (got {gm_wins}/{trials} wins, gm_dmg={gm_dmg}, rookie_dmg={rookie_dmg})"
        );
        assert!(
            gm_dmg > rookie_dmg,
            "Grandmaster must out-damage Rookie ({gm_dmg} vs {rookie_dmg})"
        );
    }
}
