//! Integration test proving strictly ZERO heap allocations during `sim-core`
//! tick execution, snapshot extraction, and `fighter.yaml` moveset parsing.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use penance_contracts::{InputPacket, PENANCE_MAX_MILLISTOCKS, input_bits};
use sim_core::{
    FighterMoveset, GameState, MAX_GAME_STATE_BYTES, decode_super_freeze_from_snapshot, step,
    step_with_movesets,
};

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Direct pass-through to `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Direct pass-through to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Direct pass-through to `System::realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn zero_heap_allocations_across_10000_ticks_and_yaml_parse() {
    assert!(core::mem::size_of::<GameState>() <= MAX_GAME_STATE_BYTES);

    let vex_yaml = include_str!("../../../data/fighters/vex-09/fighter.yaml");
    let kiln_yaml = include_str!("../../../data/fighters/kiln-4/fighter.yaml");
    let null_yaml = include_str!("../../../data/fighters/sister-null/fighter.yaml");
    let kane_yaml = include_str!("../../../data/fighters/archivist-kane/fighter.yaml");

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);

    // 1. Parse all four YAML movesets with zero heap allocations.
    let vex = FighterMoveset::parse_yaml(vex_yaml).expect("vex-09 YAML parses");
    let kiln = FighterMoveset::parse_yaml(kiln_yaml).expect("kiln-4 YAML parses");
    let null = FighterMoveset::parse_yaml(null_yaml).expect("sister-null YAML parses");
    let kane = FighterMoveset::parse_yaml(kane_yaml).expect("archivist-kane YAML parses");

    // 2. Run 5,000 ticks with default `step(...)` + 5,000 ticks with `step_with_movesets(...)`.
    let mut gs = GameState::new_match(1, 3);
    for frame in 1..=5_000u64 {
        let p1 = match frame % 18 {
            0..=3 => input_bits::RIGHT,
            4 => input_bits::LP,
            5 => input_bits::DOWN | input_bits::MK,
            6 => input_bits::MP | input_bits::MK,
            7 => input_bits::UP | input_bits::RIGHT,
            8 => input_bits::MACRO_THROW,
            9..=11 => input_bits::LEFT,
            12 => input_bits::MACRO_DASH,
            13 => input_bits::MACRO_BREACH,
            14 => input_bits::DOWN | input_bits::RIGHT,
            15 => input_bits::RIGHT | input_bits::LP | input_bits::MP,
            _ => 0,
        };
        let p2 = match frame % 15 {
            0..=3 => input_bits::LEFT,
            4 => input_bits::HP,
            5 => input_bits::DOWN | input_bits::LK,
            6 => input_bits::MACRO_PARRY,
            7 => input_bits::UP | input_bits::LEFT,
            8 => input_bits::LP | input_bits::LK,
            9..=11 => input_bits::RIGHT,
            12 => input_bits::MACRO_DASH,
            _ => 0,
        };
        let snap = step(
            &mut gs,
            [
                InputPacket::new(frame, 0, p1),
                InputPacket::new(frame, 1, p2),
            ],
        );
        core::hint::black_box(snap.checksum);
    }

    let mut gs_yaml = GameState::new_match_with_movesets(&vex, &kiln);
    for frame in 1..=5_000u64 {
        let p1 = if frame % 7 == 0 {
            input_bits::LP
        } else {
            input_bits::RIGHT
        };
        let p2 = if frame % 9 == 0 {
            input_bits::MACRO_THROW
        } else {
            input_bits::LEFT
        };
        let snap = step_with_movesets(
            &mut gs_yaml,
            [
                InputPacket::new(frame, 0, p1),
                InputPacket::new(frame, 1, p2),
            ],
            [&vex, &kiln],
        );
        core::hint::black_box(snap.checksum);
    }

    // 3. Phase 2 zero-alloc proof: Archivist Kane vs Sister Null exercising Servo Trap,
    //    Tithe Laser detonation, Air Condemnation, Air Synapse Shredder, and L3 Super Freeze.
    let mut gs_p2 = GameState::new_match_with_movesets(&kane, &null);
    gs_p2.fighters[0].penance_millistocks = PENANCE_MAX_MILLISTOCKS;
    for frame in 1..=2_000u64 {
        let p1 = match frame % 45 {
            1 => input_bits::DOWN,
            2 => input_bits::DOWN | input_bits::LEFT,
            3 => input_bits::LEFT | input_bits::LP,
            20 => input_bits::DOWN,
            21 => input_bits::DOWN | input_bits::RIGHT,
            22 => input_bits::RIGHT | input_bits::LP,
            30 => input_bits::UP,
            36 => input_bits::DOWN,
            37 => input_bits::DOWN | input_bits::RIGHT,
            38 => input_bits::RIGHT | input_bits::LK,
            _ => 0,
        };
        let p2 = match frame % 36 {
            1 => input_bits::UP,
            10 => input_bits::DOWN,
            11 => input_bits::DOWN | input_bits::RIGHT,
            12 => input_bits::RIGHT | input_bits::LP,
            20 => input_bits::DOWN,
            21 => input_bits::DOWN | input_bits::LEFT,
            22 => input_bits::LEFT | input_bits::LP,
            _ => 0,
        };
        let snap = step_with_movesets(
            &mut gs_p2,
            [
                InputPacket::new(frame, 0, p1),
                InputPacket::new(frame, 1, p2),
            ],
            [&kane, &null],
        );
        let cue = decode_super_freeze_from_snapshot(&snap);
        core::hint::black_box((snap.checksum, cue, gs_p2.super_freeze_progress_bps()));
    }

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    assert_eq!(
        allocs, 0,
        "Expected 0 heap allocations during YAML parse + 10,000 ticks, got {allocs}"
    );
}
