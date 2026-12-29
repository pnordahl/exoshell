#!/usr/bin/env python3
"""
EXOSHELL — Fighter Schema & Frame-Data Invariant Linter (WS7 / frame-data-auditor)

Zero-dependency Python 3 stdlib validator that parses `data/fighters/<id>/fighter.yaml`
and enforces:
  1. Strict conformance to `contracts/schemas/fighter_definition.json` & `move_definition.json`
  2. All competitive `frame-data-auditor` invariants:
     - startup_frames + active_frames + recovery_frames == total_frames
     - startup_frames >= 3 for standard NORMAL moves
     - Invulnerable windows require explicit Overclock (>=2000) or EXOSHELL (>=1000) cost
     - THROW hitboxes must be ground_only and not air_only
     - hitstun_decay_bps >= 1200 (>= 12% combo decay)
     - jump_arc_frames in [42, 45]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
FIGHTER_SCHEMA_PATH = REPO_ROOT / "contracts" / "schemas" / "fighter_definition.json"
MOVE_SCHEMA_PATH = REPO_ROOT / "contracts" / "schemas" / "move_definition.json"


# ---------------------------------------------------------------------------
# Minimal strict YAML 1.2 block/flow parser (zero third-party deps)
# ---------------------------------------------------------------------------

def _strip_comment(line: str) -> str:
    in_quote: str | None = None
    escaped = False
    for idx, ch in enumerate(line):
        if escaped:
            escaped = False
            continue
        if ch == "\\" and in_quote == '"':
            escaped = True
            continue
        if ch in ('"', "'"):
            if in_quote is None:
                in_quote = ch
            elif in_quote == ch:
                in_quote = None
        elif ch == "#" and in_quote is None:
            return line[:idx].rstrip()
    return line.rstrip()


def _parse_scalar(raw: str) -> Any:
    s = raw.strip()
    if s == "" or s in ("null", "~"):
        return None
    if s == "true":
        return True
    if s == "false":
        return False
    if s.startswith("[") or s.startswith("{") or s.startswith('"'):
        return json.loads(s)
    if s.startswith("'") and s.endswith("'") and len(s) >= 2:
        return s[1:-1].replace("''", "'")
    if re.fullmatch(r"-?[0-9]+", s):
        return int(s)
    if re.fullmatch(r"-?[0-9]+\.[0-9]+", s):
        return float(s)
    return s


def _preprocess_yaml_lines(text: str) -> list[tuple[int, str]]:
    out: list[tuple[int, str]] = []
    for raw_line in text.splitlines():
        cleaned = _strip_comment(raw_line)
        if not cleaned.strip():
            continue
        indent = len(cleaned) - len(cleaned.lstrip(" "))
        out.append((indent, cleaned.lstrip(" ")))
    return out


def _parse_block(lines: list[tuple[int, str]], idx: int, base_indent: int) -> tuple[Any, int]:
    if idx >= len(lines):
        return None, idx
    indent, content = lines[idx]
    if indent < base_indent:
        return None, idx
    if content.startswith("- ") or content == "-":
        return _parse_list(lines, idx, indent)
    return _parse_dict(lines, idx, indent)


def _parse_list(lines: list[tuple[int, str]], idx: int, list_indent: int) -> tuple[list[Any], int]:
    result: list[Any] = []
    while idx < len(lines):
        indent, content = lines[idx]
        if indent < list_indent or not (content.startswith("- ") or content == "-"):
            break
        if indent > list_indent:
            raise ValueError(f"Unexpected indentation in list at token: {content}")
        rest = content[2:].lstrip() if content.startswith("- ") else ""
        idx += 1
        if not rest:
            val, idx = _parse_block(lines, idx, list_indent + 1)
            result.append(val)
        elif ":" in rest and not rest.startswith(('"', "'", "[", "{")):
            key, _, val_part = rest.partition(":")
            item: dict[str, Any] = {}
            val_part = val_part.strip()
            if val_part:
                item[key.strip()] = _parse_scalar(val_part)
            else:
                nested, idx = _parse_block(lines, idx, list_indent + 2)
                item[key.strip()] = nested
            # Consume sibling keys belonging to this list-item mapping
            while idx < len(lines) and lines[idx][0] > list_indent:
                sub_indent, sub_content = lines[idx]
                if sub_content.startswith("- "):
                    break
                k, _, vp = sub_content.partition(":")
                idx += 1
                vp = vp.strip()
                if vp:
                    item[k.strip()] = _parse_scalar(vp)
                else:
                    nested, idx = _parse_block(lines, idx, sub_indent + 1)
                    item[k.strip()] = nested
            result.append(item)
        else:
            result.append(_parse_scalar(rest))
    return result, idx


def _parse_dict(lines: list[tuple[int, str]], idx: int, dict_indent: int) -> tuple[dict[str, Any], int]:
    result: dict[str, Any] = {}
    while idx < len(lines):
        indent, content = lines[idx]
        if indent < dict_indent:
            break
        if indent > dict_indent:
            raise ValueError(f"Unexpected indentation in mapping at token: {content}")
        if content.startswith("- "):
            break
        key, sep, val_part = content.partition(":")
        if not sep:
            raise ValueError(f"Expected key: value pair, got: {content}")
        idx += 1
        val_part = val_part.strip()
        if val_part:
            result[key.strip()] = _parse_scalar(val_part)
        else:
            nested, idx = _parse_block(lines, idx, dict_indent + 1)
            result[key.strip()] = nested
    return result, idx


def load_yaml_file(path: Path) -> dict[str, Any]:
    try:
        import yaml  # type: ignore

        data = yaml.safe_load(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise ValueError("Top-level fighter YAML must be a mapping")
        return data
    except ModuleNotFoundError:
        lines = _preprocess_yaml_lines(path.read_text(encoding="utf-8"))
        parsed, _ = _parse_block(lines, 0, 0)
        if not isinstance(parsed, dict):
            raise ValueError("Top-level fighter YAML must be a mapping")
        return parsed


# ---------------------------------------------------------------------------
# Schema + Competitive Frame-Data Invariant Validation
# ---------------------------------------------------------------------------

def _is_int(v: Any) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def validate_box(box: Any, ctx: str, errors: list[str]) -> None:
    if not isinstance(box, dict):
        errors.append(f"{ctx}: box must be an object")
        return
    allowed = {"offset_x", "offset_y", "width", "height", "air_only", "ground_only"}
    for extra in set(box.keys()) - allowed:
        errors.append(f"{ctx}: unexpected box property '{extra}'")
    for req in ("offset_x", "offset_y", "width", "height"):
        if req not in box or not _is_int(box[req]):
            errors.append(f"{ctx}: missing or non-integer '{req}'")
    if _is_int(box.get("width")) and box["width"] < 1:
        errors.append(f"{ctx}: width must be >= 1")
    if _is_int(box.get("height")) and box["height"] < 1:
        errors.append(f"{ctx}: height must be >= 1")


def validate_fighter(path: Path, fighter_schema: dict[str, Any], move_schema: dict[str, Any]) -> list[str]:
    errors: list[str] = []
    data = load_yaml_file(path)

    # Top-level schema checks
    required_top = fighter_schema["required"]
    props_top = fighter_schema["properties"]
    for req in required_top:
        if req not in data:
            errors.append(f"{path}: missing required field '{req}'")
    for extra in set(data.keys()) - set(props_top.keys()):
        errors.append(f"{path}: unexpected field '{extra}'")

    if data.get("contract_version") != 1:
        errors.append(f"{path}: contract_version must equal 1")

    expected_slug = path.parent.name
    if data.get("fighter_id") != expected_slug:
        errors.append(f"{path}: fighter_id '{data.get('fighter_id')}' does not match directory '{expected_slug}'")

    jump_frames = data.get("jump_arc_frames")
    if not _is_int(jump_frames) or not (42 <= jump_frames <= 45):
        errors.append(f"{path}: jump_arc_frames ({jump_frames}) must be within 42..=45")

    max_hp = data.get("max_hp")
    if not _is_int(max_hp) or not (5000 <= max_hp <= 15000):
        errors.append(f"{path}: max_hp ({max_hp}) must be within 5000..=15000")

    moves = data.get("moves")
    if not isinstance(moves, list) or len(moves) == 0:
        errors.append(f"{path}: moves must be a non-empty list")
        return errors

    move_props = move_schema["properties"]
    move_req = move_schema["required"]
    valid_categories = set(move_props["category"]["enum"])
    valid_motions = set(move_props["input_motion"]["enum"])

    seen_move_ids: set[str] = set()
    for idx, move in enumerate(moves):
        mid = move.get("move_id", f"index_{idx}") if isinstance(move, dict) else f"index_{idx}"
        ctx = f"{path} [move={mid}]"
        if not isinstance(move, dict):
            errors.append(f"{ctx}: move entry must be a mapping")
            continue

        for req in move_req:
            if req not in move:
                errors.append(f"{ctx}: missing required field '{req}'")
        for extra in set(move.keys()) - set(move_props.keys()):
            errors.append(f"{ctx}: unexpected move property '{extra}'")

        if isinstance(mid, str):
            if mid in seen_move_ids:
                errors.append(f"{ctx}: duplicate move_id '{mid}'")
            seen_move_ids.add(mid)
            if not re.fullmatch(r"^[a-z0-9_]+$", mid):
                errors.append(f"{ctx}: move_id must match ^[a-z0-9_]+$")

        cat = move.get("category")
        if cat not in valid_categories:
            errors.append(f"{ctx}: invalid category '{cat}'")

        motion = move.get("input_motion")
        if motion not in valid_motions:
            errors.append(f"{ctx}: invalid input_motion '{motion}'")

        startup = move.get("startup_frames", 0)
        active = move.get("active_frames", 0)
        recovery = move.get("recovery_frames", 0)
        total = move.get("total_frames", 0)

        # Invariant 1: startup + active + recovery == total
        if all(_is_int(x) for x in (startup, active, recovery, total)):
            if startup + active + recovery != total:
                errors.append(
                    f"{ctx}: frame sum mismatch ({startup}+{active}+{recovery} != {total})"
                )
        else:
            errors.append(f"{ctx}: startup/active/recovery/total must all be integers")

        # Invariant 2: standard normals >= 3f startup
        if cat == "NORMAL" and _is_int(startup) and startup < 3:
            errors.append(f"{ctx}: NORMAL startup_frames ({startup}) must be >= 3")

        # Resource bounds
        oc_cost = move.get("overclock_cost_millicells", 0)
        pen_cost = move.get("override_cost_millistocks", 0)
        if not _is_int(oc_cost) or not (0 <= oc_cost <= 6000):
            errors.append(f"{ctx}: overclock_cost_millicells ({oc_cost}) must be in 0..=6000")
        if not _is_int(pen_cost) or not (0 <= pen_cost <= 3000):
            errors.append(f"{ctx}: override_cost_millistocks ({pen_cost}) must be in 0..=3000")

        # Invariant 3: invulnerable frames require explicit resource cost
        invuln = move.get("invulnerable_windows", [])
        if isinstance(invuln, list) and len(invuln) > 0:
            if oc_cost < 2000 and pen_cost < 1000:
                errors.append(
                    f"{ctx}: invulnerable_windows require overclock_cost_millicells >= 2000 or override_cost_millistocks >= 1000"
                )

        # Invariant 4: throw hitboxes must be ground_only and not air_only
        if cat == "THROW":
            for kf in move.get("hitbox_keyframes", []):
                for box in kf.get("boxes", []):
                    if box.get("air_only", False) or not box.get("ground_only", False):
                        errors.append(
                            f"{ctx}: THROW hitbox at frame {kf.get('frame')} must set ground_only: true and air_only: false"
                        )

        # Invariant 5: hitstun decay >= 12% (1200 bps)
        decay = move.get("hitstun_decay_bps", 1500)
        if not _is_int(decay) or not (1200 <= decay <= 10000):
            errors.append(f"{ctx}: hitstun_decay_bps ({decay}) must be in 1200..=10000")

        # Validate keyframe box lists
        for kf_field in ("hitbox_keyframes", "hurtbox_keyframes", "pushbox_keyframes"):
            kfs = move.get(kf_field, [])
            if not isinstance(kfs, list):
                errors.append(f"{ctx}: {kf_field} must be a list")
                continue
            for kf in kfs:
                if not isinstance(kf, dict) or not _is_int(kf.get("frame")) or not isinstance(kf.get("boxes"), list):
                    errors.append(f"{ctx}: invalid keyframe in {kf_field}")
                    continue
                if len(kf["boxes"]) > 4:
                    errors.append(f"{ctx}: {kf_field} frame {kf['frame']} exceeds MAX_ACTIVE_BOXES (4)")
                for b in kf["boxes"]:
                    validate_box(b, f"{ctx} {kf_field}@{kf['frame']}", errors)

    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL Fighter YAML & Frame-Data Linter")
    group = parser.add_mutually_exclusive_group(required=False)
    group.add_argument("--all", action="store_true", help="Validate every fighter in data/fighters/*")
    group.add_argument("--fighter", type=str, help="Validate a single fighter slug")
    parser.add_argument(
        "file",
        nargs="?",
        type=Path,
        help="Optional direct path to a fighter.yaml file",
    )
    args = parser.parse_args()

    if not args.all and not args.fighter and args.file is None:
        parser.error("one of --all, --fighter, or a fighter.yaml path is required")

    fighter_schema = json.loads(FIGHTER_SCHEMA_PATH.read_text(encoding="utf-8"))
    move_schema = json.loads(MOVE_SCHEMA_PATH.read_text(encoding="utf-8"))

    if args.all:
        targets = sorted((REPO_ROOT / "data" / "fighters").glob("*/fighter.yaml"))
    elif args.fighter:
        targets = [REPO_ROOT / "data" / "fighters" / args.fighter / "fighter.yaml"]
    else:
        target = args.file if args.file.is_absolute() else (Path.cwd() / args.file)
        targets = [target.resolve()]

    if not targets:
        print("No fighter.yaml files found.", file=sys.stderr)
        return 1

    total_errors = 0
    for path in targets:
        if not path.exists():
            print(f"FAIL: missing {path}", file=sys.stderr)
            total_errors += 1
            continue
        errs = validate_fighter(path, fighter_schema, move_schema)
        if errs:
            for err in errs:
                print(f"FAIL: {err}", file=sys.stderr)
            total_errors += len(errs)
        else:
            print(f"PASS: {path.relative_to(REPO_ROOT)}")

    return 1 if total_errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
