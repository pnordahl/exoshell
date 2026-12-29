#!/usr/bin/env python3
"""
PENANCE — Godot 4.8+ Headless Viewport Capture & Runtime Verification Harness (WS4/WS5/WS6/WS8)

Replaces legacy Node/npm capture commands with pure Godot 4.8+ CLI + Python.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
CLIENT_PROJECT_DIR = REPO_ROOT / "client"
HEADLESS_VERIFY_SCRIPTS = [
    "res://rendering/scripts/verify_rendering_scene.gd",
    "res://audio/scripts/verify_audio_adapter.gd",
    "res://ui/scripts/verify_hud_runtime.gd",
    "res://scripts/verify_m1_integration.gd",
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
    parser.add_argument("--check-only", action="store_true", help="Run headless project load & M1 runtime suites")
    parser.add_argument(
        "--resolutions",
        nargs="+",
        default=["1920x1080", "2560x1080"],
        help="Target viewport resolutions for Phase 2+ screenshot capture",
    )
    parser.add_argument("--out", type=Path, default=REPO_ROOT / "target" / "visual-diffs")
    args = parser.parse_args()

    godot_bin = resolve_godot_binary(args.godot)
    if not godot_bin:
        print(
            "Godot 4.8+ binary not found on PATH. Install Godot 4.8+ and run:\n"
            f"  godot --headless --path {CLIENT_PROJECT_DIR} --quit",
            file=sys.stderr,
        )
        return 1

    # 0. Ensure GDExtension cache is imported on fresh checkouts
    ext_list = CLIENT_PROJECT_DIR / ".godot" / "extension_list.cfg"
    if not ext_list.exists():
        import_cmd = [godot_bin, "--headless", "--path", str(CLIENT_PROJECT_DIR), "--import"]
        print(f"[capture_visual_diff] Running: {' '.join(import_cmd)}")
        proc = subprocess.run(import_cmd, cwd=REPO_ROOT)
        if proc.returncode != 0:
            return proc.returncode

    # 1. Boot unified client project cleanly
    boot_cmd = [godot_bin, "--headless", "--path", str(CLIENT_PROJECT_DIR), "--quit"]
    print(f"[capture_visual_diff] Running: {' '.join(boot_cmd)}")
    proc = subprocess.run(boot_cmd, cwd=REPO_ROOT)
    if proc.returncode != 0:
        return proc.returncode

    # 2. Execute WS4, WS5, WS6, and unified M1 integration headless SceneTree suites
    for script_path in HEADLESS_VERIFY_SCRIPTS:
        cmd = [godot_bin, "--headless", "--path", str(CLIENT_PROJECT_DIR), "--script", script_path]
        print(f"[capture_visual_diff] Running: {' '.join(cmd)}")
        proc = subprocess.run(cmd, cwd=REPO_ROOT)
        if proc.returncode != 0:
            return proc.returncode

    if not args.check_only:
        args.out.mkdir(parents=True, exist_ok=True)
        print(f"[capture_visual_diff] Headless verification passed; capture targets: {args.resolutions}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
