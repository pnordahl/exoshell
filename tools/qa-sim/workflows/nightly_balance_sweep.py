#!/usr/bin/env python3
"""
PENANCE — Nightly Balance Sweep Workflow Scaffold (WS7)

Runs deterministic headless matchups across the 4-fighter vertical slice roster
using `sim-runner` and aggregates matchup telemetry for `frame-data-auditor`.

Usage:
  python3 tools/qa-sim/workflows/nightly_balance_sweep.py --frames 1000 --matches 4
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
ROSTER = ["vex-09", "sister-null", "kiln-4", "archivist-kane"]


def run_matchup(p1: str, p2: str, frames: int, matches: int, sim_runner_bin: Path) -> dict:
    """Execute deterministic headless simulation runs for a single matchup pair."""
    checksums: list[str] = []
    for seed in range(matches):
        cmd = [
            str(sim_runner_bin),
            "--p1",
            p1,
            "--p2",
            p2,
            "--frames",
            str(frames),
            "--seed",
            str(seed),
            "--json",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, cwd=REPO_ROOT, check=True)
        payload = json.loads(proc.stdout)
        checksums.append(str(payload["final_checksum"]))

    return {
        "p1": p1,
        "p2": p2,
        "frames_per_match": frames,
        "matches_run": matches,
        "checksums": checksums,
        "status": "ok",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="PENANCE Nightly Headless Balance Sweep")
    parser.add_argument("--frames", type=int, default=1000, help="Simulation ticks per match")
    parser.add_argument("--matches", type=int, default=2, help="Matches per matchup pair")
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
    args = parser.parse_args()

    if not args.sim_runner.exists():
        print(f"[nightly_balance_sweep] Building sim-runner first...", file=sys.stderr)
        subprocess.run(["cargo", "build", "-p", "sim-runner"], cwd=REPO_ROOT, check=True)

    matchups = [(f1, f2) for f1 in ROSTER for f2 in ROSTER]
    results: list[dict] = []

    with ThreadPoolExecutor(max_workers=4) as pool:
        futures = {
            pool.submit(run_matchup, p1, p2, args.frames, args.matches, args.sim_runner): (p1, p2)
            for p1, p2 in matchups
        }
        for fut in as_completed(futures):
            results.append(fut.result())

    results.sort(key=lambda r: (r["p1"], r["p2"]))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    report = {
        "workflow": "nightly_balance_sweep",
        "roster": ROSTER,
        "total_matchups": len(results),
        "results": results,
    }
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"[nightly_balance_sweep] Completed {len(results)} matchups -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
