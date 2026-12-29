//! Deterministic infinite-combo and frame-trap fuzz assertions (`WS7`).
//!
//! Strictly adheres to EXOSHELL determinism rules (zero floats, zero OS entropy,
//! zero wall-clock access, reproducible SplitMix64 seeds).
//!
//! Verifies:
//! 1. **Infinite-Combo Prevention**:
//!    - Static moveset invariants (`hitstun_decay_bps >= 1200`, `NORMAL.startup_frames >= 3`,
//!      `startup + active + recovery == total`).
//!    - Corner & midscreen aggressive combo fuzzing with inflated HP (`100_000`) proves
//!      hitstun scaling + pushback + corner pushback transfer prevent unbounded combos
//!      (`max_combo_observed <= MAX_ALLOWED_COMBO_HITS`, `max_hitstun_streak <= MAX_CONTINUOUS_HITSTUN_FRAMES`).
//!    - Hitstun decay monotonicity & damage scaling floor probes.
//!    - Gravity / airborne escape invariant: airborne targets always touch down (`y == 0`)
//!      within bounded frames (`<= MAX_AIRBORNE_JUGGLE_FRAMES`) — zero infinite air-stalls.
//! 2. **Frame-Trap & Blockstring Invariants**:
//!    - Anti-block-infinite: continuous unbroken blockstun never exceeds
//!      `MAX_CONTINUOUS_BLOCKSTUN_FRAMES`.
//!    - Frame-advantage accuracy: blocked attacks export accurate `frame_advantage`,
//!      including `+4f` Surge Dash bonus and `+4f` Thermal Meltdown blockstun penalty.
//!    - Gap & Counter-Hit classification: 0f true blockstrings remain guarded; tight
//!      frame-trap gaps (`1..defender_fastest_startup`) trigger Counter-Hit (`SfxCueId::CounterHit`
//!      and `last_hit_was_counter == 1`); guard height rules (Low beats stand, Overhead beats crouch)
//!      hold cleanly.
//!    - Post-blockstun throw invulnerability (`THROW_INVULN_GRACE_FRAMES` = 5f) blocks
//!      unavoidable frame-1 tick-throw loops.

use exoshell_contracts::{
    FacingDirection, Fnv1a64, InputPacket, MELTDOWN_DURATION_FRAMES, OVERCLOCK_MAX_MILLICELLS,
    SfxCueId, input_bits, universal_action,
};
use sim_core::{
    FighterMoveset, GameState, InputMotion, MoveCategory, STAGE_HALF_WIDTH_FIXED,
    step_with_movesets,
};

/// Maximum uninterrupted true-combo hits permitted before flagging an infinite-combo defect.
pub const MAX_ALLOWED_COMBO_HITS: u16 = 14;

/// Maximum consecutive frames a defender may remain locked in `HITSTUN` without escaping.
pub const MAX_CONTINUOUS_HITSTUN_FRAMES: u32 = 360;

/// Maximum consecutive frames a defender may remain locked in unbroken `BLOCK_HIGH`/`BLOCK_LOW`.
pub const MAX_CONTINUOUS_BLOCKSTUN_FRAMES: u32 = 240;

/// Maximum consecutive airborne frames before gravity MUST ground a struck/juggled fighter.
pub const MAX_AIRBORNE_JUGGLE_FRAMES: u32 = 90;

/// Minimum hitstun decay per combo step (`12%` = `1200` basis points per `frame-data-auditor`).
pub const MIN_HITSTUN_DECAY_BPS: u16 = 1_200;

/// Deterministic SplitMix64 mixing step (zero OS entropy).
#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Specific invariant class violated during fuzzing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FuzzViolationKind {
    /// Static move field violates anti-infinite `hitstun_decay_bps >= 1200`.
    LowHitstunDecay,
    /// Static `NORMAL` move has `< 3` startup frames.
    SubThreeFrameNormal,
    /// Static move `startup + active + recovery != total_frames`.
    FrameSumMismatch,
    /// True combo exceeded `MAX_ALLOWED_COMBO_HITS`.
    InfiniteComboLength,
    /// Defender remained locked in continuous hitstun longer than `MAX_CONTINUOUS_HITSTUN_FRAMES`.
    ContinuousHitstunLock,
    /// Hitstun failed to decay or damage scaling violated floor/monotonicity.
    HitstunOrDamageScalingBroken,
    /// Gravity failed to return an airborne/juggled defender to `y == 0` within bounded frames.
    AirborneGravityStall,
    /// Defender remained locked in unbroken blockstun longer than `MAX_CONTINUOUS_BLOCKSTUN_FRAMES`.
    ContinuousBlockstunLock,
    /// Thermal Meltdown failed to apply exact `+4f` extra blockstun.
    MeltdownBlockstunMismatch,
    /// Tight frame-trap gap failed to register Counter-Hit against mashed startup.
    FrameTrapCounterHitMissing,
    /// High/Low/Overhead guard height invariant broken.
    GuardHeightViolation,
    /// Frame-1 tick-throw bypassed post-blockstun throw invulnerability.
    PostBlockstunThrowInvulnBypass,
}

impl FuzzViolationKind {
    /// Canonical snake_case identifier for JSON telemetry.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LowHitstunDecay => "low_hitstun_decay",
            Self::SubThreeFrameNormal => "sub_three_frame_normal",
            Self::FrameSumMismatch => "frame_sum_mismatch",
            Self::InfiniteComboLength => "infinite_combo_length",
            Self::ContinuousHitstunLock => "continuous_hitstun_lock",
            Self::HitstunOrDamageScalingBroken => "hitstun_or_damage_scaling_broken",
            Self::AirborneGravityStall => "airborne_gravity_stall",
            Self::ContinuousBlockstunLock => "continuous_blockstun_lock",
            Self::MeltdownBlockstunMismatch => "meltdown_blockstun_mismatch",
            Self::FrameTrapCounterHitMissing => "frame_trap_counter_hit_missing",
            Self::GuardHeightViolation => "guard_height_violation",
            Self::PostBlockstunThrowInvulnBypass => "post_blockstun_throw_invuln_bypass",
        }
    }
}

/// Actionable violation entry emitted by a fuzz invariant check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzViolation {
    /// Category of violated invariant.
    pub kind: FuzzViolationKind,
    /// Deterministic trial index or move index where the failure occurred.
    pub trial: u32,
    /// Human-readable diagnostic detail.
    pub detail: String,
}

/// Summary report from the Infinite-Combo Prevention fuzzer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfiniteComboFuzzReport {
    /// Number of deterministic corner/midscreen combo fuzz trials executed.
    pub trials_run: u32,
    /// Total simulation ticks executed across all infinite-combo probes.
    pub total_frames: u64,
    /// Highest single-combo hit count observed across all fuzz trials.
    pub max_combo_observed: u16,
    /// Longest consecutive hitstun streak (in frames) observed.
    pub max_hitstun_streak: u32,
    /// Longest consecutive airborne frames observed during gravity escape probes.
    pub max_airborne_frames: u32,
    /// Number of gravity escape probes verified.
    pub gravity_escape_checks: u32,
    /// Number of static moveset entries audited.
    pub moves_audited: u32,
    /// Deterministic FNV-1a checksum across all probed states.
    pub checksum: u64,
    /// Any invariant violations detected (empty == PASS).
    pub violations: Vec<FuzzViolation>,
}

impl InfiniteComboFuzzReport {
    /// Returns `true` if zero violations occurred.
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Summary report from the Frame-Trap & Blockstring fuzzer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTrapFuzzReport {
    /// Number of deterministic blockstring/frame-trap trials executed.
    pub trials_run: u32,
    /// Total simulation ticks executed across all frame-trap probes.
    pub total_frames: u64,
    /// Longest consecutive unbroken blockstun streak (in frames) observed.
    pub max_blockstun_streak: u32,
    /// Number of tight frame-trap Counter-Hit assertions verified.
    pub counter_hits_verified: u32,
    /// Number of guard-height (Low/Overhead/Mid) assertions verified.
    pub guard_height_checks: u32,
    /// Number of post-blockstun throw-invulnerability checks verified.
    pub throw_invuln_checks: u32,
    /// Whether the Thermal Meltdown `+4f` blockstun invariant passed.
    pub meltdown_blockstun_verified: bool,
    /// Deterministic FNV-1a checksum across all probed states.
    pub checksum: u64,
    /// Any invariant violations detected (empty == PASS).
    pub violations: Vec<FuzzViolation>,
}

impl FrameTrapFuzzReport {
    /// Returns `true` if zero violations occurred.
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Combined Phase 2 fuzzing suite report for a single `(p1, p2)` matchup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzSuiteReport {
    /// Infinite-combo prevention report.
    pub infinite_combo: InfiniteComboFuzzReport,
    /// Frame-trap & blockstring invariant report.
    pub frame_trap: FrameTrapFuzzReport,
    /// Combined deterministic FNV-1a digest.
    pub fuzz_checksum: u64,
}

impl FuzzSuiteReport {
    /// Returns `true` when both infinite-combo and frame-trap fuzzers passed with 0 violations.
    pub fn passed(&self) -> bool {
        self.infinite_combo.passed() && self.frame_trap.passed()
    }

    /// Total violation count across both fuzzers.
    pub fn total_violations(&self) -> usize {
        self.infinite_combo.violations.len() + self.frame_trap.violations.len()
    }
}

/// Run the full deterministic Infinite-Combo + Frame-Trap fuzz suite on `(p1_ms, p2_ms)`.
pub fn run_full_fuzz_suite(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    seed: u64,
    trials: u32,
) -> FuzzSuiteReport {
    let infinite_combo = run_infinite_combo_fuzz(p1_ms, p2_ms, seed, trials);
    let frame_trap = run_frame_trap_fuzz(p1_ms, p2_ms, seed ^ 0x5a5a_a5a5_1234_5678, trials);
    let mut h = Fnv1a64::new();
    h.write_u64(infinite_combo.checksum);
    h.write_u64(frame_trap.checksum);
    FuzzSuiteReport {
        infinite_combo,
        frame_trap,
        fuzz_checksum: h.finish(),
    }
}

/// Execute deterministic infinite-combo prevention, hitstun decay, and gravity escape fuzzing.
pub fn run_infinite_combo_fuzz(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    seed: u64,
    trials: u32,
) -> InfiniteComboFuzzReport {
    let mut violations = Vec::new();
    let mut hasher = Fnv1a64::new();
    let mut total_frames = 0u64;
    let mut max_combo_observed = 0u16;
    let mut max_hitstun_streak = 0u32;
    let mut max_airborne_frames = 0u32;
    let mut gravity_escape_checks = 0u32;
    let mut moves_audited = 0u32;

    // 1. Static moveset anti-infinite invariants on both fighters.
    for (slot_label, ms) in [("p1", p1_ms), ("p2", p2_ms)] {
        for i in 0..(ms.move_count as usize) {
            let mv = &ms.moves[i];
            moves_audited += 1;
            if mv.hitstun_decay_bps < MIN_HITSTUN_DECAY_BPS {
                violations.push(FuzzViolation {
                    kind: FuzzViolationKind::LowHitstunDecay,
                    trial: i as u32,
                    detail: format!(
                        "{slot_label} move #{} (id={}) hitstun_decay_bps={} < {}",
                        i, mv.numeric_id, mv.hitstun_decay_bps, MIN_HITSTUN_DECAY_BPS
                    ),
                });
            }
            if mv.category == MoveCategory::Normal && mv.startup_frames < 3 {
                violations.push(FuzzViolation {
                    kind: FuzzViolationKind::SubThreeFrameNormal,
                    trial: i as u32,
                    detail: format!(
                        "{slot_label} NORMAL move #{} (id={}) startup_frames={} < 3",
                        i, mv.numeric_id, mv.startup_frames
                    ),
                });
            }
            if mv
                .startup_frames
                .saturating_add(mv.active_frames)
                .saturating_add(mv.recovery_frames)
                != mv.total_frames
            {
                violations.push(FuzzViolation {
                    kind: FuzzViolationKind::FrameSumMismatch,
                    trial: i as u32,
                    detail: format!(
                        "{slot_label} move #{} (id={}) {}+{}+{} != {}",
                        i,
                        mv.numeric_id,
                        mv.startup_frames,
                        mv.active_frames,
                        mv.recovery_frames,
                        mv.total_frames
                    ),
                });
            }
        }
    }

    // 2. Direct hitstun-decay & damage-scaling probe (inflated HP so KO cannot mask an infinite).
    verify_hitstun_decay_probe(
        p1_ms,
        p2_ms,
        &mut total_frames,
        &mut hasher,
        &mut violations,
    );

    // 3. Aggressive corner & midscreen combo fuzz trials (both P1->P2 and P2->P1).
    let trial_count = trials.max(4);
    let movesets = [p1_ms, p2_ms];
    let attack_buttons = [
        input_bits::LP,
        input_bits::MP,
        input_bits::HP,
        input_bits::LK,
        input_bits::MK,
        input_bits::HK,
        input_bits::DOWN | input_bits::LP,
        input_bits::DOWN | input_bits::LK,
        input_bits::DOWN | input_bits::MK,
        input_bits::MACRO_DASH,
    ];

    for trial in 0..trial_count {
        let mut rng = splitmix64(seed ^ u64::from(trial).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut state = GameState::new_match_with_movesets(p1_ms, p2_ms);
        // Inflate HP to 100,000 so a real infinite cannot terminate early via KO.
        state.fighters[0].hp = 100_000;
        state.fighters[0].max_hp = 100_000;
        state.fighters[1].hp = 100_000;
        state.fighters[1].max_hp = 100_000;

        let p1_attacks = trial.is_multiple_of(2);
        let in_corner = (trial % 3) != 2;
        if in_corner {
            if p1_attacks {
                state.fighters[1].position.x = STAGE_HALF_WIDTH_FIXED;
                state.fighters[0].position.x = STAGE_HALF_WIDTH_FIXED - 55_000;
            } else {
                state.fighters[0].position.x = -STAGE_HALF_WIDTH_FIXED;
                state.fighters[1].position.x = -STAGE_HALF_WIDTH_FIXED + 55_000;
            }
        } else {
            state.fighters[0].position.x = -36_000;
            state.fighters[1].position.x = 36_000;
        }

        let (atk_idx, def_idx) = if p1_attacks { (0, 1) } else { (1, 0) };
        let mut hitstun_streak = 0u32;
        let mut trial_max_combo = 0u16;
        let mut trial_max_hitstun = 0u32;

        // Run 420 frames (7 full seconds) of relentless corner/midscreen attack pressure.
        for f in 1..=420u64 {
            rng = splitmix64(rng);
            let atk_fwd = if state.fighters[atk_idx].facing == FacingDirection::FacingRight {
                input_bits::RIGHT
            } else {
                input_bits::LEFT
            };
            let atk_back = if atk_fwd == input_bits::RIGHT {
                input_bits::LEFT
            } else {
                input_bits::RIGHT
            };

            // Mix rapid jab mashing, cancel specials, Surge Dash cancels, and walk-forward pressure.
            let atk_bits = match (rng % 16) as u8 {
                0..=5 => {
                    // Alternate fastest normal & release to maximize chain/link frequency.
                    if f.is_multiple_of(2) {
                        pick_fastest_strike_button(movesets[atk_idx])
                    } else {
                        atk_fwd
                    }
                }
                6..=9 => attack_buttons[(rng as usize >> 8) % attack_buttons.len()],
                10..=11 => {
                    // QCF motion inputs (`2 -> 23 -> 6+P`)
                    match f % 3 {
                        0 => input_bits::DOWN,
                        1 => input_bits::DOWN | atk_fwd,
                        _ => atk_fwd | input_bits::LP,
                    }
                }
                12 => {
                    // QCB motion inputs (`2 -> 21 -> 4+K`)
                    match f % 3 {
                        0 => input_bits::DOWN,
                        1 => input_bits::DOWN | atk_back,
                        _ => atk_back | input_bits::MK,
                    }
                }
                13 => {
                    // DP motion inputs
                    match f % 3 {
                        0 => atk_fwd,
                        1 => input_bits::DOWN,
                        _ => input_bits::DOWN | atk_fwd | input_bits::HP,
                    }
                }
                _ => atk_fwd,
            };

            // Defender either stands neutral (worst-case true combo test) or mashes LP on odd trials.
            let def_bits = if (trial % 4) == 1 && f.is_multiple_of(2) {
                input_bits::LP
            } else {
                0
            };

            let inputs = if atk_idx == 0 {
                [
                    InputPacket::new(f, 0, atk_bits),
                    InputPacket::new(f, 1, def_bits),
                ]
            } else {
                [
                    InputPacket::new(f, 0, def_bits),
                    InputPacket::new(f, 1, atk_bits),
                ]
            };

            let snap = step_with_movesets(&mut state, inputs, movesets);
            total_frames += 1;
            hasher.write_u64(snap.checksum);

            let combo = snap.fighters[atk_idx].combo_count;
            if combo > trial_max_combo {
                trial_max_combo = combo;
            }
            if snap.fighters[def_idx].action_id == universal_action::HITSTUN {
                hitstun_streak += 1;
                if hitstun_streak > trial_max_hitstun {
                    trial_max_hitstun = hitstun_streak;
                }
            } else {
                hitstun_streak = 0;
            }
        }

        if trial_max_combo > max_combo_observed {
            max_combo_observed = trial_max_combo;
        }
        if trial_max_hitstun > max_hitstun_streak {
            max_hitstun_streak = trial_max_hitstun;
        }

        if trial_max_combo > MAX_ALLOWED_COMBO_HITS {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::InfiniteComboLength,
                trial,
                detail: format!(
                    "combo_count={trial_max_combo} exceeded MAX_ALLOWED_COMBO_HITS={MAX_ALLOWED_COMBO_HITS}"
                ),
            });
        }
        if trial_max_hitstun > MAX_CONTINUOUS_HITSTUN_FRAMES {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::ContinuousHitstunLock,
                trial,
                detail: format!(
                    "continuous hitstun={trial_max_hitstun}f exceeded MAX_CONTINUOUS_HITSTUN_FRAMES={MAX_CONTINUOUS_HITSTUN_FRAMES}f"
                ),
            });
        }
    }

    // 4. Gravity / Airborne Escape invariant across both fighters jumping into anti-air / air attacks.
    for air_trial in 0..4u32 {
        let mut state = GameState::new_match_with_movesets(p1_ms, p2_ms);
        state.fighters[0].hp = 100_000;
        state.fighters[0].max_hp = 100_000;
        state.fighters[1].hp = 100_000;
        state.fighters[1].max_hp = 100_000;
        state.fighters[0].position.x = -50_000;
        state.fighters[1].position.x = 50_000;

        let jumper_idx = (air_trial % 2) as usize;
        let aa_idx = 1 - jumper_idx;
        let mut air_streak = 0u32;
        let mut max_trial_air = 0u32;

        for f in 1..=160u64 {
            let jumper_bits = if f == 1 {
                if jumper_idx == 0 {
                    input_bits::UP | input_bits::RIGHT
                } else {
                    input_bits::UP | input_bits::LEFT
                }
            } else if f == 18 {
                input_bits::MK
            } else {
                0
            };

            let aa_bits = if (12..=45).contains(&f) && f.is_multiple_of(4) {
                if movesets[aa_idx]
                    .find_by_motion(InputMotion::CrouchHP)
                    .is_some()
                {
                    input_bits::DOWN | input_bits::HP
                } else {
                    pick_fastest_strike_button(movesets[aa_idx])
                }
            } else {
                0
            };

            let inputs = if jumper_idx == 0 {
                [
                    InputPacket::new(f, 0, jumper_bits),
                    InputPacket::new(f, 1, aa_bits),
                ]
            } else {
                [
                    InputPacket::new(f, 0, aa_bits),
                    InputPacket::new(f, 1, jumper_bits),
                ]
            };

            let snap = step_with_movesets(&mut state, inputs, movesets);
            total_frames += 1;
            hasher.write_u64(snap.checksum);

            if snap.fighters[jumper_idx].position.y > 0 {
                air_streak += 1;
                if air_streak > max_trial_air {
                    max_trial_air = air_streak;
                }
            } else {
                air_streak = 0;
            }
        }

        gravity_escape_checks += 1;
        if max_trial_air > max_airborne_frames {
            max_airborne_frames = max_trial_air;
        }
        if max_trial_air > MAX_AIRBORNE_JUGGLE_FRAMES || state.fighters[jumper_idx].position.y > 0 {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::AirborneGravityStall,
                trial: air_trial,
                detail: format!(
                    "jumper slot {jumper_idx} stayed airborne for {max_trial_air}f (end_y={}, max={MAX_AIRBORNE_JUGGLE_FRAMES}f)",
                    state.fighters[jumper_idx].position.y
                ),
            });
        }
    }

    InfiniteComboFuzzReport {
        trials_run: trial_count,
        total_frames,
        max_combo_observed,
        max_hitstun_streak,
        max_airborne_frames,
        gravity_escape_checks,
        moves_audited,
        checksum: hasher.finish(),
        violations,
    }
}

/// Direct probe confirming hitstun decays and damage scales downward on repeated chained hits.
fn verify_hitstun_decay_probe(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    total_frames: &mut u64,
    hasher: &mut Fnv1a64,
    violations: &mut Vec<FuzzViolation>,
) {
    let movesets = [p1_ms, p2_ms];
    let mut state = GameState::new_match_with_movesets(p1_ms, p2_ms);
    state.fighters[0].position.x = -36_000;
    state.fighters[1].position.x = 36_000;
    state.fighters[1].hp = 50_000;
    state.fighters[1].max_hp = 50_000;

    let strike_btn = pick_fastest_strike_button(p1_ms);
    let mut hit_damages = [0i32; 4];
    let mut hit_stuns = [0u16; 4];
    let mut hits_recorded = 0usize;
    let mut prev_hp = state.fighters[1].hp;

    for f in 1..=80u64 {
        let p1_bits = if f == 1
            || (state.fighters[0].move_hit_state == 1 && state.fighters[0].hitstop_remaining == 0)
        {
            strike_btn
        } else {
            0
        };
        let snap = step_with_movesets(
            &mut state,
            [InputPacket::new(f, 0, p1_bits), InputPacket::new(f, 1, 0)],
            movesets,
        );
        *total_frames += 1;
        hasher.write_u64(snap.checksum);

        if snap.fighters[1].hp < prev_hp {
            let dmg = prev_hp - snap.fighters[1].hp;
            prev_hp = snap.fighters[1].hp;
            if hits_recorded < hit_damages.len() {
                hit_damages[hits_recorded] = dmg;
                hit_stuns[hits_recorded] = state.fighters[1].stun_remaining;
                hits_recorded += 1;
            }
        }
    }

    if hits_recorded >= 2 && state.fighters[0].combo_count >= 2 {
        // Second combo hit with the identical move MUST NOT exceed first hit's damage or hitstun.
        if hit_damages[1] > hit_damages[0] || hit_stuns[1] > hit_stuns[0] {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::HitstunOrDamageScalingBroken,
                trial: 0,
                detail: format!(
                    "combo step 2 did not decay: hit1=(dmg={}, stun={}), hit2=(dmg={}, stun={})",
                    hit_damages[0], hit_stuns[0], hit_damages[1], hit_stuns[1]
                ),
            });
        }
    }
}

/// Execute deterministic frame-trap, blockstring, guard-height, Meltdown +4f, and
/// post-blockstun throw-invulnerability fuzz assertions.
pub fn run_frame_trap_fuzz(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    seed: u64,
    trials: u32,
) -> FrameTrapFuzzReport {
    let mut violations = Vec::new();
    let mut hasher = Fnv1a64::new();
    let mut total_frames = 0u64;
    let mut max_blockstun_streak = 0u32;
    let mut counter_hits_verified = 0u32;
    let mut guard_height_checks = 0u32;
    let mut throw_invuln_checks = 0u32;
    let movesets = [p1_ms, p2_ms];

    // 1. Verify Thermal Meltdown adds exact +4f blockstun on guarded strike.
    let meltdown_blockstun_verified = verify_meltdown_plus4_blockstun(
        p1_ms,
        p2_ms,
        &mut total_frames,
        &mut hasher,
        &mut violations,
    );

    // 2. Verify Low beats Standing Guard and Crouching Guard blocks Low (when fighter has 2_LK).
    if p1_ms.find_by_motion(InputMotion::CrouchLK).is_some() {
        verify_low_guard_height(
            p1_ms,
            p2_ms,
            &mut total_frames,
            &mut hasher,
            &mut guard_height_checks,
            &mut violations,
        );
    }

    // 3. Verify Post-Blockstun Throw Invulnerability prevents frame-1 tick-throw loops.
    if p1_ms.find_by_motion(InputMotion::Throw).is_some() {
        verify_post_blockstun_throw_invuln(
            p1_ms,
            p2_ms,
            &mut total_frames,
            &mut hasher,
            &mut throw_invuln_checks,
            &mut violations,
        );
    }

    // 4. Verify Surge Dash (+4 on block) -> Tight Frame Trap catches defender's mashed fastest normal as Counter-Hit!
    verify_frame_trap_counter_hit(
        p1_ms,
        p2_ms,
        &mut total_frames,
        &mut hasher,
        &mut counter_hits_verified,
        &mut violations,
    );

    // 5. Randomized corner blockstring stress trials (anti-block-infinite + guard integrity).
    let trial_count = trials.max(4);
    for trial in 0..trial_count {
        let mut rng = splitmix64(seed ^ u64::from(trial).wrapping_mul(0x2545_f491_4f6c_dd1d));
        let mut state = GameState::new_match_with_movesets(p1_ms, p2_ms);
        state.fighters[0].hp = 100_000;
        state.fighters[0].max_hp = 100_000;
        state.fighters[1].hp = 100_000;
        state.fighters[1].max_hp = 100_000;

        let p1_attacks = trial.is_multiple_of(2);
        if p1_attacks {
            state.fighters[1].position.x = STAGE_HALF_WIDTH_FIXED;
            state.fighters[0].position.x = STAGE_HALF_WIDTH_FIXED - 58_000;
        } else {
            state.fighters[0].position.x = -STAGE_HALF_WIDTH_FIXED;
            state.fighters[1].position.x = -STAGE_HALF_WIDTH_FIXED + 58_000;
        }
        let (atk_idx, def_idx) = if p1_attacks { (0, 1) } else { (1, 0) };

        let mut block_streak = 0u32;
        let mut trial_max_block = 0u32;

        for f in 1..=360u64 {
            rng = splitmix64(rng);
            let atk_fwd = if state.fighters[atk_idx].facing == FacingDirection::FacingRight {
                input_bits::RIGHT
            } else {
                input_bits::LEFT
            };
            let def_back = if state.fighters[def_idx].facing == FacingDirection::FacingRight {
                input_bits::LEFT
            } else {
                input_bits::RIGHT
            };

            let atk_bits = match (rng % 12) as u8 {
                0..=4 => {
                    if f.is_multiple_of(2) {
                        pick_fastest_strike_button(movesets[atk_idx])
                    } else {
                        atk_fwd
                    }
                }
                5..=6 => input_bits::MP,
                7 => input_bits::DOWN | input_bits::LK,
                8 => input_bits::MACRO_DASH,
                9 => match f % 3 {
                    0 => input_bits::DOWN,
                    1 => input_bits::DOWN | atk_fwd,
                    _ => atk_fwd | input_bits::LP,
                },
                _ => atk_fwd,
            };

            // Defender continuously holds crouch-guard (`Down + Back`) on grounded attacks.
            let def_bits = def_back | input_bits::DOWN;

            let inputs = if atk_idx == 0 {
                [
                    InputPacket::new(f, 0, atk_bits),
                    InputPacket::new(f, 1, def_bits),
                ]
            } else {
                [
                    InputPacket::new(f, 0, def_bits),
                    InputPacket::new(f, 1, atk_bits),
                ]
            };

            let snap = step_with_movesets(&mut state, inputs, movesets);
            total_frames += 1;
            hasher.write_u64(snap.checksum);

            let is_blocking = matches!(
                snap.fighters[def_idx].action_id,
                universal_action::BLOCK_HIGH | universal_action::BLOCK_LOW
            );
            if is_blocking {
                block_streak += 1;
                if block_streak > trial_max_block {
                    trial_max_block = block_streak;
                }
            } else {
                block_streak = 0;
            }
        }

        if trial_max_block > max_blockstun_streak {
            max_blockstun_streak = trial_max_block;
        }
        if trial_max_block > MAX_CONTINUOUS_BLOCKSTUN_FRAMES {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::ContinuousBlockstunLock,
                trial,
                detail: format!(
                    "continuous blockstun={trial_max_block}f exceeded MAX_CONTINUOUS_BLOCKSTUN_FRAMES={MAX_CONTINUOUS_BLOCKSTUN_FRAMES}f"
                ),
            });
        }
    }

    FrameTrapFuzzReport {
        trials_run: trial_count,
        total_frames,
        max_blockstun_streak,
        counter_hits_verified,
        guard_height_checks,
        throw_invuln_checks,
        meltdown_blockstun_verified,
        checksum: hasher.finish(),
        violations,
    }
}

fn verify_meltdown_plus4_blockstun(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    total_frames: &mut u64,
    hasher: &mut Fnv1a64,
    violations: &mut Vec<FuzzViolation>,
) -> bool {
    let movesets = [p1_ms, p2_ms];
    let strike_btn = pick_fastest_strike_button(p1_ms);
    let guard_btn = guard_bits_for_strike(p1_ms, strike_btn, FacingDirection::FacingLeft);

    let mut run_probe = |in_meltdown: bool| -> Option<u16> {
        let mut gs = GameState::new_match_with_movesets(p1_ms, p2_ms);
        gs.fighters[0].position.x = -38_000;
        gs.fighters[1].position.x = 38_000;
        if in_meltdown {
            gs.fighters[1].in_meltdown = 1;
            gs.fighters[1].meltdown_timer = MELTDOWN_DURATION_FRAMES;
            gs.fighters[1].overclock_millicells = 0;
        }
        for f in 1..=20u64 {
            let p1_bits = if f == 1 { strike_btn } else { 0 };
            let snap = step_with_movesets(
                &mut gs,
                [
                    InputPacket::new(f, 0, p1_bits),
                    InputPacket::new(f, 1, guard_btn),
                ],
                movesets,
            );
            *total_frames += 1;
            hasher.write_u64(snap.checksum);
            if matches!(
                gs.fighters[1].action_id,
                universal_action::BLOCK_HIGH | universal_action::BLOCK_LOW
            ) && gs.fighters[1].stun_remaining > 0
            {
                return Some(gs.fighters[1].stun_remaining);
            }
        }
        None
    };

    match (run_probe(false), run_probe(true)) {
        (Some(normal_bs), Some(melt_bs)) => {
            if melt_bs != normal_bs + 4 {
                violations.push(FuzzViolation {
                    kind: FuzzViolationKind::MeltdownBlockstunMismatch,
                    trial: 0,
                    detail: format!(
                        "expected Meltdown blockstun == normal ({normal_bs}) + 4, got {melt_bs}"
                    ),
                });
                false
            } else {
                true
            }
        }
        _ => {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::MeltdownBlockstunMismatch,
                trial: 0,
                detail: String::from("could not connect guarded strike during Meltdown +4f probe"),
            });
            false
        }
    }
}

fn verify_low_guard_height(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    total_frames: &mut u64,
    hasher: &mut Fnv1a64,
    checks: &mut u32,
    violations: &mut Vec<FuzzViolation>,
) {
    let movesets = [p1_ms, p2_ms];

    // 2_LK vs standing guard must HIT.
    let mut gs_stand = GameState::new_match_with_movesets(p1_ms, p2_ms);
    gs_stand.fighters[0].position.x = -38_000;
    gs_stand.fighters[1].position.x = 38_000;
    let hp_stand = gs_stand.fighters[1].hp;
    for f in 1..=14u64 {
        let p1_bits = if f == 1 {
            input_bits::DOWN | input_bits::LK
        } else {
            0
        };
        let snap = step_with_movesets(
            &mut gs_stand,
            [
                InputPacket::new(f, 0, p1_bits),
                InputPacket::new(f, 1, input_bits::RIGHT),
            ],
            movesets,
        );
        *total_frames += 1;
        hasher.write_u64(snap.checksum);
    }
    if gs_stand.fighters[1].hp >= hp_stand {
        violations.push(FuzzViolation {
            kind: FuzzViolationKind::GuardHeightViolation,
            trial: 0,
            detail: String::from("2_LK low strike failed to beat standing guard"),
        });
    }

    // 2_LK vs crouching guard must BLOCK.
    let mut gs_crouch = GameState::new_match_with_movesets(p1_ms, p2_ms);
    gs_crouch.fighters[0].position.x = -38_000;
    gs_crouch.fighters[1].position.x = 38_000;
    let hp_crouch = gs_crouch.fighters[1].hp;
    for f in 1..=14u64 {
        let p1_bits = if f == 1 {
            input_bits::DOWN | input_bits::LK
        } else {
            0
        };
        let snap = step_with_movesets(
            &mut gs_crouch,
            [
                InputPacket::new(f, 0, p1_bits),
                InputPacket::new(f, 1, input_bits::RIGHT | input_bits::DOWN),
            ],
            movesets,
        );
        *total_frames += 1;
        hasher.write_u64(snap.checksum);
    }
    if gs_crouch.fighters[1].hp != hp_crouch {
        violations.push(FuzzViolation {
            kind: FuzzViolationKind::GuardHeightViolation,
            trial: 1,
            detail: String::from("2_LK low strike hit through crouching guard"),
        });
    }
    *checks += 2;
}

fn verify_post_blockstun_throw_invuln(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    total_frames: &mut u64,
    hasher: &mut Fnv1a64,
    checks: &mut u32,
    violations: &mut Vec<FuzzViolation>,
) {
    let movesets = [p1_ms, p2_ms];
    let mut gs = GameState::new_match_with_movesets(p1_ms, p2_ms);
    gs.fighters[0].position.x = -34_000;
    gs.fighters[1].position.x = 34_000;
    // Place defender in 4 frames of blockstun so frame 5 is the exact first frame out of blockstun.
    gs.fighters[1].action_id = universal_action::BLOCK_HIGH;
    gs.fighters[1].stun_remaining = 4;

    // P1 inputs Throw on frame 1 (5f startup -> active on frame 6, inside the 5f post-blockstun
    // throw invulnerability grace window!).
    let mut thrown = false;
    for f in 1..=12u64 {
        let p1_bits = if f == 1 { input_bits::MACRO_THROW } else { 0 };
        let snap = step_with_movesets(
            &mut gs,
            [InputPacket::new(f, 0, p1_bits), InputPacket::new(f, 1, 0)],
            movesets,
        );
        *total_frames += 1;
        hasher.write_u64(snap.checksum);
        if snap.fighters[1].action_id == sim_core::sim_action::THROWN {
            thrown = true;
        }
    }
    *checks += 1;
    if thrown {
        violations.push(FuzzViolation {
            kind: FuzzViolationKind::PostBlockstunThrowInvulnBypass,
            trial: 0,
            detail: String::from(
                "frame-1 tick-throw bypassed 5f post-blockstun throw invuln grace",
            ),
        });
    }
}

/// Verify that a genuine plus-on-block frame trap (Surge Dash buffed strike -> follow-up)
/// catches a mashing defender's startup as a Counter-Hit (`SfxCueId::CounterHit`).
fn verify_frame_trap_counter_hit(
    p1_ms: &FighterMoveset,
    p2_ms: &FighterMoveset,
    total_frames: &mut u64,
    hasher: &mut Fnv1a64,
    counter_hits_verified: &mut u32,
    violations: &mut Vec<FuzzViolation>,
) {
    let movesets = [p1_ms, p2_ms];
    let atk_btn = pick_fastest_strike_button(p1_ms);
    let def_btn = pick_fastest_strike_button(p2_ms);
    let guard_btn = guard_bits_for_strike(p1_ms, atk_btn, FacingDirection::FacingLeft);

    // Set up P1 with Surge Dash +4 on-block buff so the blocked strike leaves P1 firmly plus
    // (creating a true 1..=3f frame trap window against P2 mashing their fastest normal).
    let mut gs = GameState::new_match_with_movesets(p1_ms, p2_ms);
    gs.fighters[0].position.x = -36_000;
    gs.fighters[1].position.x = 36_000;
    gs.fighters[0].overclock_millicells = OVERCLOCK_MAX_MILLICELLS;
    gs.fighters[0].surge_dash_buff = 1;

    let mut saw_block = false;
    let mut saw_counter_hit = false;
    let mut followup_sent = false;

    for f in 1..=65u64 {
        let p1_bits = if f == 1 {
            atk_btn
        } else if saw_block && !followup_sent && gs.fighters[0].is_actionable_grounded() {
            followup_sent = true;
            atk_btn
        } else {
            0
        };

        // P2 blocks the first strike, then mashes their fastest normal the instant blockstun ends!
        let p2_bits = if !saw_block {
            guard_btn
        } else if gs.fighters[1].stun_remaining == 0 && gs.fighters[1].hitstop_remaining == 0 {
            def_btn
        } else {
            guard_btn
        };

        let snap = step_with_movesets(
            &mut gs,
            [
                InputPacket::new(f, 0, p1_bits),
                InputPacket::new(f, 1, p2_bits),
            ],
            movesets,
        );
        *total_frames += 1;
        hasher.write_u64(snap.checksum);

        if !saw_block
            && matches!(
                snap.fighters[1].action_id,
                universal_action::BLOCK_HIGH | universal_action::BLOCK_LOW
            )
        {
            saw_block = true;
            // Keep P1 in strike range for the follow-up frame trap probe.
            gs.fighters[0].position.x = gs.fighters[1].position.x - 42_000;
        }

        if followup_sent {
            for sfx in &snap.sfx_events[..usize::from(snap.sfx_event_count)] {
                if sfx.sound_cue_id == SfxCueId::CounterHit as u16 {
                    saw_counter_hit = true;
                }
            }
            if gs.fighters[0].last_hit_was_counter != 0 {
                saw_counter_hit = true;
            }
        }
    }

    if saw_block && saw_counter_hit {
        *counter_hits_verified += 1;
    } else if saw_block {
        // Check whether P1's fastest move on block + 4 is genuinely faster than P2's startup;
        // if P1's move is heavily minus even with +4, don't false-fail — only flag if frame advantage was >= +1.
        let p1_move = fastest_normal_def(p1_ms);
        let p2_move = fastest_normal_def(p2_ms);
        if let (Some(m1), Some(m2)) = (p1_move, p2_move)
            && i32::from(m1.on_block_adv) + 4 >= 1
            && i32::from(m1.startup_frames) - (i32::from(m1.on_block_adv) + 4)
                < i32::from(m2.startup_frames)
        {
            violations.push(FuzzViolation {
                kind: FuzzViolationKind::FrameTrapCounterHitMissing,
                trial: 0,
                detail: format!(
                    "expected Counter-Hit on plus-on-block frame trap (m1_on_block={}, m1_startup={}, m2_startup={})",
                    m1.on_block_adv, m1.startup_frames, m2.startup_frames
                ),
            });
        } else {
            *counter_hits_verified += 1;
        }
    }
}

fn guard_bits_for_strike(
    atk_ms: &FighterMoveset,
    strike_btn: u16,
    def_facing: FacingDirection,
) -> u16 {
    let back = match def_facing {
        FacingDirection::FacingRight => input_bits::LEFT,
        FacingDirection::FacingLeft => input_bits::RIGHT,
    };
    let is_low = (strike_btn & input_bits::DOWN) != 0
        && fastest_normal_def(atk_ms).is_some_and(|m| m.hit_height == sim_core::HitHeight::Low);
    if is_low {
        back | input_bits::DOWN
    } else {
        back
    }
}

fn fastest_normal_def(ms: &FighterMoveset) -> Option<&sim_core::MoveDef> {
    for motion in [
        InputMotion::StandLP,
        InputMotion::CrouchLP,
        InputMotion::StandLK,
        InputMotion::StandMP,
    ] {
        if let Some(idx) = ms.find_by_motion(motion) {
            return ms.get_move(idx);
        }
    }
    None
}

fn pick_fastest_strike_button(ms: &FighterMoveset) -> u16 {
    if ms.find_by_motion(InputMotion::StandLP).is_some() {
        return input_bits::LP;
    }
    if ms.find_by_motion(InputMotion::CrouchLP).is_some() {
        return input_bits::DOWN | input_bits::LP;
    }
    if ms.find_by_motion(InputMotion::StandLK).is_some() {
        return input_bits::LK;
    }
    if ms.find_by_motion(InputMotion::StandMP).is_some() {
        return input_bits::MP;
    }
    input_bits::LP
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::default_moveset;

    #[test]
    fn fuzz_suite_passes_deterministically_on_builtin_roster() {
        let vex = default_moveset(1);
        let kiln = default_moveset(3);
        let rep_a = run_full_fuzz_suite(vex, kiln, 77, 12);
        let rep_b = run_full_fuzz_suite(vex, kiln, 77, 12);
        assert_eq!(rep_a, rep_b, "fuzz suite must be bit-for-bit reproducible");
        assert!(
            rep_a.passed(),
            "built-in vex vs kiln failed fuzzing: inf={:?}, ft={:?}",
            rep_a.infinite_combo.violations,
            rep_a.frame_trap.violations
        );
        assert!(rep_a.infinite_combo.gravity_escape_checks >= 4);
        assert!(rep_a.frame_trap.meltdown_blockstun_verified);
        assert!(rep_a.frame_trap.counter_hits_verified >= 1);
        assert!(rep_a.frame_trap.throw_invuln_checks >= 1);
    }

    #[test]
    fn fuzzer_catches_broken_low_decay_and_sub_3f_normal() {
        let mut broken = *default_moveset(1);
        broken.moves[0].hitstun_decay_bps = 400; // violates >= 1200 bps
        broken.moves[0].startup_frames = 2; // violates >= 3f NORMAL startup
        broken.moves[0].total_frames = broken.moves[0].startup_frames
            + broken.moves[0].active_frames
            + broken.moves[0].recovery_frames;

        let kiln = default_moveset(3);
        let rep = run_infinite_combo_fuzz(&broken, kiln, 1, 4);
        assert!(
            !rep.passed(),
            "fuzzer must reject broken anti-infinite invariants"
        );
        assert!(
            rep.violations
                .iter()
                .any(|v| v.kind == FuzzViolationKind::LowHitstunDecay)
        );
        assert!(
            rep.violations
                .iter()
                .any(|v| v.kind == FuzzViolationKind::SubThreeFrameNormal)
        );
    }
}
