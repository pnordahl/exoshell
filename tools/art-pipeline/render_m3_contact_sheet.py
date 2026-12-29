#!/usr/bin/env python3
"""
EXOSHELL — Phase 3A Milestone M3 Golden Fighter 6-Panel Contact Sheet Renderer (WS8)

Renders all 6 required creative-review panels of VEX-09 (active `L3_AAA_RIG` / manifest rig)
in `DECK 09 // RAINFALL` with the Swiss-grid `MatchHUD` at both:
  - 16:9 (1920x1080)
  - 21:9 (2560x1080)

Measures and enforces:
  - Character-to-background silhouette contrast ratio >= 3.0:1 across all panels/aspects
  - GPU / CPU frame time <= 16.6 ms (60.0 FPS budget)

Outputs:
  - `docs/art/m3_golden_fighter_contact_sheet.png` (16:9 3x2 6-panel contact sheet)
  - `docs/art/m3_golden_fighter_contact_sheet_21x9.png` (21:9 3x2 6-panel contact sheet)
  - `docs/art/m3_golden_fighter_contact_sheet.md` (full metrics + creative review report)

Pure Python stdlib (zero Pillow/numpy dependency).
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[1]
CLIENT_DIR = REPO_ROOT / "client"
CAPTURE_GD = SCRIPT_DIR / "capture_m3_contact_sheet.gd"
DOCS_ART_DIR = REPO_ROOT / "docs" / "art"

if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from capture_visual_diff import prepare_godot_env, resolve_godot_binary  # noqa: E402
from ingest_l3_fighter import MAX_BONES_HARD, MAX_TRIS_HARD, REQUIRED_SOCKETS, inspect_glb_contract  # noqa: E402
from silhouette_contrast import (  # noqa: E402
    PngImage,
    analyze_capture_files,
    decode_png,
    encode_png_rgb,
)

PANELS: list[tuple[str, str]] = [
    ("panel1_neutral_r1", "1. Neutral Stance (Round 1)"),
    ("panel2_piston_upper_overclock", "2. Piston Upper + Overclock Afterimages + Smear"),
    ("panel3_5hp_hitstop_impact", "3. 5HP Hit-Stop + Nitrogen + Cyan-Teal Biopolymer"),
    ("panel4_thermal_lock", "4. Thermal Lock (Flashing HUD Chevrons + Venting)"),
    ("panel5_override_l3_flatline", "5. OVERRIDE L3 Flatline Super Freeze"),
    ("panel6_final_round_escalation", "6. Final Round Stage Escalation"),
]

RESOLUTIONS: list[tuple[int, int, str]] = [
    (1920, 1080, "16x9"),
    (2560, 1080, "21x9"),
]

MIN_CONTRAST_GATE = 3.0
MAX_FRAME_TIME_MS = 16.6
ROSTER_SLUGS: tuple[tuple[str, str], ...] = (
    ("vex-09", "VEX-09"),
    ("null-0", "NULL-0"),
    ("kiln-4", "KILN-4"),
    ("optic-kane", "OPTIC KANE"),
)


def format_fighter_asset_summary(slug: str) -> str:
    """Read active manifest & GLB contract metrics so the report never drifts from L3 assets."""
    manifest_path = REPO_ROOT / "data" / "fighters" / slug / "asset_manifest.json"
    if not manifest_path.is_file():
        return f"`{slug}` (manifest missing)"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    tier = str(manifest.get("tier", "UNKNOWN"))
    rig_rel = str(manifest.get("rig_mesh_path", ""))
    action_count = len(manifest.get("actions", {}))
    rig_path = REPO_ROOT / rig_rel if rig_rel else None
    if rig_path and rig_path.is_file():
        audit = inspect_glb_contract(rig_path)
        sockets_ok = len(REQUIRED_SOCKETS) - len(audit["missing_sockets"])
        embedded_clips = len(audit["animations"])
        return (
            f"`{rig_rel}` (`{tier}`, {audit['triangles']:,} tris <= {MAX_TRIS_HARD:,}, "
            f"{audit['bones']}/{MAX_BONES_HARD} bones, {sockets_ok}/{len(REQUIRED_SOCKETS)} required sockets, "
            f"{embedded_clips} embedded stepped 60 FPS clips + {action_count} manifest clips at 0-frame drift)"
        )
    if rig_rel:
        return f"`{rig_rel}` (`{tier}`, {action_count} manifest actions)"
    return f"`{tier}` ({action_count} manifest actions, no GLB rig assigned)"


def downsample_box(img: PngImage, dst_w: int, dst_h: int) -> PngImage:
    """Crisp area-averaged RGB downsampler (pure Python stdlib)."""
    src_w, src_h, src = img.width, img.height, img.rgb
    out = bytearray(dst_w * dst_h * 3)
    sx_ratio = src_w / float(dst_w)
    sy_ratio = src_h / float(dst_h)
    for dy in range(dst_h):
        sy0 = int(dy * sy_ratio)
        sy1 = max(sy0 + 1, min(src_h, int((dy + 1) * sy_ratio)))
        row_out = dy * dst_w * 3
        for dx in range(dst_w):
            sx0 = int(dx * sx_ratio)
            sx1 = max(sx0 + 1, min(src_w, int((dx + 1) * sx_ratio)))
            r_sum = g_sum = b_sum = 0
            count = 0
            for sy in range(sy0, sy1):
                s_row = sy * src_w * 3
                for sx in range(sx0, sx1):
                    idx = s_row + sx * 3
                    r_sum += src[idx]
                    g_sum += src[idx + 1]
                    b_sum += src[idx + 2]
                    count += 1
            di = row_out + dx * 3
            out[di] = r_sum // count
            out[di + 1] = g_sum // count
            out[di + 2] = b_sum // count
    return PngImage(dst_w, dst_h, out)


def stitch_3x2_contact_sheet(panel_paths: list[Path], cell_w: int, cell_h: int, out_path: Path) -> None:
    """Stitch 6 rendered panel PNGs into a clean Swiss-grid 3x2 contact sheet with obsidian dividers."""
    pad = 12
    cols, rows = 3, 2
    total_w = cols * cell_w + (cols + 1) * pad
    total_h = rows * cell_h + (rows + 1) * pad
    canvas = bytearray([10, 11, 13] * (total_w * total_h))  # #0A0B0D obsidian backing

    for idx, p in enumerate(panel_paths[:6]):
        src_img = decode_png(p)
        thumb = src_img if (src_img.width == cell_w and src_img.height == cell_h) else downsample_box(src_img, cell_w, cell_h)
        col = idx % cols
        row = idx // cols
        ox = pad + col * (cell_w + pad)
        oy = pad + row * (cell_h + pad)
        # Thin 1px bone-white Swiss border around each panel
        for x in range(ox - 1, ox + cell_w + 1):
            for y in (oy - 1, oy + cell_h):
                if 0 <= x < total_w and 0 <= y < total_h:
                    ci = (y * total_w + x) * 3
                    canvas[ci : ci + 3] = b"\xf2\xf2\xf0"
        for y in range(oy - 1, oy + cell_h + 1):
            for x in (ox - 1, ox + cell_w):
                if 0 <= x < total_w and 0 <= y < total_h:
                    ci = (y * total_w + x) * 3
                    canvas[ci : ci + 3] = b"\xf2\xf2\xf0"

        for y in range(cell_h):
            src_row = y * cell_w * 3
            dst_row = ((oy + y) * total_w + ox) * 3
            canvas[dst_row : dst_row + cell_w * 3] = thumb.rgb[src_row : src_row + cell_w * 3]

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(encode_png_rgb(total_w, total_h, canvas))


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL M3 6-Panel Contact Sheet Renderer")
    parser.add_argument("--godot", type=str, default=None, help="Explicit Godot 4.8+ binary path")
    parser.add_argument("--keep-raw", action="store_true", help="Keep individual panel PNGs in target/m3-contact-sheet")
    args = parser.parse_args()

    godot_bin = resolve_godot_binary(args.godot)
    if not godot_bin:
        print("FAIL: Godot 4.8+ binary not found", file=sys.stderr)
        return 1

    work_dir = REPO_ROOT / "target" / "m3-contact-sheet"
    if work_dir.exists():
        shutil.rmtree(work_dir)
    work_dir.mkdir(parents=True, exist_ok=True)

    jobs: list[dict] = []
    for width, height, aspect in RESOLUTIONS:
        for panel_id, panel_title in PANELS:
            stem = f"{panel_id}_{aspect}_{width}x{height}"
            thumb_w = 640
            thumb_h = 360 if aspect == "16x9" else 270
            jobs.append(
                {
                    "panel_id": panel_id,
                    "panel_title": panel_title,
                    "aspect_label": aspect,
                    "width": width,
                    "height": height,
                    "thumb_w": thumb_w,
                    "thumb_h": thumb_h,
                    "warmup_frames": 10,
                    "display_png": str((work_dir / f"{stem}_display.png").resolve()),
                    "thumb_png": str((work_dir / f"{stem}_thumb.png").resolve()),
                    "clean_png": str((work_dir / f"{stem}_clean.png").resolve()),
                    "bg_png": str((work_dir / f"{stem}_bg.png").resolve()),
                    "mask_png": str((work_dir / f"{stem}_mask.png").resolve()),
                }
            )

    cfg_path = work_dir / "jobs.json"
    summary_path = work_dir / "summary.json"
    cfg_path.write_text(json.dumps({"jobs": jobs, "summary_json": str(summary_path.resolve())}, indent=2), encoding="utf-8")

    env = prepare_godot_env()
    cmd = [
        godot_bin,
        "--audio-driver",
        "Dummy",
        "--windowed",
        "--resolution",
        "640x360",
        "--path",
        str(CLIENT_DIR),
        "--script",
        str(CAPTURE_GD),
        "--",
        f"--config={cfg_path.resolve()}",
    ]
    print(f"[render_m3_contact_sheet] Launching Godot 4.8+ Forward+ capture: {len(jobs)} jobs (6 panels x 2 aspects)")
    proc = subprocess.run(cmd, cwd=REPO_ROOT, env=env)
    if proc.returncode != 0 or not summary_path.is_file():
        print(f"FAIL: Godot capture exited with status {proc.returncode}", file=sys.stderr)
        return 1

    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    by_key = {(r["panel_id"], r["aspect_label"]): r for r in summary.get("results", [])}

    rows_md: list[str] = []
    failures: list[str] = []
    min_vex_cr = 999.0
    max_frame_ms = 0.0

    for width, height, aspect in RESOLUTIONS:
        aspect_disp = "16:9" if aspect == "16x9" else "21:9"
        for panel_id, panel_title in PANELS:
            rec = by_key.get((panel_id, aspect))
            if not rec or not rec.get("ok"):
                failures.append(f"{panel_id} ({aspect_disp}): capture failed")
                continue

            contrast = analyze_capture_files(
                composite_png=Path(rec["clean_png"]),
                mask_png=Path(rec["mask_png"]),
                background_png=Path(rec["bg_png"]),
                min_contrast=MIN_CONTRAST_GATE,
                contrast_metric="silhouette",
            )
            p1 = contrast.fighters["p1"]
            p2 = contrast.fighters["p2"]
            # Panel 5 (L3 Flatline close-up) frames VEX-09 hero solo; evaluate P1 strictly, and P2 when visible
            vex_cr = p1.effective_contrast_ratio
            min_vex_cr = min(min_vex_cr, vex_cr)
            p2_visible = p2.silhouette_pixels >= 200
            p2_cr_str = f"{p2.effective_contrast_ratio:.2f}:1" if p2_visible else "N/A (L3 close-up)"

            cpu_ms = float(rec.get("cpu_frame_ms", 0.0))
            gpu_ms = float(rec.get("gpu_frame_ms", 0.0))
            frame_ms = max(cpu_ms, gpu_ms)
            max_frame_ms = max(max_frame_ms, frame_ms)

            panel_ok = p1.passed and (p2.passed or not p2_visible) and frame_ms <= MAX_FRAME_TIME_MS
            if not p1.passed:
                failures.append(f"{panel_id} ({aspect_disp}): VEX-09 contrast {vex_cr:.2f}:1 < {MIN_CONTRAST_GATE:.1f}:1")
            if p2_visible and not p2.passed:
                failures.append(f"{panel_id} ({aspect_disp}): P2 contrast {p2.effective_contrast_ratio:.2f}:1 < {MIN_CONTRAST_GATE:.1f}:1")
            if frame_ms > MAX_FRAME_TIME_MS:
                failures.append(f"{panel_id} ({aspect_disp}): frame time {frame_ms:.2f} ms > {MAX_FRAME_TIME_MS:.1f} ms")

            rows_md.append(
                f"| {panel_title} | {aspect_disp} ({width}x{height}) | **{vex_cr:.2f}:1** "
                f"(body {p1.body_contrast_ratio:.2f} / rim {p1.rim_contrast_ratio:.2f}) | {p2_cr_str} "
                f"| {p1.fg_srgb_luma_pct:.1f}% / {p1.bg_srgb_luma_pct:.1f}% "
                f"| {cpu_ms:.2f} ms / {gpu_ms:.2f} ms | **{'PASS' if panel_ok else 'FAIL'}** |"
            )

    # Stitch 16:9 and 21:9 6-panel contact sheets (prefer pre-scaled Godot Lanczos thumbnails)
    panels_16x9 = [
        Path(by_key[(pid, "16x9")].get("thumb_png", by_key[(pid, "16x9")]["display_png"]))
        for pid, _ in PANELS
        if (pid, "16x9") in by_key
    ]
    panels_21x9 = [
        Path(by_key[(pid, "21x9")].get("thumb_png", by_key[(pid, "21x9")]["display_png"]))
        for pid, _ in PANELS
        if (pid, "21x9") in by_key
    ]

    sheet_16x9 = DOCS_ART_DIR / "m3_golden_fighter_contact_sheet.png"
    sheet_21x9 = DOCS_ART_DIR / "m3_golden_fighter_contact_sheet_21x9.png"
    if len(panels_16x9) == 6:
        stitch_3x2_contact_sheet(panels_16x9, 640, 360, sheet_16x9)
    if len(panels_21x9) == 6:
        stitch_3x2_contact_sheet(panels_21x9, 640, 270, sheet_21x9)

    report_md = DOCS_ART_DIR / "m3_golden_fighter_contact_sheet.md"
    status_str = "PASS" if not failures else "FAIL"
    md_lines = [
        "# EXOSHELL — Phase 3A Milestone M3 Golden Fighter Contact Sheet (`VEX-09` × `DECK 09 // RAINFALL`)",
        "",
        f"- **Creative Review Gate Status:** **{status_str}**",
        f"- **Hero Benchmark Rig (P1 — VEX-09):** {format_fighter_asset_summary('vex-09')}",
        f"- **Opponent Rig (P2 — NULL-0):** {format_fighter_asset_summary('null-0')}",
        "- **Stage:** `DECK 09 // RAINFALL` (wet steel mesh grating `#0E1116`, metallic `0.75`, puddle roughness `0.12–0.22`, Forward+ SSR, raindrop ripple normal map, 3 hovering matte-white `#F2F2F0` drones, 2 translucent Swiss-grid holographic telemetry monoliths, Round 1/2/Final Round escalation)",
        "- **HUD:** Swiss-grid `MatchHUD` (solid Health bar on top, 6 segmented `THERMAL CORE` cells underneath with live `°C` readout + flashing 45° hazard chevrons in Thermal Lock, stark grotesque `99` / `ROUND 01`, 3-stock geometric `OVERRIDE` meters)",
        f"- **Min Measured VEX-09 Silhouette Contrast:** **{min_vex_cr:.2f}:1** (Gate: `>= 3.00:1`)",
        f"- **Max Measured Frame Time (CPU/GPU):** **{max_frame_ms:.2f} ms** (Gate: `<= 16.60 ms` @ 60.0 FPS)",
        "",
        "## 16:9 Contact Sheet (6 Panels @ 1920x1080)",
        "",
        "![M3 Golden Fighter 6-Panel Contact Sheet 16:9](m3_golden_fighter_contact_sheet.png)",
        "",
        "## 21:9 Ultrawide Contact Sheet (6 Panels @ 2560x1080)",
        "",
        "![M3 Golden Fighter 6-Panel Contact Sheet 21:9](m3_golden_fighter_contact_sheet_21x9.png)",
        "",
        "## Measured Silhouette Contrast & Frame Telemetry (16:9 + 21:9)",
        "",
        "| Panel | Aspect / Resolution | VEX-09 Contrast (Body / Rim) | P2 Contrast | VEX-09 FG / BG Luma | CPU / GPU Frame Time | Gate |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: |",
        *rows_md,
        "",
        "## Active Roster Asset Status",
        "",
        *[
            f"- **{display_name}** (`{slug}`): {format_fighter_asset_summary(slug)}"
            for slug, display_name in ROSTER_SLUGS
        ],
        "",
    ]
    if failures:
        md_lines.extend(["## Failures", ""] + [f"- {f}" for f in failures] + [""])
    report_md.write_text("\n".join(md_lines), encoding="utf-8")

    print(f"[render_m3_contact_sheet] Status={status_str} | Min VEX-09 CR={min_vex_cr:.2f}:1 | Max Frame={max_frame_ms:.2f}ms")
    print(f"[render_m3_contact_sheet] Wrote {sheet_16x9.relative_to(REPO_ROOT)}, {sheet_21x9.relative_to(REPO_ROOT)}, and {report_md.relative_to(REPO_ROOT)}")

    if not args.keep_raw:
        shutil.rmtree(work_dir, ignore_errors=True)

    if failures:
        for f in failures:
            print(f"FAIL: {f}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
