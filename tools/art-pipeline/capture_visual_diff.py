#!/usr/bin/env python3
"""
PENANCE — Godot 4.8+ Visual QA Capture & 3:1 Silhouette Contrast Harness (WS8)

Phase 2 visual regression & silhouette separation pipeline:
  1. Captures clean full-window Godot 4.8+ Forward+ screenshots at 16:9 (1920x1080)
     and 21:9 (2560x1080) across all 3 stages:
       - The Tithe Foundry (`tithe_foundry`)
       - Transit Line Zero (`transit_line_zero`)
       - Cathedral of Cold Iron (`cathedral_cold_iron`)
  2. Executes automated 3:1 silhouette value separation verification using pixel-exact
     fighter masks and background reference passes, failing cleanly (exit 1) if any
     stage/aspect drops below `--min-contrast` (default 3.0:1).
  3. Emits structured JSON + Markdown per-stage/per-aspect QA reports.

Replaces legacy Node/npm capture commands with pure Godot 4.8+ CLI + Python stdlib.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from math import gcd
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[1]
DEFAULT_CLIENT_DIR = REPO_ROOT / "client"
CAPTURE_RUNNER_GD = SCRIPT_DIR / "capture_stage_runner.gd"

if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from silhouette_contrast import (  # noqa: E402
    CaptureContrastResult,
    analyze_capture_files,
    run_self_test as run_contrast_self_test,
)

HEADLESS_VERIFY_SCRIPTS = [
    "res://rendering/scripts/verify_rendering_scene.gd",
    "res://audio/scripts/verify_audio_adapter.gd",
    "res://ui/scripts/verify_hud_runtime.gd",
    "res://scripts/verify_m1_integration.gd",
]


@dataclass(frozen=True)
class StageSpec:
    stage_id: str
    display_name: str
    scene_path: str


PHASE2_STAGES: tuple[StageSpec, ...] = (
    StageSpec(
        stage_id="tithe_foundry",
        display_name="The Tithe Foundry",
        scene_path="res://rendering/scenes/stage_tithe_foundry.tscn",
    ),
    StageSpec(
        stage_id="transit_line_zero",
        display_name="Transit Line Zero",
        scene_path="res://rendering/scenes/stage_transit_line_zero.tscn",
    ),
    StageSpec(
        stage_id="cathedral_cold_iron",
        display_name="Cathedral of Cold Iron",
        scene_path="res://rendering/scenes/stage_cathedral_cold_iron.tscn",
    ),
)

STAGE_BY_ID: dict[str, StageSpec] = {s.stage_id: s for s in PHASE2_STAGES}


def parse_resolution(spec: str) -> tuple[int, int, str]:
    """Parse 'WxH' (e.g. '1920x1080', '2560x1080') into (width, height, aspect_label)."""
    cleaned = spec.strip().lower()
    if "x" not in cleaned:
        raise ValueError(f"Invalid resolution '{spec}': expected <width>x<height>")
    parts = cleaned.split("x", 1)
    try:
        w, h = int(parts[0]), int(parts[1])
    except ValueError as exc:
        raise ValueError(f"Invalid resolution '{spec}': width/height must be integers") from exc
    if w <= 0 or h <= 0:
        raise ValueError(f"Invalid resolution '{spec}': dimensions must be positive")

    # Canonical ultrawide / widescreen labels
    if (w, h) == (2560, 1080) or abs((w / h) - (21.0 / 9.0)) < 0.05:
        aspect = "21x9"
    else:
        g = gcd(w, h)
        aspect = f"{w // g}x{h // g}"
    return w, h, aspect


def format_aspect_ratio_colon(aspect_label: str) -> str:
    return aspect_label.replace("x", ":")


def resolve_godot_binary(explicit: str | None) -> str | None:
    if explicit:
        return explicit
    for candidate in (
        "godot",
        "godot4",
        "/Applications/Godot.app/Contents/MacOS/Godot",
        "/Applications/Godot_4.8.app/Contents/MacOS/Godot",
    ):
        found = shutil.which(candidate) or (candidate if Path(candidate).exists() else None)
        if found:
            return found
    return None


def prepare_godot_env(temp_home: Path | None = None) -> dict[str, str]:
    """Ensure Godot has a writable config directory (supports sandboxed macOS/CI runs)."""
    env = dict(os.environ)
    if platform.system() == "Darwin":
        godot_cfg = Path.home() / "Library" / "Application Support" / "Godot"
        writable = False
        try:
            godot_cfg.mkdir(parents=True, exist_ok=True)
            probe = godot_cfg / ".penance_write_probe"
            probe.write_text("ok", encoding="utf-8")
            probe.unlink(missing_ok=True)
            writable = True
        except OSError:
            writable = False

        if not writable:
            base = temp_home or (Path(tempfile.gettempdir()) / "penance_godot_home")
            (base / "Library" / "Application Support" / "Godot").mkdir(parents=True, exist_ok=True)
            (base / "Library" / "Caches" / "Godot").mkdir(parents=True, exist_ok=True)
            env["HOME"] = str(base)
    return env


def gdextension_library_present(project_dir: Path) -> bool:
    """Check whether the compiled Rust GDExtension library exists for this workspace."""
    workspace_root = project_dir.parent
    candidates = [
        workspace_root / "target" / "debug" / "libpenance_gdext_bridge.dylib",
        workspace_root / "target" / "release" / "libpenance_gdext_bridge.dylib",
        workspace_root / "target" / "debug" / "libpenance_gdext_bridge.so",
        workspace_root / "target" / "release" / "libpenance_gdext_bridge.so",
        workspace_root / "target" / "debug" / "penance_gdext_bridge.dll",
        workspace_root / "target" / "release" / "penance_gdext_bridge.dll",
    ]
    return any(p.exists() for p in candidates)


def ensure_godot_project_imported(godot_bin: str, project_dir: Path, env: dict[str, str]) -> int:
    ext_list = project_dir / ".godot" / "extension_list.cfg"
    if not ext_list.exists():
        import_cmd = [godot_bin, "--headless", "--path", str(project_dir), "--import"]
        print(f"[capture_visual_diff] Running: {' '.join(import_cmd)}")
        proc = subprocess.run(import_cmd, cwd=project_dir.parent, env=env)
        if proc.returncode != 0:
            return proc.returncode
    return 0


def run_headless_verification(godot_bin: str, project_dir: Path, env: dict[str, str]) -> int:
    rc = ensure_godot_project_imported(godot_bin, project_dir, env)
    if rc != 0:
        return rc

    boot_cmd = [godot_bin, "--headless", "--path", str(project_dir), "--quit"]
    print(f"[capture_visual_diff] Running: {' '.join(boot_cmd)}")
    proc = subprocess.run(boot_cmd, cwd=project_dir.parent, env=env)
    if proc.returncode != 0:
        return proc.returncode

    for script_path in HEADLESS_VERIFY_SCRIPTS:
        cmd = [godot_bin, "--headless", "--path", str(project_dir), "--script", script_path]
        print(f"[capture_visual_diff] Running: {' '.join(cmd)}")
        proc = subprocess.run(cmd, cwd=project_dir.parent, env=env)
        if proc.returncode != 0:
            return proc.returncode

    return 0


def build_capture_jobs(
    stages: list[StageSpec],
    resolutions: list[tuple[int, int, str]],
    out_dir: Path,
    analysis_dir: Path,
    round_state: int = 1,
    final_round: bool = False,
    p1_fighter_id: int = 1,
    p2_fighter_id: int = 3,
    p1_world: tuple[float, float] = (-2.2, 0.0),
    p2_world: tuple[float, float] = (2.2, 0.0),
    allow_fallback: bool = False,
    l3_preview_t: float = -1.0,
) -> list[dict]:
    jobs: list[dict] = []
    round_suffix = "" if round_state == 1 and not final_round else f"_r{round_state}"
    l3_suffix = "" if l3_preview_t < 0.0 else "_l3"
    for stage in stages:
        for width, height, aspect in resolutions:
            stem = f"{stage.stage_id}_{aspect}_{width}x{height}{round_suffix}{l3_suffix}"
            jobs.append(
                {
                    "stage_id": stage.stage_id,
                    "display_name": stage.display_name,
                    "scene_path": stage.scene_path,
                    "width": width,
                    "height": height,
                    "aspect_label": aspect,
                    "round_state": round_state,
                    "final_round": final_round,
                    "p1_fighter_id": p1_fighter_id,
                    "p2_fighter_id": p2_fighter_id,
                    "p1_world": [p1_world[0], p1_world[1]],
                    "p2_world": [p2_world[0], p2_world[1]],
                    "allow_fallback": allow_fallback,
                    "l3_preview_t": l3_preview_t,
                    "warmup_frames": 5,
                    "output_png": str((out_dir / f"{stem}.png").resolve()),
                    "bg_png": str((analysis_dir / f"{stem}_bg.png").resolve()),
                    "mask_png": str((analysis_dir / f"{stem}_mask.png").resolve()),
                }
            )
    return jobs


def format_markdown_report(report: dict) -> str:
    lines = [
        "# PENANCE — Phase 2 Visual QA & 3:1 Silhouette Separation Report",
        "",
        f"- **Status:** {'PASS' if report['passed'] else 'FAIL'}",
        f"- **Min Contrast Gate:** `>= {report['min_contrast_required']:.2f}:1` (metric: `{report['contrast_metric']}`)",
        f"- **Client Project:** `{report['project_dir']}`",
        f"- **Captures Evaluated:** {len(report['entries'])}",
        "",
        "| Stage | Aspect | Resolution | P1 Contrast | P2 Contrast | Min Contrast | Body / Rim (min) | FG / BG Luma % | Status |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |",
    ]
    for entry in report["entries"]:
        aspect = format_aspect_ratio_colon(entry["aspect_label"])
        res = f"{entry['width']}x{entry['height']}"
        if not entry["capture_ok"]:
            lines.append(
                f"| {entry['display_name']} | {aspect} | {res} | — | — | — | — | — | FAIL (capture) |"
            )
            continue
        c = entry["contrast"]
        p1 = c["fighters"]["p1"]
        p2 = c["fighters"]["p2"]
        min_body = min(p1["body_contrast_ratio"], p2["body_contrast_ratio"])
        min_rim = min(p1["rim_contrast_ratio"], p2["rim_contrast_ratio"])
        avg_fg_pct = 0.5 * (p1["fg_srgb_luma_pct"] + p2["fg_srgb_luma_pct"])
        avg_bg_pct = 0.5 * (p1["bg_srgb_luma_pct"] + p2["bg_srgb_luma_pct"])
        status = "PASS" if entry["passed"] else "FAIL"
        lines.append(
            f"| {entry['display_name']} | {aspect} | {res} "
            f"| {p1['effective_contrast_ratio']:.2f}:1 "
            f"| {p2['effective_contrast_ratio']:.2f}:1 "
            f"| **{c['min_fighter_contrast_ratio']:.2f}:1** "
            f"| {min_body:.2f}:1 / {min_rim:.2f}:1 "
            f"| {avg_fg_pct:.1f}% / {avg_bg_pct:.1f}% "
            f"| **{status}** |"
        )

    if report["failures"]:
        lines.extend(["", "## Failures", ""])
        for failure in report["failures"]:
            lines.append(f"- {failure}")

    lines.append("")
    return "\n".join(lines)


def evaluate_capture_outputs(
    jobs: list[dict],
    runner_summary: dict,
    min_contrast: float,
    contrast_metric: str,
    project_dir: Path,
) -> dict:
    """Run 3:1 silhouette contrast verification over all captured jobs and build report."""
    runner_by_out = {
        str(item.get("output_png", "")): item for item in runner_summary.get("results", [])
    }

    entries: list[dict] = []
    failures: list[str] = []

    for job in jobs:
        out_png = Path(job["output_png"])
        bg_png = Path(job["bg_png"])
        mask_png = Path(job["mask_png"])
        meta = runner_by_out.get(str(out_png), {})
        capture_ok = bool(meta.get("ok", False)) and out_png.exists() and mask_png.exists()

        entry: dict = {
            "stage_id": job["stage_id"],
            "display_name": job["display_name"],
            "scene_path": meta.get("scene_path", job["scene_path"]),
            "resolved_tier": meta.get("resolved_tier", ""),
            "resolved_via": meta.get("resolved_via", ""),
            "width": job["width"],
            "height": job["height"],
            "aspect_label": job["aspect_label"],
            "round_state": job["round_state"],
            "final_round": job["final_round"],
            "output_png": str(out_png),
            "capture_ok": capture_ok,
            "passed": False,
        }

        if not capture_ok:
            err = str(meta.get("error", f"missing capture artifacts for {out_png.name}"))
            entry["error"] = err
            failures.append(f"{job['stage_id']} ({job['width']}x{job['height']}): {err}")
            entries.append(entry)
            continue

        contrast: CaptureContrastResult = analyze_capture_files(
            composite_png=out_png,
            mask_png=mask_png,
            background_png=bg_png if bg_png.exists() else None,
            min_contrast=min_contrast,
            contrast_metric=contrast_metric,
        )
        entry["contrast"] = contrast.to_dict()
        entry["round_state_info"] = meta.get("round_state_info", {})
        entry["fighter_screen_rects"] = meta.get("fighter_screen_rects", [])
        entry["passed"] = contrast.passed

        if not contrast.passed:
            for reason in contrast.failure_reasons:
                failures.append(
                    f"{job['stage_id']} ({format_aspect_ratio_colon(job['aspect_label'])} "
                    f"{job['width']}x{job['height']}): {reason}"
                )

        entries.append(entry)

    return {
        "passed": len(failures) == 0 and len(entries) > 0,
        "min_contrast_required": min_contrast,
        "contrast_metric": contrast_metric,
        "project_dir": str(project_dir),
        "entries": entries,
        "failures": failures,
    }


def print_summary_table(report: dict) -> None:
    print("")
    print(
        f"[capture_visual_diff] Phase 2 Visual QA Summary "
        f"(gate >= {report['min_contrast_required']:.2f}:1, metric={report['contrast_metric']})"
    )
    print(
        f"{'Stage':<25} {'Aspect':<7} {'Resolution':<11} {'P1':>7} {'P2':>7} "
        f"{'Min':>7} {'Body/Rim':>13} {'FG/BG%':>11} {'Result':>6}"
    )
    print("-" * 102)
    for entry in report["entries"]:
        aspect = format_aspect_ratio_colon(entry["aspect_label"])
        res = f"{entry['width']}x{entry['height']}"
        if not entry["capture_ok"]:
            print(
                f"{entry['display_name']:<25} {aspect:<7} {res:<11} "
                f"{'ERR':>7} {'ERR':>7} {'ERR':>7} {'—':>13} {'—':>11} {'FAIL':>6}"
            )
            continue
        c = entry["contrast"]
        p1 = c["fighters"]["p1"]
        p2 = c["fighters"]["p2"]
        min_body = min(p1["body_contrast_ratio"], p2["body_contrast_ratio"])
        min_rim = min(p1["rim_contrast_ratio"], p2["rim_contrast_ratio"])
        fg_pct = 0.5 * (p1["fg_srgb_luma_pct"] + p2["fg_srgb_luma_pct"])
        bg_pct = 0.5 * (p1["bg_srgb_luma_pct"] + p2["bg_srgb_luma_pct"])
        status = "PASS" if entry["passed"] else "FAIL"
        print(
            f"{entry['display_name']:<25} {aspect:<7} {res:<11} "
            f"{p1['effective_contrast_ratio']:>6.2f}x {p2['effective_contrast_ratio']:>6.2f}x "
            f"{c['min_fighter_contrast_ratio']:>6.2f}x "
            f"{min_body:>5.2f}/{min_rim:<6.2f} "
            f"{fg_pct:>4.1f}/{bg_pct:<5.1f} "
            f"{status:>6}"
        )
    print("")
    if report["failures"]:
        for f in report["failures"]:
            print(f"FAIL: {f}", file=sys.stderr)


def run_self_test() -> int:
    """Run unit/self-tests on stage registry, resolution parsing, contrast & report evaluation."""
    rc = run_contrast_self_test()
    if rc != 0:
        return rc

    assert len(PHASE2_STAGES) == 3
    assert set(STAGE_BY_ID.keys()) == {"tithe_foundry", "transit_line_zero", "cathedral_cold_iron"}
    assert parse_resolution("1920x1080") == (1920, 1080, "16x9")
    assert parse_resolution("2560x1080") == (2560, 1080, "21x9")

    from silhouette_contrast import _make_synthetic_frame, encode_png_rgb

    with tempfile.TemporaryDirectory() as tmp:
        td = Path(tmp)
        out_dir = td / "out"
        an_dir = td / "analysis"
        out_dir.mkdir()
        an_dir.mkdir()
        jobs = build_capture_jobs(
            stages=[STAGE_BY_ID["tithe_foundry"]],
            resolutions=[parse_resolution("1920x1080"), parse_resolution("2560x1080")],
            out_dir=out_dir,
            analysis_dir=an_dir,
        )
        assert len(jobs) == 2

        # Write synthetic PASS captures and verify evaluator passes
        runner_results = []
        for job in jobs:
            comp, bg, mask = _make_synthetic_frame(160, 90, (24, 28, 34), (175, 185, 195), (195, 165, 130))
            Path(job["output_png"]).write_bytes(encode_png_rgb(comp.width, comp.height, comp.rgb))
            Path(job["bg_png"]).write_bytes(encode_png_rgb(bg.width, bg.height, bg.rgb))
            Path(job["mask_png"]).write_bytes(encode_png_rgb(mask.width, mask.height, mask.rgb))
            runner_results.append({"output_png": job["output_png"], "ok": True, "scene_path": job["scene_path"]})

        rep_pass = evaluate_capture_outputs(
            jobs, {"ok": True, "results": runner_results}, 3.0, "silhouette", DEFAULT_CLIENT_DIR
        )
        assert rep_pass["passed"], f"Expected PASS report, got {rep_pass}"
        md = format_markdown_report(rep_pass)
        assert "The Tithe Foundry" in md and "16:9" in md and "21:9" in md

        # Overwrite one capture with low-contrast dark-on-dark and verify evaluator FAILS cleanly
        comp_bad, bg_bad, mask_bad = _make_synthetic_frame(160, 90, (26, 28, 32), (40, 42, 46), (36, 38, 42))
        Path(jobs[1]["output_png"]).write_bytes(encode_png_rgb(comp_bad.width, comp_bad.height, comp_bad.rgb))
        Path(jobs[1]["bg_png"]).write_bytes(encode_png_rgb(bg_bad.width, bg_bad.height, bg_bad.rgb))
        Path(jobs[1]["mask_png"]).write_bytes(encode_png_rgb(mask_bad.width, mask_bad.height, mask_bad.rgb))

        rep_fail = evaluate_capture_outputs(
            jobs, {"ok": True, "results": runner_results}, 3.0, "silhouette", DEFAULT_CLIENT_DIR
        )
        assert not rep_fail["passed"], "Expected FAIL report when 21:9 contrast drops below 3.0:1"
        assert len(rep_fail["failures"]) >= 2

    print("PASS: capture_visual_diff.py self-test cleared stage registry, 16:9/21:9 parser, and 3:1 pass/fail gates.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="PENANCE Godot 4.8+ Phase 2 Visual QA Capture & 3:1 Silhouette Separation Harness"
    )
    parser.add_argument("--godot", type=str, default=None, help="Explicit path to Godot 4.8+ binary")
    parser.add_argument(
        "--project-dir",
        type=Path,
        default=DEFAULT_CLIENT_DIR,
        help="Path to Godot client project directory (default: <repo>/client)",
    )
    parser.add_argument("--check-only", action="store_true", help="Run headless project load & M1 runtime suites only")
    parser.add_argument("--self-test", action="store_true", help="Run Python unit/self-tests without launching Godot")
    parser.add_argument(
        "--stages",
        nargs="+",
        default=[s.stage_id for s in PHASE2_STAGES],
        choices=list(STAGE_BY_ID.keys()),
        help="Stages to capture (default: all 3 Phase 2 stages)",
    )
    parser.add_argument(
        "--resolutions",
        nargs="+",
        default=["1920x1080", "2560x1080"],
        help="Target viewport resolutions (default: 1920x1080 2560x1080)",
    )
    parser.add_argument("--round-state", type=int, default=1, choices=(1, 2, 3), help="Stage round state (1, 2, or 3)")
    parser.add_argument("--final-round", action="store_true", help="Force final-round environmental storytelling state")
    parser.add_argument("--p1-fighter", type=int, default=1, help="P1 fighter ID (1=Vex-09, 2=Sister Null, 3=Kiln-4, 4=Kane)")
    parser.add_argument("--p2-fighter", type=int, default=3, help="P2 fighter ID (default: 3=Kiln-4)")
    parser.add_argument("--l3-preview-t", type=float, default=-1.0, help="Optional normalized L3 Execution Rite preview t in [0,1]")
    parser.add_argument(
        "--min-contrast",
        type=float,
        default=3.0,
        help="Minimum required silhouette value separation contrast ratio (default: 3.0)",
    )
    parser.add_argument(
        "--contrast-metric",
        choices=("silhouette", "body", "rim"),
        default="silhouette",
        help="Contrast metric enforced against --min-contrast (default: silhouette)",
    )
    parser.add_argument(
        "--rendering-driver",
        type=str,
        default=None,
        help="Optional Godot rendering driver override (e.g. metal, vulkan, opengl3)",
    )
    parser.add_argument("--allow-fallback", action="store_true", help="Allow L0 greybox_arena.tscn fallback if a stage scene is absent")
    parser.add_argument("--skip-headless-checks", action="store_true", help="Skip headless runtime verification scripts before capture")
    parser.add_argument("--keep-analysis-passes", action="store_true", help="Retain intermediate background & silhouette mask PNGs")
    parser.add_argument("--screenshots-dir", type=Path, default=None, help="Optional directory to copy clean full-window screenshots")
    parser.add_argument("--out", type=Path, default=REPO_ROOT / "target" / "visual-diffs", help="Output directory for screenshots and reports")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    project_dir = args.project_dir.resolve()
    if not (project_dir / "project.godot").exists():
        print(f"ERROR: project.godot not found in {project_dir}", file=sys.stderr)
        return 1

    godot_bin = resolve_godot_binary(args.godot)
    if not godot_bin:
        print(
            "Godot 4.8+ binary not found on PATH. Install Godot 4.8+ and run:\n"
            f"  godot --headless --path {project_dir} --quit",
            file=sys.stderr,
        )
        return 1

    env = prepare_godot_env()

    if args.check_only:
        return run_headless_verification(godot_bin, project_dir, env)

    # Ensure project cache exists; run headless suites when GDExtension is built (unless skipped)
    if not args.skip_headless_checks:
        if gdextension_library_present(project_dir):
            rc = run_headless_verification(godot_bin, project_dir, env)
            if rc != 0:
                return rc
        else:
            rc = ensure_godot_project_imported(godot_bin, project_dir, env)
            if rc != 0:
                return rc
            print(
                "[capture_visual_diff] Note: GDExtension dylib not built in this workspace; "
                "skipping M1 live-sim headless suites and proceeding with visual stage captures."
            )

    try:
        parsed_resolutions = [parse_resolution(r) for r in args.resolutions]
    except ValueError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2

    selected_stages = [STAGE_BY_ID[sid] for sid in args.stages]
    out_dir = args.out.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    analysis_dir = out_dir / "_analysis"
    analysis_dir.mkdir(parents=True, exist_ok=True)

    jobs = build_capture_jobs(
        stages=selected_stages,
        resolutions=parsed_resolutions,
        out_dir=out_dir,
        analysis_dir=analysis_dir,
        round_state=args.round_state,
        final_round=(args.final_round or args.round_state >= 3),
        p1_fighter_id=args.p1_fighter,
        p2_fighter_id=args.p2_fighter,
        allow_fallback=args.allow_fallback,
        l3_preview_t=args.l3_preview_t,
    )

    config_json = analysis_dir / "capture_jobs.json"
    summary_json = analysis_dir / "runner_summary.json"
    config_json.write_text(
        json.dumps({"jobs": jobs, "summary_json": str(summary_json.resolve())}, indent=2),
        encoding="utf-8",
    )

    cmd = [
        godot_bin,
        "--audio-driver",
        "Dummy",
        "--windowed",
        "--resolution",
        "640x360",
        "--path",
        str(project_dir),
        "--script",
        str(CAPTURE_RUNNER_GD),
    ]
    if args.rendering_driver:
        cmd.extend(["--rendering-driver", args.rendering_driver])
    cmd.extend(["--", f"--config={config_json.resolve()}"])

    print(f"[capture_visual_diff] Launching Godot 4.8+ capture runner: {' '.join(cmd)}")
    proc = subprocess.run(cmd, cwd=project_dir.parent, env=env)

    runner_summary: dict = {"ok": False, "results": [], "failures": []}
    if summary_json.exists():
        runner_summary = json.loads(summary_json.read_text(encoding="utf-8"))

    report = evaluate_capture_outputs(
        jobs=jobs,
        runner_summary=runner_summary,
        min_contrast=args.min_contrast,
        contrast_metric=args.contrast_metric,
        project_dir=project_dir,
    )

    report_json_path = out_dir / "visual_qa_report.json"
    report_md_path = out_dir / "visual_qa_report.md"
    report_json_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    report_md_path.write_text(format_markdown_report(report), encoding="utf-8")

    if args.screenshots_dir is not None:
        ss_dir = args.screenshots_dir.resolve()
        ss_dir.mkdir(parents=True, exist_ok=True)
        for entry in report["entries"]:
            if entry["capture_ok"]:
                src = Path(entry["output_png"])
                shutil.copy2(src, ss_dir / src.name)

    if not args.keep_analysis_passes:
        shutil.rmtree(analysis_dir, ignore_errors=True)

    print_summary_table(report)
    print(f"[capture_visual_diff] Reports written: {report_json_path} & {report_md_path}")

    if proc.returncode != 0 and report["passed"]:
        print(
            f"FAIL: Godot capture process exited with status {proc.returncode}",
            file=sys.stderr,
        )
        return proc.returncode

    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
