#!/usr/bin/env python3
"""
PENANCE — Godot 4.8+ Headless Viewport Capture & Visual Diff Harness (WS4/WS8)

Replaces legacy Node/npm capture commands with pure Godot 4.8+ CLI + Python.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
GODOT_PROJECTS = [
    REPO_ROOT / "client" / "rendering",
    REPO_ROOT / "client" / "ui",
]


def resolve_godot_binary(explicit: str | None) -> str | None:
    if explicit:
        return explicit
    for candidate in ("godot", "godot4", "/Applications/Godot.app/Contents/MacOS/Godot"):
        found = shutil.which(candidate) or (candidate if Path(candidate).exists() else None)
        if found:
            return found
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description="PENANCE Godot 4.8+ Headless Verification & Capture")
    parser.add_argument("--godot", type=str, default=None, help="Explicit path to Godot 4.8+ binary")
    parser.add_argument("--check-only", action="store_true", help="Run headless project load & quit check")
    parser.add_argument(
        "--resolutions",
        nargs="+",
        default=["1920x1080", "2560x1080"],
        help="Target viewport resolutions for Wave 1+ screenshot capture",
    )
    parser.add_argument("--out", type=Path, default=REPO_ROOT / "target" / "visual-diffs")
    args = parser.parse_args()

    godot_bin = resolve_godot_binary(args.godot)
    if not godot_bin:
        print(
            "Godot 4.8+ binary not found on PATH. Install Godot 4.8+ and run:\n"
            f"  godot --headless --path {GODOT_PROJECTS[0]} --quit",
            file=sys.stderr,
        )
        return 1

    for proj in GODOT_PROJECTS:
        cmd = [godot_bin, "--headless", "--path", str(proj), "--quit"]
        print(f"[capture_visual_diff] Running: {' '.join(cmd)}")
        proc = subprocess.run(cmd, cwd=REPO_ROOT)
        if proc.returncode != 0:
            return proc.returncode

    if not args.check_only:
        args.out.mkdir(parents=True, exist_ok=True)
        print(f"[capture_visual_diff] Phase 0 headless check passed; Wave 1 capture targets: {args.resolutions}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
