//! Headless deterministic 60 FPS simulation CLI (`WS7`).
//!
//! Installs a global counting allocator so `--verify-zero-alloc` proves
//! strictly zero heap allocations occur inside the 1,000-tick loop.

use std::alloc::{GlobalAlloc, Layout, System};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use penance_contracts::{InputPacket, MAX_FIGHTERS, input_bits};
use sim_core::{GameState, step};

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Delegates directly to the standard `System` allocator while counting
// allocations whenever `TRACKING` is enabled around the simulation tick loop.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: Forwarded verbatim to `System::alloc`.
        unsafe { System.alloc(layout) }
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
static GLOBAL: CountingAllocator = CountingAllocator;

struct Config {
    p1: String,
    p2: String,
    frames: u64,
    seed: u64,
    verify_determinism: bool,
    verify_zero_alloc: bool,
    json_out: bool,
}

fn fighter_slug_to_id(slug: &str) -> u32 {
    match slug {
        "vex-09" => 1,
        "sister-null" => 2,
        "kiln-4" => 3,
        "archivist-kane" => 4,
        _ => 1,
    }
}

fn synthetic_inputs(frame: u64, seed: u64) -> [InputPacket; MAX_FIGHTERS] {
    let f = frame.wrapping_add(seed.wrapping_mul(31));
    let p1_bits = match f % 14 {
        0..=3 => input_bits::RIGHT,
        4..=5 => input_bits::MP | input_bits::MK,
        6 => input_bits::UP | input_bits::RIGHT,
        7..=9 => input_bits::LEFT,
        10 => input_bits::DOWN,
        11 => input_bits::MACRO_BREACH,
        12 => input_bits::LEFT | input_bits::RIGHT,
        _ => input_bits::MACRO_DASH,
    };
    let p2_bits = match f % 11 {
        0..=3 => input_bits::LEFT,
        4 => input_bits::UP | input_bits::LEFT,
        5..=6 => input_bits::MP | input_bits::MK,
        7..=8 => input_bits::RIGHT,
        9 => input_bits::UP | input_bits::DOWN,
        _ => input_bits::MACRO_DASH,
    };
    [
        InputPacket::new(frame, 0, p1_bits),
        InputPacket::new(frame, 1, p2_bits),
    ]
}

fn run_simulation(
    p1_id: u32,
    p2_id: u32,
    frames: u64,
    seed: u64,
    measure_allocs: bool,
) -> (u64, usize) {
    let mut state = GameState::new_match(p1_id, p2_id);

    if measure_allocs {
        ALLOC_COUNT.store(0, Ordering::SeqCst);
        TRACKING.store(true, Ordering::SeqCst);
    }

    for frame in 1..=frames {
        let inputs = synthetic_inputs(frame, seed);
        let _snap = step(&mut state, inputs);
    }

    let allocs = if measure_allocs {
        TRACKING.store(false, Ordering::SeqCst);
        ALLOC_COUNT.load(Ordering::SeqCst)
    } else {
        0
    };

    (state.checksum, allocs)
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        p1: String::from("vex-09"),
        p2: String::from("kiln-4"),
        frames: 1_000,
        seed: 0,
        verify_determinism: false,
        verify_zero_alloc: false,
        json_out: false,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--p1" => {
                cfg.p1 = args.next().ok_or("--p1 requires a fighter slug")?;
            }
            "--p2" => {
                cfg.p2 = args.next().ok_or("--p2 requires a fighter slug")?;
            }
            "--frames" => {
                let raw = args.next().ok_or("--frames requires a number")?;
                cfg.frames = raw.parse::<u64>().map_err(|_| "invalid --frames value")?;
            }
            "--seed" => {
                let raw = args.next().ok_or("--seed requires a number")?;
                cfg.seed = raw.parse::<u64>().map_err(|_| "invalid --seed value")?;
            }
            "--verify-determinism" => cfg.verify_determinism = true,
            "--verify-zero-alloc" => cfg.verify_zero_alloc = true,
            "--json" => cfg.json_out = true,
            "--help" | "-h" => {
                println!(
                    "Usage: sim-runner [--p1 SLUG] [--p2 SLUG] [--frames N] [--seed N] [--verify-determinism] [--verify-zero-alloc] [--json]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(cfg)
}

fn main() -> ExitCode {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let p1_id = fighter_slug_to_id(&cfg.p1);
    let p2_id = fighter_slug_to_id(&cfg.p2);

    let (checksum_a, allocs_a) =
        run_simulation(p1_id, p2_id, cfg.frames, cfg.seed, cfg.verify_zero_alloc);

    let mut checksum_b = checksum_a;
    if cfg.verify_determinism {
        let (cb, _) = run_simulation(p1_id, p2_id, cfg.frames, cfg.seed, false);
        checksum_b = cb;
        if checksum_a != checksum_b {
            eprintln!(
                "FAIL: determinism mismatch after {} frames (run1={:#018x}, run2={:#018x})",
                cfg.frames, checksum_a, checksum_b
            );
            return ExitCode::FAILURE;
        }
    }

    if cfg.verify_zero_alloc && allocs_a != 0 {
        eprintln!(
            "FAIL: detected {} heap allocations inside {}-tick simulation loop",
            allocs_a, cfg.frames
        );
        return ExitCode::FAILURE;
    }

    if cfg.json_out {
        println!(
            "{{\"p1\":\"{}\",\"p2\":\"{}\",\"frames\":{},\"seed\":{},\"final_checksum\":\"{:#018x}\",\"determinism_verified\":{},\"tick_heap_allocations\":{}}}",
            cfg.p1,
            cfg.p2,
            cfg.frames,
            cfg.seed,
            checksum_a,
            cfg.verify_determinism && checksum_a == checksum_b,
            allocs_a
        );
    } else {
        println!(
            "PASS: sim-runner {} vs {} | frames={} | run1={:#018x} | run2={:#018x} | tick_heap_allocs={} | state_bytes={}",
            cfg.p1,
            cfg.p2,
            cfg.frames,
            checksum_a,
            checksum_b,
            allocs_a,
            std::mem::size_of::<GameState>()
        );
    }

    ExitCode::SUCCESS
}
