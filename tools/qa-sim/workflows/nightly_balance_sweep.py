#!/usr/bin/env python3
"""
PENANCE — Nightly Balance Sweep & QA Verification Workflow (WS7 / Phase 2)

Runs deterministic headless CPU-vs-CPU matchups across all 16 (4x4) vertical-slice
roster pairings (`vex-09`, `kiln-4`, `sister-null`, `archivist-kane`) using
tiered deterministic behavior trees (`rookie` .. `grandmaster`), plus the full
16-matchup infinite-combo and frame-trap fuzz assertion suite.

Guarantees:
- Strictly deterministic seeds (zero OS entropy, zero wall-clock timestamps in
  report payloads -> byte-for-byte reproducible JSON & Markdown outputs).
- Non-zero exit code on any determinism failure, runtime crash, or infinite-combo
  / frame-trap fuzz invariant violation.

Usage:
  # Fast CI / smoke verification (16 matchups x 4 matches + 16 fuzz suites):
  python3 tools/qa-sim/workflows/nightly_balance_sweep.py --profile smoke

  # Full nightly balance sweep (16 matchups x 64 matches = 1,024 matches + 16 fuzz suites):
  python3 tools/qa-sim/workflows/nightly_balance_sweep.py --profile full
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
ROSTER = ["vex-09", "kiln-4", "sister-null", "archivist-kane"]
VALID_TIERS = ("rookie", "acolyte", "veteran", "master", "grandmaster")

PROFILE_PRESETS = {
    "smoke": {
        "matches": 4,
        "frames": 3600,
        "rounds_to_win": 2,
        "fuzz_trials": 8,
    },
    "full": {
        "matches": 64,
        "frames": 5400,
        "rounds_to_win": 2,
        "fuzz_trials": 16,
    },
}


def deterministic_seed(seed_base: int, p1_idx: int, p2_idx: int, match_idx: int) -> int:
    """Compute a stable, platform-independent deterministic seed for a matchup trial."""
    return seed_base + (p1_idx * 100_000) + (p2_idx * 10_000) + match_idx


def sha256_hex(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def run_matchup_ai(
    p1: str,
    p2: str,
    p1_idx: int,
    p2_idx: int,
    p1_tier: str,
    p2_tier: str,
    frames: int,
    rounds_to_win: int,
    matches: int,
    seed_base: int,
    verify_determinism: bool,
    verify_zero_alloc: bool,
    sim_runner_bin: Path,
    fighters_dir: Path | None,
) -> dict:
    """Execute deterministic AI-vs-AI matches for one (p1, p2) pairing."""
    p1_wins = 0
    p2_wins = 0
    draws = 0
    total_rounds = 0
    total_frames = 0
    total_p1_dmg = 0
    total_p2_dmg = 0
    p1_max_combo = 0
    p2_max_combo = 0
    p1_meltdowns = 0
    p2_meltdowns = 0
    p1_supers = 0
    p2_supers = 0
    p1_perfect_deflects = 0
    p2_perfect_deflects = 0
    throw_events = 0
    p1_moves_loaded = 0
    p2_moves_loaded = 0
    checksums: list[str] = []

    for m_idx in range(matches):
        seed = deterministic_seed(seed_base, p1_idx, p2_idx, m_idx)
        cmd = [
            str(sim_runner_bin),
            "--mode",
            "ai",
            "--p1",
            p1,
            "--p2",
            p2,
            "--p1-tier",
            p1_tier,
            "--p2-tier",
            p2_tier,
            "--rounds-to-win",
            str(rounds_to_win),
            "--frames",
            str(frames),
            "--seed",
            str(seed),
            "--json",
        ]
        if verify_determinism and m_idx == 0:
            cmd.append("--verify-determinism")
        if verify_zero_alloc and m_idx == 0:
            cmd.append("--verify-zero-alloc")
        if fighters_dir is not None:
            cmd.extend(["--fighters-dir", str(fighters_dir)])

        proc = subprocess.run(cmd, capture_output=True, text=True, cwd=REPO_ROOT)
        if proc.returncode != 0:
            raise RuntimeError(
                f"sim-runner AI match failed for {p1} vs {p2} (seed={seed}): "
                f"{proc.stderr.strip() or proc.stdout.strip()}"
            )
        payload = json.loads(proc.stdout)

        winner = payload["winner"]
        if winner == "p1":
            p1_wins += 1
        elif winner == "p2":
            p2_wins += 1
        else:
            draws += 1

        total_rounds += int(payload["rounds_played"])
        total_frames += int(payload["frames_simulated"])
        total_p1_dmg += int(payload["p1_damage_dealt"])
        total_p2_dmg += int(payload["p2_damage_dealt"])
        p1_max_combo = max(p1_max_combo, int(payload["p1_max_combo"]))
        p2_max_combo = max(p2_max_combo, int(payload["p2_max_combo"]))
        p1_meltdowns += int(payload["p1_meltdowns"])
        p2_meltdowns += int(payload["p2_meltdowns"])
        p1_supers += int(payload["p1_supers"])
        p2_supers += int(payload["p2_supers"])
        p1_perfect_deflects += int(payload["p1_perfect_deflects"])
        p2_perfect_deflects += int(payload["p2_perfect_deflects"])
        throw_events += int(payload["throw_events"])
        p1_moves_loaded = int(payload["p1_moves_loaded"])
        p2_moves_loaded = int(payload["p2_moves_loaded"])
        checksums.append(str(payload["final_checksum"]))

    # Basis-point win rate (draws count as half win: 5000 bps).
    p1_score_2x = (2 * p1_wins) + draws
    p1_win_rate_bps = (p1_score_2x * 10_000) // (2 * max(matches, 1))
    matchup_digest = sha256_hex("|".join(checksums))[:16]

    return {
        "p1": p1,
        "p2": p2,
        "p1_tier": p1_tier,
        "p2_tier": p2_tier,
        "p1_moves_loaded": p1_moves_loaded,
        "p2_moves_loaded": p2_moves_loaded,
        "matches_run": matches,
        "frames_cap": frames,
        "rounds_to_win": rounds_to_win,
        "p1_wins": p1_wins,
        "p2_wins": p2_wins,
        "draws": draws,
        "p1_win_rate_bps": p1_win_rate_bps,
        "p1_win_rate_pct": round(p1_win_rate_bps / 100.0, 2),
        "avg_rounds_x100": (total_rounds * 100) // max(matches, 1),
        "avg_frames": total_frames // max(matches, 1),
        "p1_avg_damage": total_p1_dmg // max(matches, 1),
        "p2_avg_damage": total_p2_dmg // max(matches, 1),
        "p1_max_combo": p1_max_combo,
        "p2_max_combo": p2_max_combo,
        "p1_meltdowns": p1_meltdowns,
        "p2_meltdowns": p2_meltdowns,
        "p1_supers": p1_supers,
        "p2_supers": p2_supers,
        "p1_perfect_deflects": p1_perfect_deflects,
        "p2_perfect_deflects": p2_perfect_deflects,
        "throw_events": throw_events,
        "checksums": checksums,
        "matchup_digest": matchup_digest,
        "status": "ok",
    }


def run_matchup_fuzz(
    p1: str,
    p2: str,
    p1_idx: int,
    p2_idx: int,
    seed_base: int,
    fuzz_trials: int,
    verify_determinism: bool,
    sim_runner_bin: Path,
    fighters_dir: Path | None,
) -> dict:
    """Execute deterministic infinite-combo & frame-trap fuzz assertions for one pairing."""
    seed = deterministic_seed(seed_base ^ 0x4F55, p1_idx, p2_idx, 0)
    cmd = [
        str(sim_runner_bin),
        "--mode",
        "fuzz",
        "--p1",
        p1,
        "--p2",
        p2,
        "--seed",
        str(seed),
        "--fuzz-trials",
        str(fuzz_trials),
        "--json",
    ]
    if verify_determinism:
        cmd.append("--verify-determinism")
    if fighters_dir is not None:
        cmd.extend(["--fighters-dir", str(fighters_dir)])

    proc = subprocess.run(cmd, capture_output=True, text=True, cwd=REPO_ROOT)
    if not proc.stdout.strip():
        raise RuntimeError(
            f"sim-runner fuzz produced empty stdout for {p1} vs {p2}: {proc.stderr.strip()}"
        )
    payload = json.loads(proc.stdout)
    payload["exit_code"] = proc.returncode
    return payload


def run_tier_ladder_check(
    seed_base: int,
    frames: int,
    sim_runner_bin: Path,
    fighters_dir: Path | None,
) -> dict:
    """Verify Grandmaster outperforms Rookie on mirror matches across the roster."""
    trials_per_fighter = 4
    gm_wins = 0
    rookie_wins = 0
    draws = 0
    per_fighter: list[dict] = []

    for idx, slug in enumerate(ROSTER):
        res = run_matchup_ai(
            p1=slug,
            p2=slug,
            p1_idx=idx,
            p2_idx=idx,
            p1_tier="grandmaster",
            p2_tier="rookie",
            frames=frames,
            rounds_to_win=1,
            matches=trials_per_fighter,
            seed_base=seed_base + 900_000,
            verify_determinism=False,
            verify_zero_alloc=False,
            sim_runner_bin=sim_runner_bin,
            fighters_dir=fighters_dir,
        )
        gm_wins += res["p1_wins"]
        rookie_wins += res["p2_wins"]
        draws += res["draws"]
        per_fighter.append(
            {
                "fighter": slug,
                "grandmaster_wins": res["p1_wins"],
                "rookie_wins": res["p2_wins"],
                "draws": res["draws"],
                "grandmaster_avg_damage": res["p1_avg_damage"],
                "rookie_avg_damage": res["p2_avg_damage"],
            }
        )

    total = len(ROSTER) * trials_per_fighter
    gm_win_rate_bps = (((2 * gm_wins) + draws) * 10_000) // (2 * max(total, 1))
    return {
        "matches_run": total,
        "grandmaster_wins": gm_wins,
        "rookie_wins": rookie_wins,
        "draws": draws,
        "grandmaster_win_rate_bps": gm_win_rate_bps,
        "grandmaster_win_rate_pct": round(gm_win_rate_bps / 100.0, 2),
        "passed": gm_wins > rookie_wins,
        "per_fighter": per_fighter,
    }


def compute_balance_summary(matchup_results: list[dict]) -> dict:
    """Aggregate 4x4 win-rate matrix and per-fighter non-mirror performance."""
    matrix: dict[str, dict[str, float]] = {f: {} for f in ROSTER}
    fighter_stats: dict[str, dict[str, int]] = {
        f: {
            "non_mirror_wins": 0,
            "non_mirror_losses": 0,
            "non_mirror_draws": 0,
            "non_mirror_matches": 0,
            "max_combo": 0,
            "total_supers": 0,
            "total_meltdowns": 0,
            "total_perfect_deflects": 0,
        }
        for f in ROSTER
    }
    advisory_flags: list[dict] = []

    for r in matchup_results:
        p1 = r["p1"]
        p2 = r["p2"]
        matrix[p1][p2] = r["p1_win_rate_pct"]

        fighter_stats[p1]["max_combo"] = max(fighter_stats[p1]["max_combo"], r["p1_max_combo"])
        fighter_stats[p2]["max_combo"] = max(fighter_stats[p2]["max_combo"], r["p2_max_combo"])
        fighter_stats[p1]["total_supers"] += r["p1_supers"]
        fighter_stats[p2]["total_supers"] += r["p2_supers"]
        fighter_stats[p1]["total_meltdowns"] += r["p1_meltdowns"]
        fighter_stats[p2]["total_meltdowns"] += r["p2_meltdowns"]
        fighter_stats[p1]["total_perfect_deflects"] += r["p1_perfect_deflects"]
        fighter_stats[p2]["total_perfect_deflects"] += r["p2_perfect_deflects"]

        if p1 != p2:
            fighter_stats[p1]["non_mirror_wins"] += r["p1_wins"]
            fighter_stats[p1]["non_mirror_losses"] += r["p2_wins"]
            fighter_stats[p1]["non_mirror_draws"] += r["draws"]
            fighter_stats[p1]["non_mirror_matches"] += r["matches_run"]

            fighter_stats[p2]["non_mirror_wins"] += r["p2_wins"]
            fighter_stats[p2]["non_mirror_losses"] += r["p1_wins"]
            fighter_stats[p2]["non_mirror_draws"] += r["draws"]
            fighter_stats[p2]["non_mirror_matches"] += r["matches_run"]

            if r["p1_win_rate_bps"] > 5_500 or r["p1_win_rate_bps"] < 4_500:
                advisory_flags.append(
                    {
                        "p1": p1,
                        "p2": p2,
                        "p1_win_rate_pct": r["p1_win_rate_pct"],
                        "note": "outside 45%-55% target band (informational balance advisory)",
                    }
                )

    fighter_summary: list[dict] = []
    for f in ROSTER:
        st = fighter_stats[f]
        n = max(st["non_mirror_matches"], 1)
        win_bps = (((2 * st["non_mirror_wins"]) + st["non_mirror_draws"]) * 10_000) // (2 * n)
        fighter_summary.append(
            {
                "fighter": f,
                "non_mirror_matches": st["non_mirror_matches"],
                "non_mirror_wins": st["non_mirror_wins"],
                "non_mirror_losses": st["non_mirror_losses"],
                "non_mirror_draws": st["non_mirror_draws"],
                "overall_win_rate_bps": win_bps,
                "overall_win_rate_pct": round(win_bps / 100.0, 2),
                "max_combo_observed": st["max_combo"],
                "total_supers": st["total_supers"],
                "total_meltdowns": st["total_meltdowns"],
                "total_perfect_deflects": st["total_perfect_deflects"],
            }
        )

    return {
        "win_rate_matrix_pct": matrix,
        "fighter_summary": fighter_summary,
        "balance_advisories": advisory_flags,
    }


def render_markdown_report(report: dict) -> str:
    """Render a deterministic Markdown summary table for human / auditor review."""
    lines: list[str] = [
        "# PENANCE — Nightly Balance Sweep & Fuzz Verification Report",
        "",
        f"- **Profile:** `{report['profile']}`",
        f"- **Tiers:** P1=`{report['p1_tier']}` vs P2=`{report['p2_tier']}`",
        f"- **Matchups Executed:** `{report['total_matchups']}` (4x4 roster), `{report['total_matches_simulated']}` total AI matches",
        f"- **Seed Base:** `{report['seed_base']}`",
        f"- **Report Digest:** `{report['report_digest']}`",
        f"- **Fuzz Gate:** `{'PASS' if report['fuzz_gate']['passed'] else 'FAIL'}` "
        f"({report['fuzz_gate']['matchups_passed']}/{report['fuzz_gate']['matchups_checked']} matchups, "
        f"{report['fuzz_gate']['total_violations']} violations)",
        "",
        "## 4x4 Matchup Win-Rate Matrix (P1 Win %)",
        "",
        "| P1 \\\\ P2 | " + " | ".join(ROSTER) + " |",
        "| :--- | " + " | ".join(":---:" for _ in ROSTER) + " |",
    ]

    matrix = report["balance_summary"]["win_rate_matrix_pct"]
    for p1 in ROSTER:
        cells = [f"{matrix[p1][p2]:.1f}%" for p2 in ROSTER]
        lines.append(f"| `{p1}` | " + " | ".join(cells) + " |")

    lines.extend(
        [
            "",
            "## Fighter Aggregate Telemetry (Non-Mirror)",
            "",
            "| Fighter | W-L-D | Win % | Max Combo | Supers | Meltdowns | Perfect Deflects |",
            "| :--- | :---: | :---: | :---: | :---: | :---: | :---: |",
        ]
    )
    for row in report["balance_summary"]["fighter_summary"]:
        wld = f"{row['non_mirror_wins']}-{row['non_mirror_losses']}-{row['non_mirror_draws']}"
        lines.append(
            f"| `{row['fighter']}` | {wld} | {row['overall_win_rate_pct']:.1f}% | "
            f"{row['max_combo_observed']} | {row['total_supers']} | "
            f"{row['total_meltdowns']} | {row['total_perfect_deflects']} |"
        )

    lines.extend(
        [
            "",
            "## Infinite-Combo & Frame-Trap Fuzz Gate",
            "",
            f"- **Max Combo Observed:** `{report['fuzz_gate']['max_combo_observed']}`",
            f"- **Max Hitstun Streak:** `{report['fuzz_gate']['max_hitstun_streak']}f`",
            f"- **Max Blockstun Streak:** `{report['fuzz_gate']['max_blockstun_streak']}f`",
            f"- **Max Airborne Frames:** `{report['fuzz_gate']['max_airborne_frames']}f`",
            f"- **Counter-Hits Verified:** `{report['fuzz_gate']['total_counter_hits_verified']}`",
            f"- **Post-Blockstun Throw-Invuln Checks:** `{report['fuzz_gate']['total_throw_invuln_checks']}`",
            f"- **Fuzz Digest:** `{report['fuzz_gate']['fuzz_digest']}`",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="PENANCE Nightly Headless 16-Matchup Balance Sweep & Fuzz Gate"
    )
    parser.add_argument(
        "--profile",
        choices=sorted(PROFILE_PRESETS.keys()),
        default="smoke",
        help="Execution preset: 'smoke' (16x4=64 matches) or 'full' (16x64=1024 matches)",
    )
    parser.add_argument("--frames", type=int, default=None, help="Max ticks per AI match")
    parser.add_argument("--matches", type=int, default=None, help="Matches per matchup pair")
    parser.add_argument("--rounds-to-win", type=int, default=None, help="Rounds needed to win match")
    parser.add_argument("--fuzz-trials", type=int, default=None, help="Fuzz trials per matchup")
    parser.add_argument(
        "--tier",
        choices=VALID_TIERS,
        default="grandmaster",
        help="CPU tier for both players (overridden by --p1-tier / --p2-tier)",
    )
    parser.add_argument("--p1-tier", choices=VALID_TIERS, default=None, help="P1 CPU tier")
    parser.add_argument("--p2-tier", choices=VALID_TIERS, default=None, help="P2 CPU tier")
    parser.add_argument("--seed-base", type=int, default=202601, help="Base deterministic PRNG seed")
    parser.add_argument("--workers", type=int, default=4, help="Parallel worker threads")
    parser.add_argument(
        "--verify-determinism",
        action="store_true",
        help="Verify dual-run determinism parity on each matchup & fuzz run",
    )
    parser.add_argument(
        "--verify-zero-alloc",
        action="store_true",
        help="Verify 0 per-tick heap allocations inside AI match tick loops",
    )
    parser.add_argument(
        "--skip-fuzz",
        action="store_true",
        help="Skip infinite-combo and frame-trap fuzz gate (not recommended for CI)",
    )
    parser.add_argument(
        "--tier-ladder",
        action="store_true",
        help="Also run Grandmaster vs Rookie skill-progression validation across all 4 fighters",
    )
    parser.add_argument(
        "--fighters-dir",
        type=Path,
        default=None,
        help="Optional explicit path to data/fighters directory",
    )
    parser.add_argument(
        "--sim-runner",
        type=Path,
        default=REPO_ROOT / "target" / "debug" / "sim-runner",
        help="Path to compiled sim-runner binary",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=REPO_ROOT / "target" / "qa-reports" / "nightly_balance_sweep.json",
        help="Output telemetry JSON path",
    )
    parser.add_argument(
        "--markdown-out",
        type=Path,
        default=REPO_ROOT / "target" / "qa-reports" / "nightly_balance_sweep.md",
        help="Output Markdown summary report path",
    )
    args = parser.parse_args()

    preset = PROFILE_PRESETS[args.profile]
    frames = args.frames if args.frames is not None else preset["frames"]
    matches = args.matches if args.matches is not None else preset["matches"]
    rounds_to_win = (
        args.rounds_to_win if args.rounds_to_win is not None else preset["rounds_to_win"]
    )
    fuzz_trials = args.fuzz_trials if args.fuzz_trials is not None else preset["fuzz_trials"]
    p1_tier = args.p1_tier or args.tier
    p2_tier = args.p2_tier or args.tier

    if not args.sim_runner.exists():
        print("[nightly_balance_sweep] Building sim-runner first...", file=sys.stderr)
        subprocess.run(["cargo", "build", "-p", "sim-runner"], cwd=REPO_ROOT, check=True)

    matchups = [
        (p1_idx, p1, p2_idx, p2)
        for p1_idx, p1 in enumerate(ROSTER)
        for p2_idx, p2 in enumerate(ROSTER)
    ]

    ai_results: list[dict] = []
    fuzz_results: list[dict] = []

    with ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        ai_futures = {
            pool.submit(
                run_matchup_ai,
                p1,
                p2,
                p1_idx,
                p2_idx,
                p1_tier,
                p2_tier,
                frames,
                rounds_to_win,
                matches,
                args.seed_base,
                args.verify_determinism,
                args.verify_zero_alloc,
                args.sim_runner,
                args.fighters_dir,
            ): (p1, p2)
            for p1_idx, p1, p2_idx, p2 in matchups
        }
        for fut in as_completed(ai_futures):
            ai_results.append(fut.result())

        if not args.skip_fuzz:
            fuzz_futures = {
                pool.submit(
                    run_matchup_fuzz,
                    p1,
                    p2,
                    p1_idx,
                    p2_idx,
                    args.seed_base,
                    fuzz_trials,
                    args.verify_determinism,
                    args.sim_runner,
                    args.fighters_dir,
                ): (p1, p2)
                for p1_idx, p1, p2_idx, p2 in matchups
            }
            for fut in as_completed(fuzz_futures):
                fuzz_results.append(fut.result())

    # Deterministic ordering strictly by roster index -> (p1, p2).
    roster_order = {slug: i for i, slug in enumerate(ROSTER)}
    ai_results.sort(key=lambda r: (roster_order[r["p1"]], roster_order[r["p2"]]))
    fuzz_results.sort(key=lambda r: (roster_order[r["p1"]], roster_order[r["p2"]]))

    fuzz_passed_count = sum(1 for r in fuzz_results if r.get("passed") and r.get("exit_code") == 0)
    fuzz_total_violations = sum(int(r.get("violation_count", 0)) for r in fuzz_results)
    fuzz_all_passed = args.skip_fuzz or (
        len(fuzz_results) == len(matchups)
        and fuzz_passed_count == len(matchups)
        and fuzz_total_violations == 0
    )
    fuzz_digest = (
        sha256_hex("|".join(str(r["fuzz_checksum"]) for r in fuzz_results))[:16]
        if fuzz_results
        else "skipped"
    )

    fuzz_gate = {
        "enabled": not args.skip_fuzz,
        "passed": fuzz_all_passed,
        "matchups_checked": len(fuzz_results),
        "matchups_passed": fuzz_passed_count,
        "total_violations": fuzz_total_violations,
        "max_combo_observed": max(
            (int(r["max_combo_observed"]) for r in fuzz_results), default=0
        ),
        "max_hitstun_streak": max(
            (int(r["max_hitstun_streak"]) for r in fuzz_results), default=0
        ),
        "max_blockstun_streak": max(
            (int(r["max_blockstun_streak"]) for r in fuzz_results), default=0
        ),
        "max_airborne_frames": max(
            (int(r["max_airborne_frames"]) for r in fuzz_results), default=0
        ),
        "total_counter_hits_verified": sum(
            int(r["counter_hits_verified"]) for r in fuzz_results
        ),
        "total_throw_invuln_checks": sum(
            int(r["throw_invuln_checks"]) for r in fuzz_results
        ),
        "fuzz_digest": fuzz_digest,
        "results": fuzz_results,
    }

    balance_summary = compute_balance_summary(ai_results)

    tier_ladder = (
        run_tier_ladder_check(args.seed_base, frames, args.sim_runner, args.fighters_dir)
        if args.tier_ladder
        else None
    )

    digest_input = "|".join(r["matchup_digest"] for r in ai_results) + "|" + fuzz_digest
    report_digest = sha256_hex(digest_input)[:16]

    report = {
        "workflow": "nightly_balance_sweep",
        "phase": 2,
        "profile": args.profile,
        "roster": ROSTER,
        "p1_tier": p1_tier,
        "p2_tier": p2_tier,
        "seed_base": args.seed_base,
        "frames_cap": frames,
        "rounds_to_win": rounds_to_win,
        "matches_per_matchup": matches,
        "total_matchups": len(ai_results),
        "total_matches_simulated": sum(r["matches_run"] for r in ai_results),
        "report_digest": report_digest,
        "balance_summary": balance_summary,
        "fuzz_gate": fuzz_gate,
        "tier_ladder": tier_ladder,
        "results": ai_results,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    if args.markdown_out is not None:
        args.markdown_out.parent.mkdir(parents=True, exist_ok=True)
        args.markdown_out.write_text(render_markdown_report(report), encoding="utf-8")

    print(
        f"[nightly_balance_sweep] profile={args.profile} | matchups={len(ai_results)}/16 | "
        f"matches={report['total_matches_simulated']} | fuzz_gate={'PASS' if fuzz_all_passed else 'FAIL'} "
        f"(violations={fuzz_total_violations}) | digest={report_digest} -> {args.out}"
    )

    if not fuzz_all_passed:
        print(
            f"[nightly_balance_sweep] FAIL: {fuzz_total_violations} infinite-combo/frame-trap fuzz violation(s) detected!",
            file=sys.stderr,
        )
        return 1

    if tier_ladder is not None and not tier_ladder["passed"]:
        print(
            "[nightly_balance_sweep] FAIL: Grandmaster did not outperform Rookie in tier ladder check!",
            file=sys.stderr,
        )
        return 1

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
