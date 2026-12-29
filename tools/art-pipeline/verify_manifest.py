#!/usr/bin/env python3
"""
EXOSHELL — AssetManifest Schema & AAA Budget Verifier (WS8)

Validates `data/fighters/*/asset_manifest.json` against
`contracts/schemas/asset_manifest.json` and `docs/04-aaa-art-pipeline.md`:
  - Tiers L0_GREYBOX .. L4_FINAL with mandatory L0_GREYBOX fallback
  - glTF 2.0 primary format default
  - Required rig sockets: head_socket, l_hand_socket, r_hand_socket, root_motion
  - LOD0 tris <= 95,000, deform bones <= 110, helper bones <= 16, smear meshes <= 8,
    <= 3x 2K PBR texture sets, min 10.24 px/cm texel density, <= 180 shader instructions.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCHEMA_PATH = REPO_ROOT / "contracts" / "schemas" / "asset_manifest.json"
REQUIRED_SOCKETS = {"head_socket", "l_hand_socket", "r_hand_socket", "root_motion"}


def verify_manifest(path: Path, schema: dict) -> list[str]:
    errors: list[str] = []
    data = json.loads(path.read_text(encoding="utf-8"))

    for req in schema["required"]:
        if req not in data:
            errors.append(f"{path}: missing required key '{req}'")

    allowed_top = set(schema["properties"].keys())
    for extra in set(data.keys()) - allowed_top:
        errors.append(f"{path}: unexpected property '{extra}'")

    if data.get("contract_version") != 1:
        errors.append(f"{path}: contract_version must be 1")

    expected_slug = path.parent.name
    if data.get("fighter_id") != expected_slug:
        errors.append(f"{path}: fighter_id '{data.get('fighter_id')}' != '{expected_slug}'")

    valid_tiers = set(schema["properties"]["tier"]["enum"])
    if data.get("tier") not in valid_tiers:
        errors.append(f"{path}: invalid tier '{data.get('tier')}'")

    if data.get("primary_format") != "glTF 2.0":
        errors.append(f"{path}: primary_format must default to 'glTF 2.0'")

    if data.get("fallback_tier") != "L0_GREYBOX":
        errors.append(f"{path}: fallback_tier must be 'L0_GREYBOX'")

    sockets = set(data.get("required_sockets", []))
    missing_sockets = REQUIRED_SOCKETS - sockets
    if missing_sockets:
        errors.append(f"{path}: missing required sockets: {sorted(missing_sockets)}")

    budgets = data.get("budgets", {})
    if not isinstance(budgets, dict):
        errors.append(f"{path}: budgets must be an object")
    else:
        if budgets.get("lod0_max_tris", 0) > 95_000:
            errors.append(f"{path}: lod0_max_tris exceeds 95,000 AAA ceiling")
        if budgets.get("max_deform_bones", 0) > 110:
            errors.append(f"{path}: max_deform_bones exceeds 110 AAA ceiling")
        if budgets.get("max_dynamic_helper_bones", 0) > 16:
            errors.append(f"{path}: max_dynamic_helper_bones exceeds 16 AAA ceiling")
        if budgets.get("max_smear_meshes", 0) > 8:
            errors.append(f"{path}: max_smear_meshes exceeds 8")
        if budgets.get("max_pbr_texture_sets_2k", 0) > 3:
            errors.append(f"{path}: max_pbr_texture_sets_2k exceeds 3")
        if budgets.get("min_texel_density_px_per_cm", 0) < 10.24:
            errors.append(f"{path}: min_texel_density_px_per_cm below 10.24 px/cm")
        if budgets.get("max_shader_instructions_base_pass", 0) > 180:
            errors.append(f"{path}: max_shader_instructions_base_pass exceeds 180")

    actions = data.get("actions", {})
    if not isinstance(actions, dict) or len(actions) == 0:
        errors.append(f"{path}: actions must be a non-empty object")
    else:
        for action_name, action_def in actions.items():
            if not isinstance(action_def, dict):
                errors.append(f"{path}: action '{action_name}' must be an object")
                continue
            asset_path = action_def.get("asset_path", "")
            if not isinstance(asset_path, str) or not asset_path:
                errors.append(f"{path}: action '{action_name}' missing asset_path")
            if action_def.get("stepped_fps", 60) != 60:
                errors.append(f"{path}: action '{action_name}' stepped_fps must be 60")

    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL AssetManifest Verifier")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--all", action="store_true", help="Verify all fighter AssetManifests")
    group.add_argument("--fighter", type=str, help="Verify a single fighter AssetManifest")
    args = parser.parse_args()

    schema = json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))

    if args.all:
        targets = sorted((REPO_ROOT / "data" / "fighters").glob("*/asset_manifest.json"))
    else:
        targets = [REPO_ROOT / "data" / "fighters" / args.fighter / "asset_manifest.json"]

    if not targets:
        print("No asset_manifest.json files found.", file=sys.stderr)
        return 1

    total_errors = 0
    for path in targets:
        if not path.exists():
            print(f"FAIL: missing {path}", file=sys.stderr)
            total_errors += 1
            continue
        errs = verify_manifest(path, schema)
        if errs:
            for err in errs:
                print(f"FAIL: {err}", file=sys.stderr)
            total_errors += len(errs)
        else:
            print(f"PASS: {path.relative_to(REPO_ROOT)}")

    return 1 if total_errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
