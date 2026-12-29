//! Phase 1 Integration Verification Gate (`WS7`).
//!
//! Proves:
//! 1. `data/fighters/vex-09/fighter.yaml` (34 moves) and `data/fighters/kiln-4/fighter.yaml`
//!    (36 moves) parse cleanly via `sim_core::FighterMoveset::parse_yaml`.
//! 2. 10,000-frame Vex-09 vs Kiln-4 deterministic dual-run replay achieves `0` tick-by-tick desyncs.
//! 3. 10,000-frame forced 7-frame rollback + 2-peer GGPO P2P rollback sync tests (`exoshell-netcode`)
//!    achieve `0` desyncs against the clean reference simulation.
//! 4. Strictly `0` heap allocations occur inside the 10,000-frame `step_with_movesets(...)` +
//!    snapshot loop, the 10,000-frame forced 7-frame rollback loop, and the 10,000-frame 2-peer
//!    P2P rollback loop.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use qa_sim::fighter_loader::resolve_fighters_dir;
use qa_sim::harness::{
    load_sim_moveset_from_yaml, run_dual_determinism_replay, run_forced_rollback_suite,
};
use sim_core::{GameState, MAX_GAME_STATE_BYTES};

struct TestCountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static SERIALIZE_ALLOC_TEST: Mutex<()> = Mutex::new(());

// SAFETY: Delegates directly to `System` while counting allocations during tracked loops.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for TestCountingAllocator {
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
static GLOBAL: TestCountingAllocator = TestCountingAllocator;

fn measure_loop_allocs(f: &mut dyn FnMut()) -> usize {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    f();
    TRACKING.store(false, Ordering::SeqCst);
    ALLOC_COUNT.load(Ordering::SeqCst)
}

#[test]
fn phase1_ten_thousand_frame_determinism_rollback_and_zero_alloc_gate() {
    let _guard = SERIALIZE_ALLOC_TEST.lock().expect("mutex poisoned");

    // 1. Verify GameState POD budget.
    assert!(
        std::mem::size_of::<GameState>() <= MAX_GAME_STATE_BYTES,
        "GameState exceeds 64 KiB budget"
    );

    // 2. Load real Vex-09 and Kiln-4 YAML definitions via sim_core::FighterMoveset::parse_yaml.
    let fighters_dir =
        resolve_fighters_dir(None).expect("data/fighters directory must exist in repo");
    let vex = load_sim_moveset_from_yaml(&fighters_dir, "vex-09")
        .expect("vex-09 fighter.yaml must parse via sim-core");
    let kiln = load_sim_moveset_from_yaml(&fighters_dir, "kiln-4")
        .expect("kiln-4 fighter.yaml must parse via sim-core");

    assert_eq!(vex.fighter_id, 1);
    assert!(vex.move_count >= 30, "Vex-09 full greybox moveset expected");
    assert_eq!(kiln.fighter_id, 3);
    assert!(
        kiln.move_count >= 30,
        "Kiln-4 full greybox moveset expected"
    );

    // 3. 10,000-frame Vex-09 vs Kiln-4 deterministic dual-run replay + 0-alloc proof.
    let dual = run_dual_determinism_replay(&vex, &kiln, 10_000, 0, measure_loop_allocs);
    assert!(
        dual.is_deterministic(),
        "dual-run determinism failed: {dual:?}"
    );
    assert_eq!(dual.desyncs, 0, "expected 0 dual-run desyncs");
    assert_eq!(
        dual.tick_heap_allocs, 0,
        "expected strictly 0 heap allocations in 10,000-frame step_with_movesets+snapshot loop"
    );
    assert!(
        dual.airborne_fighter_frames > 0,
        "scenario must exercise jumps"
    );
    assert!(
        dual.active_hitbox_frames > 0,
        "scenario must exercise active attack hitboxes"
    );
    assert!(
        dual.meltdown_fighter_frames > 0,
        "scenario must exercise Overclock exhaustion and Thermal Meltdown"
    );
    assert!(
        dual.total_sfx_events > 0,
        "scenario must emit SFX events into FrameSnapshot"
    );

    // 4. 10,000-frame forced 7-frame rollback + 2-peer GGPO P2P sync test + 0-alloc proof.
    let initial_state = GameState::new_match_with_movesets(&vex, &kiln);
    let rb = run_forced_rollback_suite(initial_state, 10_000, 0, 7, measure_loop_allocs)
        .expect("forced 7-frame rollback + P2P suite must succeed");
    assert_eq!(rb.desyncs, 0, "expected 0 rollback desyncs: {rb:?}");
    assert_eq!(rb.forced_checksum, rb.p2p_checksum);
    assert_eq!(rb.forced_rollbacks_executed, 10_000 - 7);
    assert!(rb.p2p_rollbacks_executed > 0);
    assert!(
        rb.p2p_max_rollback_depth >= 7,
        "2-peer P2P test must hit >= 7-frame rollbacks, got {}",
        rb.p2p_max_rollback_depth
    );
    assert_eq!(
        rb.forced_rollback_heap_allocs, 0,
        "expected strictly 0 heap allocations in 10,000-frame forced 7-frame rollback loop"
    );
    assert_eq!(
        rb.p2p_rollback_heap_allocs, 0,
        "expected strictly 0 heap allocations in 10,000-frame 2-peer P2P rollback loop"
    );
}
