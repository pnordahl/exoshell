//! Phase 2 Integration Verification Gate (`WS7`).
//!
//! Proves:
//! 1. All 4 vertical-slice fighters (`vex-09`, `kiln-4`, `sister-null`, `archivist-kane`)
//!    parse cleanly from `data/fighters/<slug>/fighter.yaml` into `sim_core::FighterMoveset`.
//! 2. Tiered CPU behavior trees (`Rookie`, `Acolyte`, `Veteran`, `Master`, `Grandmaster`)
//!    execute deterministically with strictly `0` heap allocations inside the hot simulation
//!    and AI evaluation tick loop.
//! 3. Skill monotonicity: `Grandmaster` decisively defeats `Rookie` across reproducible seeds.
//! 4. All 16 matchups (`4x4` roster) pass both:
//!    - Deterministic AI-vs-AI dual-run parity (`0` desyncs)
//!    - Full Infinite-Combo & Frame-Trap Fuzz Assertion Suite (`0` violations)
//! 5. Regression guard: synthetic infinite/broken movesets are caught by the fuzzer.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use qa_sim::ai::{AiMatchConfig, CpuTier, MatchWinner, run_ai_match, verify_ai_match_determinism};
use qa_sim::fighter_loader::resolve_fighters_dir;
use qa_sim::fuzz::{
    FuzzViolationKind, MAX_ALLOWED_COMBO_HITS, MAX_CONTINUOUS_BLOCKSTUN_FRAMES,
    MAX_CONTINUOUS_HITSTUN_FRAMES, run_full_fuzz_suite, run_infinite_combo_fuzz,
};
use qa_sim::harness::load_sim_moveset_from_yaml;

const ROSTER: [&str; 4] = ["vex-09", "kiln-4", "sister-null", "archivist-kane"];

struct Phase2CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static SERIALIZE_ALLOC_TEST: Mutex<()> = Mutex::new(());

// SAFETY: Delegates directly to `System` while counting allocations inside tracked tick loops.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Phase2CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded verbatim to `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded verbatim to `System::alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Forwarded verbatim to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded verbatim to `System::realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Phase2CountingAllocator = Phase2CountingAllocator;

fn measure_loop_allocs(f: &mut dyn FnMut()) -> usize {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    f();
    TRACKING.store(false, Ordering::SeqCst);
    ALLOC_COUNT.load(Ordering::SeqCst)
}

#[test]
fn phase2_ai_tiers_zero_alloc_determinism_and_skill_progression() {
    let _guard = SERIALIZE_ALLOC_TEST.lock().expect("mutex poisoned");

    let fighters_dir = resolve_fighters_dir(None).expect("data/fighters must exist");
    let vex = load_sim_moveset_from_yaml(&fighters_dir, "vex-09").expect("vex-09 yaml");
    let kiln = load_sim_moveset_from_yaml(&fighters_dir, "kiln-4").expect("kiln-4 yaml");

    // 1. Every CPU tier from Rookie -> Grandmaster runs with 0 per-tick heap allocations
    //    and bit-for-bit dual-run determinism.
    for &tier in CpuTier::ALL {
        let cfg = AiMatchConfig {
            p1_tier: tier,
            p2_tier: tier,
            seed: 1_000 + u64::from(tier as u8),
            rounds_to_win: 1,
            max_frames: 2_400,
        };
        let rep = run_ai_match(&vex, &kiln, cfg, measure_loop_allocs);
        assert_eq!(
            rep.tick_heap_allocs, 0,
            "tier {:?} allocated {} times inside hot AI+sim tick loop",
            tier, rep.tick_heap_allocs
        );
        let (rep_verify, det) = verify_ai_match_determinism(&vex, &kiln, cfg);
        assert!(det, "tier {:?} failed bit-for-bit determinism", tier);
        assert_eq!(rep.final_checksum, rep_verify.final_checksum);
        assert_eq!(rep.rolling_digest, rep_verify.rolling_digest);
    }

    // 2. Verify Grandmaster decisively defeats Rookie across reproducible seeds.
    let mut gm_wins = 0u32;
    for seed in 0..6u64 {
        let cfg = AiMatchConfig {
            p1_tier: CpuTier::Grandmaster,
            p2_tier: CpuTier::Rookie,
            seed: 500 + seed,
            rounds_to_win: 1,
            max_frames: 3_600,
        };
        let rep = run_ai_match(&vex, &vex, cfg, |f| {
            f();
            0
        });
        if rep.winner == MatchWinner::Player1 {
            gm_wins += 1;
        }
    }
    assert!(
        gm_wins >= 5,
        "Grandmaster must beat Rookie >= 5/6 times, got {gm_wins}/6"
    );
}

#[test]
fn phase2_all_16_matchups_ai_determinism_and_infinite_frame_trap_fuzz_gate() {
    let _guard = SERIALIZE_ALLOC_TEST.lock().expect("mutex poisoned");
    let fighters_dir = resolve_fighters_dir(None).expect("data/fighters must exist");
    let loaded: Vec<(&str, Box<sim_core::FighterMoveset>)> = ROSTER
        .iter()
        .map(|&slug| {
            let ms = load_sim_moveset_from_yaml(&fighters_dir, slug)
                .unwrap_or_else(|e| panic!("failed to load {slug}: {e}"));
            (slug, ms)
        })
        .collect();

    assert_eq!(loaded.len(), 4);

    let mut matchups_checked = 0usize;
    for (p1_idx, (p1_slug, p1_ms)) in loaded.iter().enumerate() {
        for (p2_idx, (p2_slug, p2_ms)) in loaded.iter().enumerate() {
            matchups_checked += 1;
            let seed = (p1_idx as u64) * 100 + (p2_idx as u64) + 1;

            // A. Deterministic Grandmaster vs Grandmaster AI match parity.
            let ai_cfg = AiMatchConfig {
                p1_tier: CpuTier::Grandmaster,
                p2_tier: CpuTier::Grandmaster,
                seed,
                rounds_to_win: 1,
                max_frames: 1_800,
            };
            let (ai_rep, ai_det) = verify_ai_match_determinism(p1_ms, p2_ms, ai_cfg);
            assert!(
                ai_det,
                "AI match {p1_slug} vs {p2_slug} failed determinism check"
            );
            assert!(ai_rep.frames_simulated > 0);
            assert_ne!(ai_rep.final_checksum, 0);

            // B. Infinite-Combo + Frame-Trap Fuzz Assertion Suite.
            let fuzz_a = run_full_fuzz_suite(p1_ms, p2_ms, seed, 8);
            let fuzz_b = run_full_fuzz_suite(p1_ms, p2_ms, seed, 8);
            assert_eq!(
                fuzz_a, fuzz_b,
                "Fuzz suite {p1_slug} vs {p2_slug} must be bit-for-bit deterministic"
            );
            assert!(
                fuzz_a.passed(),
                "Fuzz violations in {p1_slug} vs {p2_slug}: infinite={:?}, frame_trap={:?}",
                fuzz_a.infinite_combo.violations,
                fuzz_a.frame_trap.violations
            );
            assert!(fuzz_a.infinite_combo.max_combo_observed <= MAX_ALLOWED_COMBO_HITS);
            assert!(fuzz_a.infinite_combo.max_hitstun_streak <= MAX_CONTINUOUS_HITSTUN_FRAMES);
            assert!(fuzz_a.frame_trap.max_blockstun_streak <= MAX_CONTINUOUS_BLOCKSTUN_FRAMES);
            assert!(fuzz_a.infinite_combo.gravity_escape_checks >= 4);
            assert!(fuzz_a.frame_trap.meltdown_blockstun_verified);
        }
    }

    assert_eq!(matchups_checked, 16, "must verify all 16 (4x4) matchups");
}

#[test]
fn phase2_fuzzer_rejects_synthetic_broken_moveset() {
    let _guard = SERIALIZE_ALLOC_TEST.lock().expect("mutex poisoned");
    let fighters_dir = resolve_fighters_dir(None).expect("data/fighters must exist");
    let mut broken = *load_sim_moveset_from_yaml(&fighters_dir, "vex-09").expect("vex-09 yaml");
    let kiln = load_sim_moveset_from_yaml(&fighters_dir, "kiln-4").expect("kiln-4 yaml");

    broken.moves[0].hitstun_decay_bps = 100;
    broken.moves[0].total_frames = broken.moves[0].total_frames.saturating_add(5);

    let rep = run_infinite_combo_fuzz(&broken, &kiln, 42, 4);
    assert!(!rep.passed());
    assert!(
        rep.violations
            .iter()
            .any(|v| v.kind == FuzzViolationKind::LowHitstunDecay)
    );
    assert!(
        rep.violations
            .iter()
            .any(|v| v.kind == FuzzViolationKind::FrameSumMismatch)
    );
}
