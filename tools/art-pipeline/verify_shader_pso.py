#!/usr/bin/env python3
"""
EXOSHELL — WS8 Shader Baker PSO Warm-Up & Instruction Budget Validator

Validates the Master Graphic Redline Fighter Shader (`client/rendering/shaders/graphic_redline_fighter.gdshader`):
  1. Confirms all required Graphic Redline uniforms exist:
     - Dual shadow-ramp termination (`shadow_ramp_primary_threshold`, `shadow_ramp_secondary_threshold`)
     - Camera-facing Fresnel rim-lighting (`fresnel_rim_color`, `fresnel_rim_power`, `fresnel_rim_strength`)
     - Wet specular response (`wetness`, `wet_roughness`, `wet_specular_boost`)
     - All 4 standardized emissive cyber-tells (`tell_overclock`, `tell_breach_arc`,
       `tell_meltdown`, `tell_unblockable`)
  2. Estimates base-pass shader instruction count against `docs/04-aaa-art-pipeline.md`
     budget (`<= 180` instructions).
  3. Optionally invokes Godot 4.8 headless PSO warm-up verification
     (`res://rendering/scripts/verify_shader_pso_warmup.gd`).
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[1]
DEFAULT_SHADER = REPO_ROOT / "client" / "rendering" / "shaders" / "graphic_redline_fighter.gdshader"
MAX_BASE_PASS_INSTRUCTIONS = 180

REQUIRED_UNIFORMS = (
    "albedo_color",
    "accent_color",
    "shadow_ramp_primary_threshold",
    "shadow_ramp_secondary_threshold",
    "fresnel_rim_color",
    "fresnel_rim_power",
    "fresnel_rim_strength",
    "wetness",
    "wet_roughness",
    "wet_specular_boost",
    "tell_overclock",
    "tell_breach_arc",
    "tell_meltdown",
    "tell_unblockable",
)

if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from capture_visual_diff import prepare_godot_env, resolve_godot_binary  # noqa: E402


def estimate_base_pass_instructions(shader_code: str) -> int:
    """Conservative static instruction count heuristic for Godot spatial shaders."""
    # Strip comments
    no_comments = re.sub(r"//.*", "", shader_code)
    no_comments = re.sub(r"/\*.*?\*/", "", no_comments, flags=re.S)
    # Count arithmetic/builtin operations in vertex + fragment + light bodies
    ops = re.findall(
        r"\b(mix|smoothstep|clamp|dot|normalize|pow|sin|cos|fract|abs|step|max|min)\b|[+\-*/]",
        no_comments,
    )
    return len(ops)


def audit_shader_source(shader_path: Path = DEFAULT_SHADER) -> tuple[dict[str, Any], list[str]]:
    errors: list[str] = []
    if not shader_path.is_file():
        return {}, [f"Missing shader file: {shader_path}"]

    code = shader_path.read_text(encoding="utf-8")
    if "shader_type spatial;" not in code:
        errors.append(f"{shader_path.name}: must declare `shader_type spatial;`")
    if "void fragment()" not in code or "void light()" not in code:
        errors.append(f"{shader_path.name}: must implement both `fragment()` and `light()`")

    declared_uniforms = set(re.findall(r"\buniform\s+\w+\s+([A-Za-z_][A-Za-z0-9_]*)", code))
    for req in REQUIRED_UNIFORMS:
        if req not in declared_uniforms:
            errors.append(f"{shader_path.name}: missing required uniform `{req}`")

    est_instructions = estimate_base_pass_instructions(code)
    if est_instructions > MAX_BASE_PASS_INSTRUCTIONS:
        errors.append(
            f"{shader_path.name}: estimated base-pass instructions ({est_instructions}) "
            f"exceed AAA budget ({MAX_BASE_PASS_INSTRUCTIONS})"
        )

    return {
        "shader_path": str(shader_path.relative_to(REPO_ROOT)),
        "uniform_count": len(declared_uniforms),
        "estimated_instructions": est_instructions,
        "max_instructions_budget": MAX_BASE_PASS_INSTRUCTIONS,
        "passed": len(errors) == 0,
    }, errors


def run_godot_pso_warmup(godot_bin: str | None = None) -> tuple[bool, str]:
    resolved = resolve_godot_binary(godot_bin)
    if not resolved:
        return False, "Godot 4.8 binary not found"
    env = prepare_godot_env()
    proc = subprocess.run(
        [
            resolved,
            "--headless",
            "--path",
            str(REPO_ROOT / "client"),
            "--script",
            "res://rendering/scripts/verify_shader_pso_warmup.gd",
        ],
        env=env,
        capture_output=True,
        text=True,
    )
    out = (proc.stdout + "\n" + proc.stderr).strip()
    return proc.returncode == 0 and "SHADER_PSO_WARMUP_PASS" in out, out


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL WS8 Shader Baker & PSO Warm-Up Validator")
    parser.add_argument("--shader", type=Path, default=DEFAULT_SHADER, help="Path to master .gdshader")
    parser.add_argument("--run-godot-pso", action="store_true", help="Also execute Godot 4.8 headless PSO warm-up")
    parser.add_argument("--godot", type=str, default=None, help="Explicit Godot binary path")
    parser.add_argument("--self-test", action="store_true", help="Run static shader contract self-test")
    args = parser.parse_args()

    info, errs = audit_shader_source(args.shader)
    if errs:
        for e in errs:
            print(f"FAIL: {e}", file=sys.stderr)
        return 1

    print(
        f"PASS: {info['shader_path']} static contract + budget "
        f"({info['uniform_count']} uniforms, ~{info['estimated_instructions']}/{info['max_instructions_budget']} est. instructions)"
    )

    if args.run_godot_pso:
        ok, out = run_godot_pso_warmup(args.godot)
        if not ok:
            print(f"FAIL: Godot 4.8 PSO warm-up failed:\n{out}", file=sys.stderr)
            return 1
        print("PASS: Godot 4.8 headless Shader Baker PSO warm-up (6 permutations + DECK 09 // RAINFALL look-dev)")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
