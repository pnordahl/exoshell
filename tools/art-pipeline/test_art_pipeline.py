#!/usr/bin/env python3
"""
EXOSHELL — Unit Tests for WS8 Art Pipeline Visual QA & Contrast Verification Tools.

Run with:
  python3 -m unittest tools/art-pipeline/test_art_pipeline.py -v
"""

from __future__ import annotations

import math
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import capture_visual_diff as cvd  # noqa: E402
import silhouette_contrast as sc  # noqa: E402
import verify_frame_sync as vfs  # noqa: E402
import verify_shader_pso as vsp  # noqa: E402


class TestPngAndLuminance(unittest.TestCase):
    def test_wcag_luminance_and_contrast_endpoints(self) -> None:
        black = sc.relative_luminance_rgb(0, 0, 0)
        white = sc.relative_luminance_rgb(255, 255, 255)
        self.assertAlmostEqual(black, 0.0, places=6)
        self.assertAlmostEqual(white, 1.0, places=6)
        self.assertAlmostEqual(sc.wcag_contrast_ratio(white, black), 21.0, places=5)
        self.assertAlmostEqual(sc.wcag_contrast_ratio(black, white), 21.0, places=5)
        self.assertAlmostEqual(sc.wcag_contrast_ratio(0.2, 0.2), 1.0, places=6)

    def test_png_encode_decode_roundtrip(self) -> None:
        w, h = 48, 32
        rgb = bytearray(w * h * 3)
        for y in range(h):
            for x in range(w):
                idx = (y * w + x) * 3
                rgb[idx] = (x * 5) & 0xFF
                rgb[idx + 1] = (y * 7) & 0xFF
                rgb[idx + 2] = ((x + y) * 3) & 0xFF

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "roundtrip.png"
            p.write_bytes(sc.encode_png_rgb(w, h, rgb))
            decoded = sc.decode_png(p)
            self.assertEqual(decoded.width, w)
            self.assertEqual(decoded.height, h)
            self.assertEqual(decoded.rgb, rgb)


class TestSilhouetteContrastGate(unittest.TestCase):
    def test_high_contrast_passes_3_to_1(self) -> None:
        comp, bg, mask = sc._make_synthetic_frame(240, 135, (22, 26, 34), (180, 190, 200), (200, 170, 140))
        res = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0)
        self.assertTrue(res.passed)
        self.assertGreaterEqual(res.fighters["p1"].effective_contrast_ratio, 5.0)
        self.assertGreaterEqual(res.fighters["p2"].effective_contrast_ratio, 5.0)
        self.assertEqual(res.failure_reasons, ())

    def test_dark_on_dark_fails_cleanly(self) -> None:
        comp, bg, mask = sc._make_synthetic_frame(240, 135, (28, 30, 34), (42, 44, 48), (36, 38, 42))
        res = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0)
        self.assertFalse(res.passed)
        self.assertLess(res.min_fighter_contrast_ratio, 3.0)
        self.assertEqual(len(res.failure_reasons), 2)

    def test_backlit_dark_silhouette_passes(self) -> None:
        comp, bg, mask = sc._make_synthetic_frame(240, 135, (150, 160, 170), (20, 24, 28), (18, 22, 26))
        res = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0)
        self.assertTrue(res.passed)
        self.assertGreaterEqual(res.min_fighter_contrast_ratio, 3.0)

    def test_rim_lit_armor_passes_silhouette_metric_and_fails_body_metric(self) -> None:
        comp, bg, mask = sc._make_synthetic_frame(
            360,
            220,
            (24, 28, 34),
            (36, 38, 42),
            (34, 36, 40),
            p1_rim_rgb=(170, 200, 220),
            p2_rim_rgb=(210, 175, 130),
        )
        res_sil = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0, contrast_metric="silhouette")
        res_body = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0, contrast_metric="body")
        self.assertTrue(res_sil.passed)
        self.assertGreaterEqual(res_sil.fighters["p1"].rim_contrast_ratio, 3.0)
        self.assertFalse(res_body.passed)

    def test_missing_fighter_fails_cleanly(self) -> None:
        w, h = 120, 80
        comp = sc.PngImage(w, h, bytearray([30, 30, 30] * (w * h)))
        bg = sc.PngImage(w, h, bytearray([30, 30, 30] * (w * h)))
        mask = sc.PngImage(w, h, bytearray(w * h * 3))
        res = sc.analyze_capture_images(comp, mask, bg, min_contrast=3.0)
        self.assertFalse(res.passed)
        self.assertEqual(res.fighters["p1"].silhouette_pixels, 0)
        self.assertEqual(res.fighters["p2"].silhouette_pixels, 0)


class TestCaptureVisualDiffHarness(unittest.TestCase):
    def test_stage_registry_and_resolutions(self) -> None:
        self.assertEqual(
            [s.stage_id for s in cvd.PHASE2_STAGES],
            ["deck_09_rainfall", "maglev_00", "test_bay_04"],
        )
        self.assertEqual(cvd.parse_resolution("1920x1080"), (1920, 1080, "16x9"))
        self.assertEqual(cvd.parse_resolution("2560x1080"), (2560, 1080, "21x9"))
        with self.assertRaises(ValueError):
            cvd.parse_resolution("not-a-res")
        with self.assertRaises(ValueError):
            cvd.parse_resolution("0x1080")

    def test_evaluate_capture_outputs_reports_all_stages_and_aspects(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            td = Path(tmp)
            out_dir = td / "out"
            an_dir = td / "analysis"
            out_dir.mkdir()
            an_dir.mkdir()
            jobs = cvd.build_capture_jobs(
                stages=list(cvd.PHASE2_STAGES),
                resolutions=[cvd.parse_resolution("1920x1080"), cvd.parse_resolution("2560x1080")],
                out_dir=out_dir,
                analysis_dir=an_dir,
            )
            self.assertEqual(len(jobs), 6)

            runner_results = []
            for job in jobs:
                comp, bg, mask = sc._make_synthetic_frame(160, 90, (24, 28, 34), (185, 195, 205), (205, 175, 140))
                Path(job["output_png"]).write_bytes(sc.encode_png_rgb(comp.width, comp.height, comp.rgb))
                Path(job["bg_png"]).write_bytes(sc.encode_png_rgb(bg.width, bg.height, bg.rgb))
                Path(job["mask_png"]).write_bytes(sc.encode_png_rgb(mask.width, mask.height, mask.rgb))
                runner_results.append({"output_png": job["output_png"], "ok": True, "scene_path": job["scene_path"]})

            rep = cvd.evaluate_capture_outputs(
                jobs, {"ok": True, "results": runner_results}, 3.0, "silhouette", cvd.DEFAULT_CLIENT_DIR
            )
            self.assertTrue(rep["passed"])
            self.assertEqual(len(rep["entries"]), 6)
            md = cvd.format_markdown_report(rep)
            for name in ("DECK 09 // RAINFALL", "MAGLEV 00", "TEST BAY 04"):
                self.assertIn(name, md)
            self.assertIn("16:9", md)
            self.assertIn("21:9", md)

    def test_cli_self_tests_exit_zero(self) -> None:
        for script in (
            SCRIPT_DIR / "silhouette_contrast.py",
            SCRIPT_DIR / "capture_visual_diff.py",
            SCRIPT_DIR / "audit_mesh.py",
        ):
            proc = subprocess.run([sys.executable, str(script), "--self-test"], capture_output=True, text=True)
            self.assertEqual(proc.returncode, 0, msg=proc.stderr or proc.stdout)

    def test_verify_manifest_all_passes(self) -> None:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT_DIR / "verify_manifest.py"), "--all"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr or proc.stdout)

    def test_frame_sync_validator_all_fighters_and_drift_rejection(self) -> None:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT_DIR / "verify_frame_sync.py"), "--all"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr or proc.stdout)

        proc_self = subprocess.run(
            [sys.executable, str(SCRIPT_DIR / "verify_frame_sync.py"), "--self-test"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc_self.returncode, 0, msg=proc_self.stderr or proc_self.stdout)

        # Direct synthetic GLB check: 14f exact vs 15f (+1f drift)
        with tempfile.TemporaryDirectory() as tmp:
            p14 = Path(tmp) / "exact14.glb"
            p14.write_bytes(vfs.build_synthetic_glb(14.0 / 60.0))
            self.assertEqual(vfs.extract_gltf_animation_frame_count(p14, 60), 14)

            p15 = Path(tmp) / "drift15.glb"
            p15.write_bytes(vfs.build_synthetic_glb(15.0 / 60.0))
            self.assertEqual(vfs.extract_gltf_animation_frame_count(p15, 60), 15)

    def test_shader_pso_contract_and_instruction_budget(self) -> None:
        info, errs = vsp.audit_shader_source()
        self.assertEqual(errs, [])
        self.assertTrue(info["passed"])
        self.assertLessEqual(info["estimated_instructions"], vsp.MAX_BASE_PASS_INSTRUCTIONS)
        self.assertGreaterEqual(info["uniform_count"], len(vsp.REQUIRED_UNIFORMS))


if __name__ == "__main__":
    unittest.main()
