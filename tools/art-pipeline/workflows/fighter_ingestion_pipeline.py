#!/usr/bin/env python3
"""
EXOSHELL — Fighter Ingestion Pipeline Workflow Scaffold (WS8 + WS7)

Runs end-to-end validation for a fighter directory:
  1. Frame-data schema & competitive invariant lint (`tools/qa-sim/lint_fighter.py`)
  2. AssetManifest schema & AAA budget verification (`tools/art-pipeline/verify_manifest.py`)
  3. Headless determinism tick check (`sim-runner`)

Usage:
  python3 tools/art-pipeline/workflows/fighter_ingestion_pipeline.py --fighter vex-09
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]


def run_step(label: str, cmd: list[str]) -> None:
    print(f"[fighter_ingestion] -> {label}: {' '.join(cmd)}")
    proc = subprocess.run(cmd, cwd=REPO_ROOT)
    if proc.returncode != 0:
        raise SystemExit(f"[fighter_ingestion] FAILED at '{label}' (exit {proc.returncode})")


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL Fighter Ingestion Pipeline")
    parser.add_argument("--fighter", required=True, help="Fighter slug (e.g. vex-09)")
    parser.add_argument("--frames", type=int, default=500, help="Fuzz/smoke frame count")
    args = parser.parse_args()

    fighter_dir = REPO_ROOT / "data" / "fighters" / args.fighter
    if not fighter_dir.is_dir():
        print(f"Fighter directory not found: {fighter_dir}", file=sys.stderr)
        return 1

    # Step 1: Lint Fighter Frame Data & Schema
    run_step(
        "Frame-Data Lint",
        [sys.executable, str(REPO_ROOT / "tools/qa-sim/lint_fighter.py"), "--fighter", args.fighter],
    )

    # Step 2: Verify AssetManifest & AAA Budgets
    run_step(
        "AssetManifest Verification",
        [
            sys.executable,
            str(REPO_ROOT / "tools/art-pipeline/verify_manifest.py"),
            "--fighter",
            args.fighter,
        ],
    )

    # Step 3: Headless Determinism Smoke Check
    run_step(
        "Determinism Smoke Run",
        [
            "cargo",
            "run",
            "--quiet",
            "-p",
            "sim-runner",
            "--",
            "--p1",
            args.fighter,
            "--p2",
            args.fighter,
            "--frames",
            str(args.frames),
            "--verify-determinism",
            "--verify-zero-alloc",
        ],
    )

    print(f"[fighter_ingestion] PASS: '{args.fighter}' cleared all Phase 0 ingestion gates.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
