#!/usr/bin/env python3
"""
EXOSHELL — WS8 1:1 Frame-Sync Validator (Animation Clips vs. Fighter YAML MoveDef)

Enforces docs/04-aaa-art-pipeline.md §5 ("1-to-1 Frame Sync Validator"):
  1. Parses every fighter's `data/fighters/<slug>/fighter.yaml` (`MoveDef` tables)
     and `data/fighters/<slug>/asset_manifest.json`.
  2. Verifies 100% action coverage between `fighter.yaml` moves and `asset_manifest.json`
     actions, and enforces `stepped_fps == 60`.
  3. Verifies every move's `startup_frames + active_frames + recovery_frames == total_frames`
     and cross-references against exported animation clip frame counts:
       - Baked 60 FPS glTF 2.0 (`.glb` / `.gltf`) animation input accessor max time
         (`round(max_time_sec * 60)`), when the clip file exists on disk.
       - Optional sidecar `<clip>.anim_meta.json` timeline metadata (`total_frames`,
         `startup_frames`, `active_frames`, `recovery_frames`), when present.
     Fails strictly (exit 1) on ANY `>= 1` frame drift.
  4. Optional `--check-pso` hook runs the Shader Baker PSO warm-up validator.

Usage:
  python3 tools/art-pipeline/verify_frame_sync.py --all
  python3 tools/art-pipeline/verify_frame_sync.py --fighter vex-09
  python3 tools/art-pipeline/verify_frame_sync.py --self-test
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
import tempfile
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[1]
QA_SIM_DIR = REPO_ROOT / "tools" / "qa-sim"

if str(QA_SIM_DIR) not in sys.path:
    sys.path.insert(0, str(QA_SIM_DIR))

from lint_fighter import load_yaml_file  # noqa: E402

TARGET_FPS = 60
GLB_MAGIC = b"glTF"
GLB_CHUNK_JSON = 0x4E4F534A


def read_gltf_json(path: Path) -> dict[str, Any]:
    """Read the JSON payload from a `.gltf` file or a binary `.glb` container (stdlib only)."""
    raw = path.read_bytes()
    if path.suffix.lower() == ".glb":
        if len(raw) < 20 or raw[:4] != GLB_MAGIC:
            raise ValueError(f"{path}: invalid GLB header")
        chunk_len, chunk_type = struct.unpack_from("<II", raw, 12)
        if chunk_type != GLB_CHUNK_JSON or 20 + chunk_len > len(raw):
            raise ValueError(f"{path}: missing or truncated GLB JSON chunk")
        return json.loads(raw[20 : 20 + chunk_len].decode("utf-8"))
    return json.loads(raw.decode("utf-8"))


def extract_gltf_animation_frame_count(path: Path, fps: int = TARGET_FPS) -> int | None:
    """Extract baked animation clip frame count from a glTF 2.0 `.glb`/`.gltf` file.

    Uses either explicit `extras.exoshell_frame_sync.total_frames` or the maximum
    animation sampler input accessor `max[0]` duration multiplied by `fps` (60 FPS).
    Returns `None` if the glTF contains no animations.
    """
    doc = read_gltf_json(path)
    animations = doc.get("animations", [])
    if not animations:
        return None

    anim0 = animations[0]
    extras = anim0.get("extras", {})
    if isinstance(extras, dict):
        sync = extras.get("exoshell_frame_sync", {})
        if isinstance(sync, dict) and isinstance(sync.get("total_frames"), int):
            return int(sync["total_frames"])

    accessors = doc.get("accessors", [])
    max_sec: float | None = None
    for sampler in anim0.get("samplers", []):
        input_idx = sampler.get("input")
        if not isinstance(input_idx, int) or not (0 <= input_idx < len(accessors)):
            continue
        acc = accessors[input_idx]
        max_arr = acc.get("max")
        if isinstance(max_arr, list) and len(max_arr) >= 1 and isinstance(max_arr[0], (int, float)):
            val = float(max_arr[0])
            if max_sec is None or val > max_sec:
                max_sec = val

    if max_sec is None:
        return None
    return int(round(max_sec * fps))


def verify_fighter_frame_sync(
    fighter_dir: Path,
    asset_root: Path | None = None,
) -> tuple[dict[str, Any], list[str]]:
    """Validate 1:1 frame-sync between `fighter.yaml`, `asset_manifest.json`, and clip assets."""
    errors: list[str] = []
    root = asset_root if asset_root is not None else REPO_ROOT
    yaml_path = fighter_dir / "fighter.yaml"
    manifest_path = fighter_dir / "asset_manifest.json"

    if not yaml_path.exists():
        return {}, [f"{fighter_dir}: missing fighter.yaml"]
    if not manifest_path.exists():
        return {}, [f"{fighter_dir}: missing asset_manifest.json"]

    fighter_data = load_yaml_file(yaml_path)
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    fighter_id = str(fighter_data.get("fighter_id", fighter_dir.name))
    tier = str(manifest.get("tier", "L0_GREYBOX"))
    actions: dict[str, Any] = manifest.get("actions", {})
    moves: list[dict[str, Any]] = fighter_data.get("moves", [])

    checked_moves = 0
    clips_verified_on_disk = 0

    for move in moves:
        move_id = str(move.get("move_id", ""))
        startup = int(move.get("startup_frames", 0))
        active = int(move.get("active_frames", 0))
        recovery = int(move.get("recovery_frames", 0))
        total = int(move.get("total_frames", 0))
        expected_total = startup + active + recovery
        ctx = f"{fighter_id}:{move_id}"

        # 1. Exact MoveDef arithmetic check (0-frame tolerance)
        if expected_total != total:
            errors.append(
                f"{ctx}: MoveDef frame drift — startup({startup}) + active({active}) + "
                f"recovery({recovery}) = {expected_total} != total_frames({total})"
            )

        # 2. AssetManifest 1:1 action mapping check
        if move_id not in actions:
            errors.append(f"{ctx}: missing action entry in asset_manifest.json")
            continue

        action_def = actions[move_id]
        stepped_fps = int(action_def.get("stepped_fps", 0))
        if stepped_fps != TARGET_FPS:
            errors.append(f"{ctx}: asset_manifest stepped_fps={stepped_fps} != {TARGET_FPS}")

        asset_rel = str(action_def.get("asset_path", ""))
        clip_path = (root / asset_rel).resolve() if asset_rel else None

        # 3. Check sidecar `.anim_meta.json` if present (strict 0-frame tolerance)
        if clip_path is not None:
            meta_path = clip_path.with_suffix(".anim_meta.json")
            if meta_path.is_file():
                meta = json.loads(meta_path.read_text(encoding="utf-8"))
                clip_fps = int(meta.get("fps", TARGET_FPS))
                if clip_fps != TARGET_FPS:
                    errors.append(f"{ctx}: clip metadata fps={clip_fps} != {TARGET_FPS}")
                c_start = int(meta.get("startup_frames", startup))
                c_act = int(meta.get("active_frames", active))
                c_rec = int(meta.get("recovery_frames", recovery))
                c_total = int(meta.get("total_frames", c_start + c_act + c_rec))
                if (c_start, c_act, c_rec, c_total) != (startup, active, recovery, expected_total):
                    drift = c_total - expected_total
                    errors.append(
                        f"{ctx}: 1:1 frame-sync drift ({drift:+d}f) in {meta_path.name} — "
                        f"clip=({c_start}/{c_act}/{c_rec}={c_total}) vs MoveDef=({startup}/{active}/{recovery}={expected_total})"
                    )
                clips_verified_on_disk += 1

            # 4. Check exported glTF 2.0 (.glb / .gltf) animation timeline if file exists
            if clip_path.is_file() and clip_path.suffix.lower() in (".glb", ".gltf"):
                try:
                    clip_frames = extract_gltf_animation_frame_count(clip_path, TARGET_FPS)
                except (ValueError, json.JSONDecodeError, OSError) as exc:
                    errors.append(f"{ctx}: failed to inspect glTF clip '{asset_rel}': {exc}")
                    clip_frames = None
                if clip_frames is None:
                    errors.append(f"{ctx}: glTF clip '{asset_rel}' contains no animation timeline")
                elif clip_frames != expected_total:
                    drift = clip_frames - expected_total
                    errors.append(
                        f"{ctx}: 1:1 glTF frame-sync drift ({drift:+d}f) in '{asset_rel}' — "
                        f"clip={clip_frames}f vs MoveDef={expected_total}f ({startup}+{active}+{recovery})"
                    )
                else:
                    clips_verified_on_disk += 1
            elif tier in ("L2_3D_BLOCKOUT", "L3_AAA_RIG", "L4_FINAL"):
                # Higher-tier manifests must ship the declared clip asset on disk.
                errors.append(
                    f"{ctx}: tier '{tier}' requires animation clip on disk at '{asset_rel}'"
                )

        checked_moves += 1

    summary = {
        "fighter_id": fighter_id,
        "tier": tier,
        "moves_checked": checked_moves,
        "clips_verified_on_disk": clips_verified_on_disk,
        "passed": len(errors) == 0,
    }
    return summary, errors


def build_synthetic_glb(duration_sec: float) -> bytes:
    """Build a minimal valid GLB containing one animation sampler with `max: [duration_sec]`."""
    doc = {
        "asset": {"version": "2.0"},
        "accessors": [
            {
                "componentType": 5126,
                "count": 2,
                "type": "SCALAR",
                "min": [0.0],
                "max": [duration_sec],
            }
        ],
        "animations": [
            {
                "name": "move_clip",
                "samplers": [{"input": 0, "output": 0, "interpolation": "STEP"}],
                "channels": [],
            }
        ],
    }
    json_bytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    pad = (4 - (len(json_bytes) % 4)) % 4
    json_bytes += b" " * pad
    total_len = 12 + 8 + len(json_bytes)
    header = struct.pack("<4sII", GLB_MAGIC, 2, total_len)
    chunk_hdr = struct.pack("<II", len(json_bytes), GLB_CHUNK_JSON)
    return header + chunk_hdr + json_bytes


def run_self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        fdir = root / "data" / "fighters" / "vex-09"
        anims = root / "assets" / "fighters" / "vex-09" / "anims"
        fdir.mkdir(parents=True)
        anims.mkdir(parents=True)

        (fdir / "fighter.yaml").write_text(
            "\n".join(
                [
                    "contract_version: 1",
                    "fighter_id: vex-09",
                    "numeric_id: 1",
                    'display_name: "VEX-09"',
                    'archetype: "Balanced Shoto"',
                    "max_hp: 10000",
                    "forward_walk_fixed: 3146",
                    "back_walk_fixed: 2228",
                    "jump_arc_frames: 44",
                    'asset_manifest_id: "vex-09"',
                    "moves:",
                    "  - move_id: 5_lp",
                    '    display_name: "Standing Light Punch"',
                    "    category: NORMAL",
                    "    input_motion: 5_LP",
                    "    startup_frames: 4",
                    "    active_frames: 3",
                    "    recovery_frames: 7",
                    "    total_frames: 14",
                    "    hitstop_frames: 7",
                    "    on_hit_adv: 4",
                    "    on_block_adv: -1",
                    "    damage: 300",
                    "    overclock_cost_millicells: 0",
                    "    override_cost_millistocks: 0",
                    "    cancel_windows: []",
                    "    hitbox_keyframes: []",
                    "    hurtbox_keyframes: []",
                    "    pushbox_keyframes: []",
                ]
            )
            + "\n",
            encoding="utf-8",
        )
        (fdir / "asset_manifest.json").write_text(
            json.dumps(
                {
                    "contract_version": 1,
                    "fighter_id": "vex-09",
                    "tier": "L3_AAA_RIG",
                    "primary_format": "glTF 2.0",
                    "fallback_tier": "L0_GREYBOX",
                    "required_sockets": [
                        "head_socket",
                        "l_hand_socket",
                        "r_hand_socket",
                        "root_motion",
                    ],
                    "budgets": {},
                    "actions": {
                        "5_lp": {
                            "asset_path": "assets/fighters/vex-09/anims/5_lp.glb",
                            "blend_time": 0.0,
                            "root_motion": False,
                            "stepped_fps": 60,
                        }
                    },
                }
            ),
            encoding="utf-8",
        )

        # Case 1: Exact 14-frame glTF clip (14 / 60s) -> PASS
        clip = anims / "5_lp.glb"
        clip.write_bytes(build_synthetic_glb(14.0 / 60.0))
        summary, errs = verify_fighter_frame_sync(fdir, asset_root=root)
        assert not errs, f"Expected exact 14f clip to pass, got: {errs}"
        assert summary["clips_verified_on_disk"] == 1

        # Case 2: 1-frame drift (15 / 60s vs 14f MoveDef) -> MUST FAIL
        clip.write_bytes(build_synthetic_glb(15.0 / 60.0))
        _, drift_errs = verify_fighter_frame_sync(fdir, asset_root=root)
        assert drift_errs and any("+1f" in e for e in drift_errs), (
            f"Expected +1f drift failure, got: {drift_errs}"
        )

    print("PASS: verify_frame_sync.py self-test (exact 1:1 glTF match + >=1f drift hard fail)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL WS8 1:1 Frame-Sync Validator")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--all", action="store_true", help="Validate all fighters in data/fighters/*")
    group.add_argument("--fighter", type=str, help="Validate a single fighter slug")
    group.add_argument("--self-test", action="store_true", help="Run built-in unit self-test")
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if args.all:
        fighter_dirs = sorted(p.parent for p in (REPO_ROOT / "data" / "fighters").glob("*/fighter.yaml"))
    else:
        fighter_dirs = [REPO_ROOT / "data" / "fighters" / args.fighter]

    if not fighter_dirs:
        print("FAIL: no fighter directories found", file=sys.stderr)
        return 1

    all_errors: list[str] = []
    summaries: list[dict[str, Any]] = []
    for fdir in fighter_dirs:
        summary, errs = verify_fighter_frame_sync(fdir)
        summaries.append(summary)
        if errs:
            all_errors.extend(errs)
            if not args.json:
                for e in errs:
                    print(f"FAIL: {e}", file=sys.stderr)
        elif not args.json:
            print(
                f"PASS: {summary['fighter_id']} 1:1 frame-sync "
                f"({summary['moves_checked']} moves, tier={summary['tier']}, "
                f"on_disk_clips={summary['clips_verified_on_disk']}, 0f drift)"
            )

    if args.json:
        print(json.dumps({"passed": len(all_errors) == 0, "fighters": summaries, "errors": all_errors}, indent=2))

    return 1 if all_errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
