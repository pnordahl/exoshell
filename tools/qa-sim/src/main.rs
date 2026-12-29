//! Headless deterministic 60 FPS simulation, AI match, fuzzing, rollback sync, and zero-alloc CLI (`WS7`).
//!
//! Installs a global counting allocator so `--verify-zero-alloc` proves
//! strictly zero heap allocations occur inside the simulation, AI, and rollback tick loops.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use qa_sim::ai::{AiMatchConfig, CpuTier, run_ai_match, verify_ai_match_determinism};
use qa_sim::fighter_loader::resolve_fighters_dir;
use qa_sim::fuzz::run_full_fuzz_suite;
use qa_sim::harness::{
    load_match_movesets, run_dual_determinism_replay, run_forced_rollback_suite,
};
use sim_core::GameState;

struct CountingAllocator;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Delegates directly to the standard `System` allocator while counting
// every heap allocation whenever `TRACKING` is enabled around the simulation tick loop.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAllocator {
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
static GLOBAL: CountingAllocator = CountingAllocator;

fn measure_allocs(enabled: bool, f: &mut dyn FnMut()) -> usize {
    if !enabled {
        f();
        return 0;
    }
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    f();
    TRACKING.store(false, Ordering::SeqCst);
    ALLOC_COUNT.load(Ordering::SeqCst)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum RunMode {
    Scenario,
    Ai,
    Fuzz,
}

struct Config {
    mode: RunMode,
    p1: String,
    p2: String,
    p1_tier: CpuTier,
    p2_tier: CpuTier,
    rounds_to_win: u8,
    fuzz_trials: u32,
    frames: u64,
    seed: u64,
    rollback_depth: u64,
    fighters_dir: Option<PathBuf>,
    verify_determinism: bool,
    verify_rollback: bool,
    verify_zero_alloc: bool,
    json_out: bool,
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        mode: RunMode::Scenario,
        p1: String::from("vex-09"),
        p2: String::from("kiln-4"),
        p1_tier: CpuTier::Grandmaster,
        p2_tier: CpuTier::Grandmaster,
        rounds_to_win: 2,
        fuzz_trials: 16,
        frames: 10_000,
        seed: 0,
        rollback_depth: 7,
        fighters_dir: None,
        verify_determinism: false,
        verify_rollback: false,
        verify_zero_alloc: false,
        json_out: false,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                let raw = args.next().ok_or("--mode requires scenario|ai|fuzz")?;
                cfg.mode = match raw.to_ascii_lowercase().as_str() {
                    "scenario" => RunMode::Scenario,
                    "ai" => RunMode::Ai,
                    "fuzz" => RunMode::Fuzz,
                    _ => return Err(format!("unknown --mode: {raw} (expected scenario|ai|fuzz)")),
                };
            }
            "--p1" => {
                cfg.p1 = args.next().ok_or("--p1 requires a fighter slug")?;
            }
            "--p2" => {
                cfg.p2 = args.next().ok_or("--p2 requires a fighter slug")?;
            }
            "--p1-tier" => {
                let raw = args.next().ok_or("--p1-tier requires a CPU tier name")?;
                cfg.p1_tier =
                    CpuTier::parse_str(&raw).ok_or_else(|| format!("invalid --p1-tier: {raw}"))?;
            }
            "--p2-tier" => {
                let raw = args.next().ok_or("--p2-tier requires a CPU tier name")?;
                cfg.p2_tier =
                    CpuTier::parse_str(&raw).ok_or_else(|| format!("invalid --p2-tier: {raw}"))?;
            }
            "--rounds-to-win" => {
                let raw = args.next().ok_or("--rounds-to-win requires a number")?;
                cfg.rounds_to_win = raw
                    .parse::<u8>()
                    .map_err(|_| "invalid --rounds-to-win value")?;
            }
            "--fuzz-trials" => {
                let raw = args.next().ok_or("--fuzz-trials requires a number")?;
                cfg.fuzz_trials = raw
                    .parse::<u32>()
                    .map_err(|_| "invalid --fuzz-trials value")?;
            }
            "--frames" => {
                let raw = args.next().ok_or("--frames requires a number")?;
                cfg.frames = raw.parse::<u64>().map_err(|_| "invalid --frames value")?;
            }
            "--seed" => {
                let raw = args.next().ok_or("--seed requires a number")?;
                cfg.seed = raw.parse::<u64>().map_err(|_| "invalid --seed value")?;
            }
            "--rollback-depth" => {
                let raw = args.next().ok_or("--rollback-depth requires a number")?;
                cfg.rollback_depth = raw
                    .parse::<u64>()
                    .map_err(|_| "invalid --rollback-depth value")?;
            }
            "--fighters-dir" => {
                let raw = args.next().ok_or("--fighters-dir requires a path")?;
                cfg.fighters_dir = Some(PathBuf::from(raw));
            }
            "--verify-determinism" => cfg.verify_determinism = true,
            "--verify-rollback" => cfg.verify_rollback = true,
            "--verify-zero-alloc" => cfg.verify_zero_alloc = true,
            "--full-suite" => {
                cfg.verify_determinism = true;
                cfg.verify_rollback = true;
                cfg.verify_zero_alloc = true;
            }
            "--json" => cfg.json_out = true,
            "--help" | "-h" => {
                println!(
                    "Usage: sim-runner [--mode scenario|ai|fuzz] [--p1 SLUG] [--p2 SLUG] \
                     [--p1-tier TIER] [--p2-tier TIER] [--rounds-to-win N] [--fuzz-trials N] \
                     [--frames N] [--seed N] [--rollback-depth N] [--fighters-dir PATH] \
                     [--verify-determinism] [--verify-rollback] [--verify-zero-alloc] \
                     [--full-suite] [--json]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(cfg)
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn run_ai_cli(
    cfg: &Config,
    p1_ms: &sim_core::FighterMoveset,
    p2_ms: &sim_core::FighterMoveset,
    fighters_loaded: bool,
) -> ExitCode {
    let ai_cfg = AiMatchConfig {
        p1_tier: cfg.p1_tier,
        p2_tier: cfg.p2_tier,
        seed: cfg.seed,
        rounds_to_win: cfg.rounds_to_win,
        max_frames: cfg.frames,
    };

    let rep = run_ai_match(p1_ms, p2_ms, ai_cfg, |f| {
        measure_allocs(cfg.verify_zero_alloc, f)
    });

    if cfg.verify_zero_alloc && rep.tick_heap_allocs != 0 {
        eprintln!(
            "FAIL: detected {} heap allocations inside AI match tick loop",
            rep.tick_heap_allocs
        );
        return ExitCode::FAILURE;
    }

    let determinism_ok = if cfg.verify_determinism {
        let (rep_b, ok) = verify_ai_match_determinism(p1_ms, p2_ms, ai_cfg);
        if !ok || rep_b.final_checksum != rep.final_checksum {
            eprintln!(
                "FAIL: AI match determinism mismatch (run1={:#018x}, run2={:#018x})",
                rep.final_checksum, rep_b.final_checksum
            );
            return ExitCode::FAILURE;
        }
        true
    } else {
        false
    };

    if cfg.json_out {
        println!(
            "{{\"mode\":\"ai\",\"p1\":\"{}\",\"p2\":\"{}\",\"p1_tier\":\"{}\",\"p2_tier\":\"{}\",\"seed\":{},\"fighters_loaded\":{},\"p1_moves_loaded\":{},\"p2_moves_loaded\":{},\"winner\":\"{}\",\"p1_round_wins\":{},\"p2_round_wins\":{},\"rounds_played\":{},\"frames_simulated\":{},\"final_checksum\":\"{:#018x}\",\"rolling_digest\":\"{:#018x}\",\"p1_damage_dealt\":{},\"p2_damage_dealt\":{},\"p1_max_combo\":{},\"p2_max_combo\":{},\"p1_meltdowns\":{},\"p2_meltdowns\":{},\"p1_supers\":{},\"p2_supers\":{},\"p1_perfect_deflects\":{},\"p2_perfect_deflects\":{},\"throw_events\":{},\"determinism_verified\":{},\"tick_heap_allocations\":{}}}",
            cfg.p1,
            cfg.p2,
            cfg.p1_tier.as_str(),
            cfg.p2_tier.as_str(),
            cfg.seed,
            fighters_loaded,
            p1_ms.move_count,
            p2_ms.move_count,
            rep.winner.as_str(),
            rep.p1_round_wins,
            rep.p2_round_wins,
            rep.rounds_played,
            rep.frames_simulated,
            rep.final_checksum,
            rep.rolling_digest,
            rep.p1_damage_dealt,
            rep.p2_damage_dealt,
            rep.p1_max_combo,
            rep.p2_max_combo,
            rep.p1_meltdowns,
            rep.p2_meltdowns,
            rep.p1_supers,
            rep.p2_supers,
            rep.p1_perfect_deflects,
            rep.p2_perfect_deflects,
            rep.throw_events,
            determinism_ok,
            rep.tick_heap_allocs
        );
    } else {
        println!(
            "PASS: sim-runner [ai] {}({}) vs {}({}) | seed={} | winner={} ({}-{}) | rounds={} | frames={} | dmg={}/{} | max_combo={}/{} | checksum={:#018x} | tick_allocs={}",
            cfg.p1,
            cfg.p1_tier.as_str(),
            cfg.p2,
            cfg.p2_tier.as_str(),
            cfg.seed,
            rep.winner.as_str(),
            rep.p1_round_wins,
            rep.p2_round_wins,
            rep.rounds_played,
            rep.frames_simulated,
            rep.p1_damage_dealt,
            rep.p2_damage_dealt,
            rep.p1_max_combo,
            rep.p2_max_combo,
            rep.final_checksum,
            rep.tick_heap_allocs
        );
    }

    ExitCode::SUCCESS
}

fn run_fuzz_cli(
    cfg: &Config,
    p1_ms: &sim_core::FighterMoveset,
    p2_ms: &sim_core::FighterMoveset,
    fighters_loaded: bool,
) -> ExitCode {
    let rep = run_full_fuzz_suite(p1_ms, p2_ms, cfg.seed, cfg.fuzz_trials);

    let determinism_ok = if cfg.verify_determinism {
        let rep_b = run_full_fuzz_suite(p1_ms, p2_ms, cfg.seed, cfg.fuzz_trials);
        if rep != rep_b {
            eprintln!("FAIL: fuzz suite determinism mismatch");
            return ExitCode::FAILURE;
        }
        true
    } else {
        false
    };

    if cfg.json_out {
        let mut viol_json = String::from("[");
        let mut first = true;
        for v in rep
            .infinite_combo
            .violations
            .iter()
            .chain(rep.frame_trap.violations.iter())
        {
            if !first {
                viol_json.push(',');
            }
            first = false;
            viol_json.push_str(&format!(
                "{{\"kind\":\"{}\",\"trial\":{},\"detail\":\"{}\"}}",
                v.kind.as_str(),
                v.trial,
                escape_json(&v.detail)
            ));
        }
        viol_json.push(']');

        println!(
            "{{\"mode\":\"fuzz\",\"p1\":\"{}\",\"p2\":\"{}\",\"seed\":{},\"trials\":{},\"fighters_loaded\":{},\"passed\":{},\"infinite_combo_passed\":{},\"frame_trap_passed\":{},\"max_combo_observed\":{},\"max_hitstun_streak\":{},\"max_airborne_frames\":{},\"gravity_escape_checks\":{},\"moves_audited\":{},\"max_blockstun_streak\":{},\"counter_hits_verified\":{},\"guard_height_checks\":{},\"throw_invuln_checks\":{},\"meltdown_blockstun_verified\":{},\"determinism_verified\":{},\"fuzz_checksum\":\"{:#018x}\",\"violation_count\":{},\"violations\":{}}}",
            cfg.p1,
            cfg.p2,
            cfg.seed,
            cfg.fuzz_trials,
            fighters_loaded,
            rep.passed(),
            rep.infinite_combo.passed(),
            rep.frame_trap.passed(),
            rep.infinite_combo.max_combo_observed,
            rep.infinite_combo.max_hitstun_streak,
            rep.infinite_combo.max_airborne_frames,
            rep.infinite_combo.gravity_escape_checks,
            rep.infinite_combo.moves_audited,
            rep.frame_trap.max_blockstun_streak,
            rep.frame_trap.counter_hits_verified,
            rep.frame_trap.guard_height_checks,
            rep.frame_trap.throw_invuln_checks,
            rep.frame_trap.meltdown_blockstun_verified,
            determinism_ok,
            rep.fuzz_checksum,
            rep.total_violations(),
            viol_json
        );
    } else if rep.passed() {
        println!(
            "PASS: sim-runner [fuzz] {} vs {} | trials={} | max_combo={} | max_hitstun={}f | max_air={}f | max_blockstun={}f | ch_verified={} | throw_invuln={} | meltdown_4f={} | checksum={:#018x}",
            cfg.p1,
            cfg.p2,
            cfg.fuzz_trials,
            rep.infinite_combo.max_combo_observed,
            rep.infinite_combo.max_hitstun_streak,
            rep.infinite_combo.max_airborne_frames,
            rep.frame_trap.max_blockstun_streak,
            rep.frame_trap.counter_hits_verified,
            rep.frame_trap.throw_invuln_checks,
            rep.frame_trap.meltdown_blockstun_verified,
            rep.fuzz_checksum
        );
    } else {
        eprintln!(
            "FAIL: sim-runner [fuzz] {} vs {} detected {} invariant violation(s):",
            cfg.p1,
            cfg.p2,
            rep.total_violations()
        );
        for v in rep
            .infinite_combo
            .violations
            .iter()
            .chain(rep.frame_trap.violations.iter())
        {
            eprintln!("  - [{}] trial={}: {}", v.kind.as_str(), v.trial, v.detail);
        }
    }

    if rep.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let fighters_dir = resolve_fighters_dir(cfg.fighters_dir.as_deref());
    if cfg.fighters_dir.is_some() && fighters_dir.is_none() {
        eprintln!("FAIL: specified --fighters-dir does not exist");
        return ExitCode::FAILURE;
    }

    // Load FighterMovesets directly from data/fighters/{p1,p2}/fighter.yaml via sim-core::FighterMoveset::parse_yaml.
    let (p1_ms, p2_ms, fighters_loaded) =
        match load_match_movesets(fighters_dir.as_deref(), &cfg.p1, &cfg.p2) {
            Ok(res) => res,
            Err(e) => {
                eprintln!("FAIL: could not load fighter movesets: {e}");
                return ExitCode::FAILURE;
            }
        };

    match cfg.mode {
        RunMode::Ai => return run_ai_cli(&cfg, &p1_ms, &p2_ms, fighters_loaded),
        RunMode::Fuzz => return run_fuzz_cli(&cfg, &p1_ms, &p2_ms, fighters_loaded),
        RunMode::Scenario => {}
    }

    let p1_moves = p1_ms.move_count as usize;
    let p2_moves = p2_ms.move_count as usize;

    let dual = run_dual_determinism_replay(&p1_ms, &p2_ms, cfg.frames, cfg.seed, |f| {
        measure_allocs(cfg.verify_zero_alloc, f)
    });

    if cfg.verify_determinism && !dual.is_deterministic() {
        eprintln!(
            "FAIL: determinism mismatch across {} frames (desyncs={}, first_frame={:?}, run1={:#018x}, run2={:#018x})",
            cfg.frames,
            dual.desyncs,
            dual.first_desync_frame,
            dual.final_checksum_a,
            dual.final_checksum_b
        );
        return ExitCode::FAILURE;
    }

    if cfg.verify_zero_alloc && dual.tick_heap_allocs != 0 {
        eprintln!(
            "FAIL: detected {} heap allocations inside {}-tick simulation loop",
            dual.tick_heap_allocs, cfg.frames
        );
        return ExitCode::FAILURE;
    }

    let rollback_report = if cfg.verify_rollback {
        let initial_state = GameState::new_match_with_movesets(&p1_ms, &p2_ms);
        match run_forced_rollback_suite(
            initial_state,
            cfg.frames,
            cfg.seed,
            cfg.rollback_depth,
            |f| measure_allocs(cfg.verify_zero_alloc, f),
        ) {
            Ok(rep) => {
                if rep.desyncs != 0 {
                    eprintln!(
                        "FAIL: forced {}-frame rollback desyncs={} (forced={:#018x}, p2p={:#018x})",
                        cfg.rollback_depth, rep.desyncs, rep.forced_checksum, rep.p2p_checksum
                    );
                    return ExitCode::FAILURE;
                }
                if cfg.verify_zero_alloc
                    && (rep.forced_rollback_heap_allocs != 0 || rep.p2p_rollback_heap_allocs != 0)
                {
                    eprintln!(
                        "FAIL: detected heap allocations in rollback loops (forced={}, p2p={})",
                        rep.forced_rollback_heap_allocs, rep.p2p_rollback_heap_allocs
                    );
                    return ExitCode::FAILURE;
                }
                Some(rep)
            }
            Err(e) => {
                eprintln!("FAIL: forced rollback error: {e:?}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let rb_verified = rollback_report.as_ref().is_some_and(|r| r.desyncs == 0);
    let rb_desyncs = rollback_report.as_ref().map_or(0, |r| r.desyncs);
    let rb_forced_count = rollback_report
        .as_ref()
        .map_or(0, |r| r.forced_rollbacks_executed);
    let rb_p2p_count = rollback_report
        .as_ref()
        .map_or(0, |r| r.p2p_rollbacks_executed);
    let rb_p2p_max_depth = rollback_report
        .as_ref()
        .map_or(0, |r| r.p2p_max_rollback_depth);
    let rb_allocs = rollback_report.as_ref().map_or(0, |r| {
        r.forced_rollback_heap_allocs + r.p2p_rollback_heap_allocs
    });
    let rb_checks = rollback_report
        .as_ref()
        .map_or(0, |r| r.checksum_verifications);

    if cfg.json_out {
        println!(
            "{{\"p1\":\"{}\",\"p2\":\"{}\",\"frames\":{},\"seed\":{},\"fighters_loaded\":{},\"p1_moves_loaded\":{},\"p2_moves_loaded\":{},\"rounds_played\":{},\"final_checksum\":\"{:#018x}\",\"rolling_digest\":\"{:#018x}\",\"determinism_verified\":{},\"desyncs\":{},\"tick_heap_allocations\":{},\"rollback_verified\":{},\"rollback_depth\":{},\"rollback_desyncs\":{},\"forced_rollbacks\":{},\"p2p_rollbacks\":{},\"p2p_max_rollback_depth\":{},\"checksum_verifications\":{},\"rollback_heap_allocations\":{},\"state_bytes\":{}}}",
            cfg.p1,
            cfg.p2,
            cfg.frames,
            cfg.seed,
            fighters_loaded,
            p1_moves,
            p2_moves,
            dual.rounds_played,
            dual.final_checksum_a,
            dual.rolling_digest_a,
            cfg.verify_determinism && dual.is_deterministic(),
            dual.desyncs,
            dual.tick_heap_allocs,
            rb_verified,
            cfg.rollback_depth,
            rb_desyncs,
            rb_forced_count,
            rb_p2p_count,
            rb_p2p_max_depth,
            rb_checks,
            rb_allocs,
            std::mem::size_of::<GameState>()
        );
    } else {
        println!(
            "PASS: sim-runner {} ({} moves) vs {} ({} moves) | frames={} | rounds={} | checksum={:#018x} | desyncs={} | tick_allocs={} | rollback_{}f_verified={} (forced_rb={}, p2p_rb={}, p2p_max_depth={}, checks={}, rb_desyncs={}, rb_allocs={}) | sfx={} | vfx={} | hitboxes={}f | throws={} | supers={} | meltdown_ff={} | air_ff={} | state_bytes={}",
            cfg.p1,
            p1_moves,
            cfg.p2,
            p2_moves,
            cfg.frames,
            dual.rounds_played,
            dual.final_checksum_a,
            dual.desyncs,
            dual.tick_heap_allocs,
            cfg.rollback_depth,
            rb_verified,
            rb_forced_count,
            rb_p2p_count,
            rb_p2p_max_depth,
            rb_checks,
            rb_desyncs,
            rb_allocs,
            dual.total_sfx_events,
            dual.total_vfx_events,
            dual.active_hitbox_frames,
            dual.throw_events,
            dual.super_activations,
            dual.meltdown_fighter_frames,
            dual.airborne_fighter_frames,
            std::mem::size_of::<GameState>()
        );
    }

    ExitCode::SUCCESS
}
