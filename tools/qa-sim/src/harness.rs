//! Core Phase 1 verification harness:
//! 1. Loads real `data/fighters/{vex-09,kiln-4}/fighter.yaml` into `sim_core::FighterMoveset`
//! 2. Tick-by-tick dual-run determinism replay (`0 desyncs` over 10,000 frames) via `step_with_movesets`
//! 3. Forced 7-frame rollback & two-peer GGPO P2P rollback sync test (`penance-netcode`)
//! 4. Zero-per-tick-heap-allocation proof across both `step_with_movesets` and rollback loops

use std::fs;
use std::path::Path;

use penance_contracts::{Fnv1a64, SfxCueId};
use penance_netcode::{
    ForcedRollbackHarness, P2PSyncTestConfig, P2PSyncTestHarness, RollbackError,
};
use sim_core::{FighterMoveset, GameState, default_moveset, sim_action, step_with_movesets};

use crate::scenario::phase1_match_inputs;

/// Map fighter slug to stable contract numeric ID.
pub fn fighter_slug_to_id(slug: &str) -> u32 {
    match slug {
        "vex-09" => 1,
        "sister-null" => 2,
        "kiln-4" => 3,
        "archivist-kane" => 4,
        _ => 1,
    }
}

/// Load a `sim_core::FighterMoveset` directly from `data/fighters/<slug>/fighter.yaml`.
///
/// Heap-allocated once in a `Box` during initialization (never inside the hot loop).
pub fn load_sim_moveset_from_yaml(
    fighters_dir: &Path,
    slug: &str,
) -> Result<Box<FighterMoveset>, String> {
    let path = fighters_dir.join(slug).join("fighter.yaml");
    let raw =
        fs::read_to_string(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let parsed = FighterMoveset::parse_yaml(&raw)
        .map_err(|e| format!("sim-core parse_yaml failed for {}: {e:?}", path.display()))?;
    Ok(Box::new(parsed))
}

/// Load fighter movesets from `data/fighters/<slug>/fighter.yaml` when available,
/// falling back to `sim_core::default_moveset` only if no directory exists.
pub fn load_match_movesets(
    fighters_dir: Option<&Path>,
    p1_slug: &str,
    p2_slug: &str,
) -> Result<(Box<FighterMoveset>, Box<FighterMoveset>, bool), String> {
    if let Some(dir) = fighters_dir {
        let m1 = load_sim_moveset_from_yaml(dir, p1_slug)?;
        let m2 = load_sim_moveset_from_yaml(dir, p2_slug)?;
        Ok((m1, m2, true))
    } else {
        let m1 = Box::new(*default_moveset(fighter_slug_to_id(p1_slug)));
        let m2 = Box::new(*default_moveset(fighter_slug_to_id(p2_slug)));
        Ok((m1, m2, false))
    }
}

/// Telemetry and parity summary from the dual-run determinism replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DualRunReport {
    /// Total simulated frames.
    pub frames: u64,
    /// Final checksum of Run A.
    pub final_checksum_a: u64,
    /// Final checksum of Run B.
    pub final_checksum_b: u64,
    /// Rolling FNV-1a digest across every per-tick checksum (`1..=frames`).
    pub rolling_digest_a: u64,
    /// Rolling FNV-1a digest across every per-tick checksum (`1..=frames`).
    pub rolling_digest_b: u64,
    /// Number of ticks where Run A and Run B diverged (must be `0`).
    pub desyncs: u64,
    /// First frame index where a divergence occurred, if any.
    pub first_desync_frame: Option<u64>,
    /// Heap allocations observed during the isolated `step_with_movesets` + snapshot loop.
    pub tick_heap_allocs: usize,
    /// Rounds played across the replay (auto-advancing on KO/timeout while persisting Penance).
    pub rounds_played: u32,
    /// Total SFX events emitted across the match.
    pub total_sfx_events: u64,
    /// Total VFX events emitted across the match.
    pub total_vfx_events: u64,
    /// Total camera impulses emitted across the match.
    pub total_camera_impulses: u64,
    /// Total fighter-frames spent in Thermal Meltdown.
    pub meltdown_fighter_frames: u64,
    /// Total fighter-frames spent airborne (`position.y > 0`).
    pub airborne_fighter_frames: u64,
    /// Total frames where at least one active hitbox was exported in `FrameSnapshot`.
    pub active_hitbox_frames: u64,
    /// Total throw connects/techs observed via SFX cues.
    pub throw_events: u64,
    /// Total Penance Super activations (L1/L2/L3) observed via SFX cues.
    pub super_activations: u64,
}

impl DualRunReport {
    /// Returns `true` when Run A and Run B matched bit-for-bit on every single tick.
    pub fn is_deterministic(&self) -> bool {
        self.desyncs == 0
            && self.final_checksum_a == self.final_checksum_b
            && self.rolling_digest_a == self.rolling_digest_b
    }
}

#[inline]
fn maybe_advance_round(state: &mut GameState, p1: &FighterMoveset, p2: &FighterMoveset) -> bool {
    let ko = state.fighters[0].action_id == sim_action::KO
        || state.fighters[1].action_id == sim_action::KO;
    if ko || state.round_timer_frames == 0 {
        state.start_next_round(p1, p2);
        return true;
    }
    false
}

/// Execute:
/// 1. An isolated single-run `frames`-tick `step_with_movesets(...)` + snapshot loop inside
///    `measure_allocs` (proving strictly `0` per-tick heap allocations).
/// 2. A lockstep dual-run replay comparing Run A and Run B on every single tick (`1..=frames`)
///    to prove exact tick-by-tick state hash and snapshot parity (`0 desyncs`).
pub fn run_dual_determinism_replay<F>(
    p1_moveset: &FighterMoveset,
    p2_moveset: &FighterMoveset,
    frames: u64,
    seed: u64,
    measure_allocs: F,
) -> DualRunReport
where
    F: FnOnce(&mut dyn FnMut()) -> usize,
{
    let initial_state = GameState::new_match_with_movesets(p1_moveset, p2_moveset);
    let movesets = [p1_moveset, p2_moveset];

    // Pre-allocate states on the heap before entering any allocation-tracked hot loop.
    let mut isolated = Box::new(initial_state);
    let mut isolated_digest = Fnv1a64::new();

    let tick_heap_allocs = measure_allocs(&mut || {
        for frame in 1..=frames {
            let inputs = phase1_match_inputs(frame, seed);
            let snap = step_with_movesets(&mut isolated, inputs, movesets);
            isolated_digest.write_u64(snap.checksum);
            let _ = maybe_advance_round(&mut isolated, p1_moveset, p2_moveset);
        }
    });

    // Lockstep dual-run tick-by-tick parity check (Run A vs Run B).
    let mut run_a = Box::new(initial_state);
    let mut run_b = Box::new(initial_state);
    let mut digest_a = Fnv1a64::new();
    let mut digest_b = Fnv1a64::new();
    let mut desyncs = 0u64;
    let mut first_desync_frame = None;
    let mut rounds_played = 1u32;
    let mut total_sfx_events = 0u64;
    let mut total_vfx_events = 0u64;
    let mut total_camera_impulses = 0u64;
    let mut meltdown_fighter_frames = 0u64;
    let mut airborne_fighter_frames = 0u64;
    let mut active_hitbox_frames = 0u64;
    let mut throw_events = 0u64;
    let mut super_activations = 0u64;

    for frame in 1..=frames {
        let inputs = phase1_match_inputs(frame, seed);
        let snap_a = step_with_movesets(&mut run_a, inputs, movesets);
        let snap_b = step_with_movesets(&mut run_b, inputs, movesets);

        digest_a.write_u64(snap_a.checksum);
        digest_b.write_u64(snap_b.checksum);

        if snap_a.checksum != snap_b.checksum || snap_a != snap_b {
            desyncs += 1;
            if first_desync_frame.is_none() {
                first_desync_frame = Some(frame);
            }
        }

        total_sfx_events += u64::from(snap_a.sfx_event_count);
        total_vfx_events += u64::from(snap_a.vfx_event_count);
        total_camera_impulses += u64::from(snap_a.camera_impulse_count);

        for sfx in &snap_a.sfx_events[..usize::from(snap_a.sfx_event_count)] {
            if let Some(cue) = SfxCueId::from_u16(sfx.sound_cue_id) {
                match cue {
                    SfxCueId::ThrowConnect | SfxCueId::ThrowTech => throw_events += 1,
                    SfxCueId::SuperActivateL1
                    | SfxCueId::SuperActivateL2
                    | SfxCueId::SuperActivateL3 => super_activations += 1,
                    _ => {}
                }
            }
        }

        let mut frame_had_hitbox = false;
        for f in &snap_a.fighters {
            if f.in_meltdown != 0 {
                meltdown_fighter_frames += 1;
            }
            if f.position.y > 0 {
                airborne_fighter_frames += 1;
            }
            if f.active_hitbox_count > 0 {
                frame_had_hitbox = true;
            }
        }
        if frame_had_hitbox {
            active_hitbox_frames += 1;
        }

        if maybe_advance_round(&mut run_a, p1_moveset, p2_moveset) {
            rounds_played += 1;
        }
        let _ = maybe_advance_round(&mut run_b, p1_moveset, p2_moveset);
    }

    let rolling_digest_a = digest_a.finish();
    let rolling_digest_b = digest_b.finish();
    if isolated.checksum != run_a.checksum || isolated_digest.finish() != rolling_digest_a {
        desyncs += 1;
        if first_desync_frame.is_none() {
            first_desync_frame = Some(frames);
        }
    }

    DualRunReport {
        frames,
        final_checksum_a: run_a.checksum,
        final_checksum_b: run_b.checksum,
        rolling_digest_a,
        rolling_digest_b,
        desyncs,
        first_desync_frame,
        tick_heap_allocs,
        rounds_played,
        total_sfx_events,
        total_vfx_events,
        total_camera_impulses,
        meltdown_fighter_frames,
        airborne_fighter_frames,
        active_hitbox_frames,
        throw_events,
        super_activations,
    }
}

/// Summary of the forced `rollback_depth`-frame rollback & 2-peer P2P sync test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollbackSyncReport {
    /// Total simulated frames.
    pub frames: u64,
    /// Forced rollback window in frames (Phase 1 gate = `7`).
    pub rollback_depth: u64,
    /// Forced-rollback harness authoritative final checksum.
    pub forced_checksum: u64,
    /// Two-peer P2P GGPO forced-7f rollback final checksum (must equal `forced_checksum`).
    pub p2p_checksum: u64,
    /// Total forced rollback restore+resimulate operations executed.
    pub forced_rollbacks_executed: u64,
    /// Total two-peer P2P rollbacks executed across Peer 0 + Peer 1.
    pub p2p_rollbacks_executed: u64,
    /// Deepest rollback depth observed in the two-peer P2P session.
    pub p2p_max_rollback_depth: u64,
    /// Cumulative checksum verifications passed across forced + P2P harnesses.
    pub checksum_verifications: u64,
    /// Number of checksum desyncs observed (must be `0`).
    pub desyncs: u64,
    /// Heap allocations observed inside the 10,000-frame forced rollback loop (must be `0`).
    pub forced_rollback_heap_allocs: usize,
    /// Heap allocations observed inside the 10,000-frame 2-peer P2P rollback loop (must be `0`).
    pub p2p_rollback_heap_allocs: usize,
}

/// Run the full `penance-netcode` rollback sync verification suite against `sim-core`:
///
/// 1. `ForcedRollbackHarness::new(initial_state, rollback_depth)`: forces a full
///    `rollback_depth`-frame restore & fast-forward on every eligible frame across `frames`
///    using our Vex-09 vs Kiln-4 scenario, asserting `0 desyncs` and `0` per-tick allocations.
/// 2. `P2PSyncTestHarness::new(initial_state, P2PSyncTestConfig::preset_forced_7_frame_rollback())`:
///    synchronizes two GGPO peers over a fault-injected loopback network (burst blackouts,
///    jitter, packet loss, reordering, duplication), runs `frames` frames verifying
///    Reference == Peer 0 == Peer 1 frame-by-frame, asserting `0 desyncs`, `max_rollback_depth >= 7`,
///    and `0` steady-state heap allocations.
pub fn run_forced_rollback_suite<F>(
    initial_state: GameState,
    frames: u64,
    seed: u64,
    rollback_depth: u64,
    mut measure_allocs: F,
) -> Result<RollbackSyncReport, RollbackError>
where
    F: FnMut(&mut dyn FnMut()) -> usize,
{
    // 1) Pre-allocated ForcedRollbackHarness (0 steady-state allocs).
    let mut forced_harness = ForcedRollbackHarness::new(initial_state, rollback_depth)?;
    let mut forced_err: Option<RollbackError> = None;

    let forced_rollback_heap_allocs = measure_allocs(&mut || {
        for frame in 1..=frames {
            let inputs = phase1_match_inputs(frame, seed);
            if let Err(e) = forced_harness.step_frame(inputs) {
                forced_err = Some(e);
                return;
            }
        }
    });
    if let Some(err) = forced_err {
        return Err(err);
    }
    let forced_rep = forced_harness.report();

    // 2) Pre-allocated two-peer P2PSyncTestHarness (forced 7-frame rollback profile, 0 steady-state allocs).
    let p2p_cfg = P2PSyncTestConfig::preset_forced_7_frame_rollback();
    let mut p2p_harness = P2PSyncTestHarness::new(initial_state, p2p_cfg)?;
    p2p_harness.synchronize()?;

    let mut p2p_result: Option<Result<penance_netcode::SyncTestReport, RollbackError>> = None;
    let p2p_rollback_heap_allocs = measure_allocs(&mut || {
        p2p_result = Some(p2p_harness.run_frames(frames, |f| phase1_match_inputs(f, seed)));
    });
    let p2p_rep = p2p_result.expect("p2p run_frames executed")?;

    let mut desyncs = forced_rep.desync_count.saturating_add(p2p_rep.desync_count);
    if forced_rep.final_checksum != p2p_rep.final_checksum {
        desyncs = desyncs.saturating_add(1);
    }

    Ok(RollbackSyncReport {
        frames,
        rollback_depth,
        forced_checksum: forced_rep.final_checksum,
        p2p_checksum: p2p_rep.final_checksum,
        forced_rollbacks_executed: forced_rep.total_rollbacks,
        p2p_rollbacks_executed: p2p_rep.total_rollbacks,
        p2p_max_rollback_depth: p2p_rep.max_rollback_depth,
        checksum_verifications: forced_rep
            .checksum_verifications
            .saturating_add(p2p_rep.checksum_verifications),
        desyncs,
        forced_rollback_heap_allocs,
        p2p_rollback_heap_allocs,
    })
}
