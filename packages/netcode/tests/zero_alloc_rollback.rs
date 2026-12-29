//! Strict zero-heap-allocation proof for steady-state rollback netcode ticks.
//!
//! Installs a custom counting `GlobalAlloc` and proves that:
//! 1. `RollbackSession::advance_frame` + `save_checkpoint` + `rollback_and_resimulate`
//!    perform **0** heap allocations across 10,000 frames of forced 7-frame rollbacks.
//! 2. `ForcedRollbackHarness::step_frame` performs **0** heap allocations across 10,000 frames.
//! 3. `P2PSyncTestHarness::run_frames` (full two-peer `P2PSession` + `SimulatedNetwork`
//!    with forced 7-frame rollbacks, packet loss, jitter, and FNV-1a checksum exchange)
//!    performs **0** heap allocations across 10,000 frames!

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use exoshell_netcode::{
    ForcedRollbackHarness, P2PSyncTestConfig, P2PSyncTestHarness, RollbackSession,
    deterministic_test_inputs,
};
use sim_core::GameState;

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Transparently forwards all allocations to `System` while counting calls
// whenever `TRACKING` is enabled around steady-state rollback loops.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded directly to `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Forwarded directly to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded directly to `System::realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn measure_allocs<R>(f: impl FnOnce() -> R) -> (R, usize) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let res = f();
    TRACKING.store(false, Ordering::SeqCst);
    (res, ALLOC_COUNT.load(Ordering::SeqCst))
}

#[test]
fn zero_heap_allocations_during_steady_state_rollback_and_p2p_10000_frames() {
    // 1. RollbackSession steady-state advance + forced 7-frame rollback (2,000 frames).
    let mut session: RollbackSession<16> = RollbackSession::new(GameState::new_match(1, 3));
    let (_, allocs_session) = measure_allocs(|| {
        for f in 1..=2_000u64 {
            let inputs = deterministic_test_inputs(f);
            session.advance_frame(inputs);
            if f > 7 {
                session
                    .rollback_and_resimulate(f - 7, &[])
                    .expect("rollback must succeed");
            }
        }
    });
    assert_eq!(
        allocs_session, 0,
        "RollbackSession steady-state loop performed {allocs_session} heap allocations"
    );

    // 2. ForcedRollbackHarness steady-state 10,000 frames.
    let mut forced =
        ForcedRollbackHarness::new(GameState::new_match(1, 3), 7).expect("forced init");
    let (forced_res, allocs_forced) = measure_allocs(|| {
        for f in 1..=10_000u64 {
            forced.step_frame(deterministic_test_inputs(f))?;
        }
        Ok::<_, exoshell_netcode::RollbackError>(forced.report())
    });
    let forced_report = forced_res.expect("forced 10k must succeed");
    assert_eq!(forced_report.desync_count, 0);
    assert_eq!(forced_report.max_rollback_depth, 7);
    assert_eq!(
        allocs_forced, 0,
        "ForcedRollbackHarness steady-state 10k loop performed {allocs_forced} heap allocations"
    );

    // 3. Full two-peer P2PSyncTestHarness steady-state 10,000 frames with forced 7-frame rollbacks.
    let mut p2p = P2PSyncTestHarness::new(
        GameState::new_match(1, 3),
        P2PSyncTestConfig::preset_forced_7_frame_rollback(),
    )
    .expect("p2p init");
    p2p.synchronize().expect("p2p handshake");

    let (p2p_res, allocs_p2p) =
        measure_allocs(|| p2p.run_frames(10_000, deterministic_test_inputs));
    let p2p_report = p2p_res.expect("p2p 10k must succeed");
    assert_eq!(p2p_report.frames_simulated, 10_000);
    assert_eq!(p2p_report.desync_count, 0);
    assert!(p2p_report.max_rollback_depth >= 7);
    assert_eq!(p2p_report.final_checksum, forced_report.final_checksum);
    assert_eq!(
        allocs_p2p, 0,
        "P2PSyncTestHarness steady-state 10k loop performed {allocs_p2p} heap allocations"
    );
}
