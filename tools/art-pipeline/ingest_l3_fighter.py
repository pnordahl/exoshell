#!/usr/bin/env python3
"""
EXOSHELL — Reusable Blender CLI L3 Mesh Ingestion & Auto-Retarget Pipeline

Accepts any raw external L3 `.glb` mesh (sculpted, ZBrush, Meshy/Tripo/Hunyuan3D,
Mixamo, AccuRIG, etc.) and ingests it deterministically into the EXOSHELL 0-frame-drift
combat rig & 60 FPS stepped animation contract.

Usage:
  # Standard external L3 ingestion (spawns Blender CLI headless automatically):
  python3 tools/art-pipeline/ingest_l3_fighter.py \
    --slug vex-09 --input path/to/raw_vex09.glb

  # End-to-end CI smoke test on the existing L2.5 VEX-09 rig (isolated temp dir):
  python3 tools/art-pipeline/ingest_l3_fighter.py --smoke-test

Pipeline stages:
  1. Transform normalization: upright (+Z up -> glTF +Y up), feet resting at y = 0.0,
     target height per fighter (1.82m VEX-09 / 1.70m NULL-0 / 2.02m KILN-4 / 1.88m OPTIC KANE),
     facing +X, transforms cleanly applied.
  2. Geometry decimation & cleanup: decimates proportionally if > 40,000 tris
     (preserving UVs and packed base-color/normal/roughness textures) to guarantee <= 45,000 tris.
  3. Rigging & Retargeting:
     - Unrigged mesh: fits the canonical 29-bone EXOSHELL combat armature (<= 96 bones)
       with automatic weights (plus deterministic nearest-bone fallback for non-manifold meshes).
     - External rig (Mixamo / AccuRIG / Rigify / Humanoid): maps & retargets bone names and
       vertex groups cleanly onto the canonical EXOSHELL rig contract.
     - Existing EXOSHELL rig: validates & preserves weights and adds any missing sockets/bones.
  4. Required sockets & smear meshes: guarantees all 4 required sockets
     (`head_socket`, `l_hand_socket`, `r_hand_socket`, `root_motion`) and velocity smear meshes
     (`SmearMesh_5HP`, `SmearMesh_PistonUpper`).
  5. Stepped 60 FPS animation baking: transfers/bakes all CONSTANT-interpolated 60 FPS clips
     synced 1:1 to `data/fighters/<slug>/fighter.yaml` (0-frame drift), exporting
     `<out_dir>/<slug>_l3.glb` + `<out_dir>/anims/<action>.glb` and updating
     `data/fighters/<slug>/asset_manifest.json` (`tier: L3_AAA_RIG` with `L0_GREYBOX` fallback).
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT_DIR = Path(__file__).resolve().parent
FPS = 60
MAX_TRIS_SOFT = 40_000
MAX_TRIS_HARD = 45_000
MAX_BONES_HARD = 96

FIGHTER_TARGET_HEIGHTS: dict[str, float] = {
    "vex-09": 1.82,
    "null-0": 1.70,
    "kiln-4": 2.02,
    "optic-kane": 1.88,
}

REQUIRED_SOCKETS = ("head_socket", "l_hand_socket", "r_hand_socket", "root_motion")

DEFAULT_BLENDER_CANDIDATES = (
    os.environ.get("BLENDER_BIN", ""),
    "/Applications/Blender.app/Contents/MacOS/Blender",
    shutil.which("blender") or "",
)

# Comprehensive Mixamo / AccuRIG / Rigify / Unity Humanoid -> EXOSHELL canonical bone map
EXTERNAL_BONE_MAP: dict[str, str] = {
    # Root / Pelvis / Spine
    "root": "root_motion",
    "armature": "root_motion",
    "hips": "pelvis",
    "pelvis": "pelvis",
    "cc_base_hip": "pelvis",
    "cc_base_pelvis": "pelvis",
    "spine": "spine_01",
    "spine01": "spine_01",
    "spine_01": "spine_01",
    "cc_base_waist": "spine_01",
    "spine1": "spine_02",
    "spine02": "spine_02",
    "spine_02": "spine_02",
    "cc_base_spine01": "spine_02",
    "spine2": "chest",
    "spine3": "chest",
    "chest": "chest",
    "upperchest": "chest",
    "cc_base_spine02": "chest",
    "neck": "neck",
    "cc_base_necktwist01": "neck",
    "head": "head",
    "cc_base_head": "head",
    # Left Arm
    "leftshoulder": "clavicle_l",
    "clavicle_l": "clavicle_l",
    "shoulder_l": "clavicle_l",
    "cc_base_l_clavicle": "clavicle_l",
    "leftarm": "upper_arm_l",
    "upperarm_l": "upper_arm_l",
    "upper_arm_l": "upper_arm_l",
    "cc_base_l_upperarm": "upper_arm_l",
    "leftforearm": "forearm_l",
    "lowerarm_l": "forearm_l",
    "forearm_l": "forearm_l",
    "cc_base_l_forearm": "forearm_l",
    "lefthand": "hand_l",
    "hand_l": "hand_l",
    "cc_base_l_hand": "hand_l",
    # Right Arm
    "rightshoulder": "clavicle_r",
    "clavicle_r": "clavicle_r",
    "shoulder_r": "clavicle_r",
    "cc_base_r_clavicle": "clavicle_r",
    "rightarm": "upper_arm_r",
    "upperarm_r": "upper_arm_r",
    "upper_arm_r": "upper_arm_r",
    "cc_base_r_upperarm": "upper_arm_r",
    "rightforearm": "forearm_r",
    "lowerarm_r": "forearm_r",
    "forearm_r": "forearm_r",
    "cc_base_r_forearm": "forearm_r",
    "righthand": "hand_r",
    "hand_r": "hand_r",
    "cc_base_r_hand": "hand_r",
    # Left Leg
    "leftupleg": "thigh_l",
    "thigh_l": "thigh_l",
    "cc_base_l_thigh": "thigh_l",
    "leftleg": "shin_l",
    "calf_l": "shin_l",
    "shin_l": "shin_l",
    "cc_base_l_calf": "shin_l",
    "leftfoot": "foot_l",
    "foot_l": "foot_l",
    "cc_base_l_foot": "foot_l",
    "lefttoebase": "toe_l",
    "toe_l": "toe_l",
    "cc_base_l_toebase": "toe_l",
    # Right Leg
    "rightupleg": "thigh_r",
    "thigh_r": "thigh_r",
    "cc_base_r_thigh": "thigh_r",
    "rightleg": "shin_r",
    "calf_r": "shin_r",
    "shin_r": "shin_r",
    "cc_base_r_calf": "shin_r",
    "rightfoot": "foot_r",
    "foot_r": "foot_r",
    "cc_base_r_foot": "foot_r",
    "righttoebase": "toe_r",
    "toe_r": "toe_r",
    "cc_base_r_toebase": "toe_r",
}

# Canonical 29-bone EXOSHELL armature definition (normalized to 1.82m reference height)
CANONICAL_BONES: list[tuple[str, tuple[float, float, float], tuple[float, float, float], str | None, bool]] = [
    ("root_motion", (0.0, 0.0, 0.0), (0.0, 0.0, 0.25), None, False),
    ("pelvis", (0.0, 0.0, 0.94), (0.0, 0.0, 1.06), "root_motion", False),
    ("spine_01", (0.0, 0.0, 1.06), (0.02, 0.0, 1.24), "pelvis", True),
    ("spine_02", (0.02, 0.0, 1.24), (0.03, 0.0, 1.44), "spine_01", True),
    ("chest", (0.03, 0.0, 1.44), (0.04, 0.0, 1.54), "spine_02", True),
    ("neck", (0.04, 0.0, 1.54), (0.05, 0.0, 1.62), "chest", True),
    ("head", (0.05, 0.0, 1.62), (0.06, 0.0, 1.82), "neck", True),
    ("head_socket", (0.14, 0.0, 1.70), (0.24, 0.0, 1.70), "head", False),
    ("clavicle_l", (0.02, 0.06, 1.48), (0.0, 0.23, 1.46), "chest", False),
    ("upper_arm_l", (0.0, 0.23, 1.46), (0.04, 0.26, 1.16), "clavicle_l", True),
    ("forearm_l", (0.04, 0.26, 1.16), (0.16, 0.24, 0.92), "upper_arm_l", True),
    ("hand_l", (0.16, 0.24, 0.92), (0.25, 0.22, 0.86), "forearm_l", True),
    ("l_hand_socket", (0.25, 0.22, 0.86), (0.35, 0.22, 0.86), "hand_l", False),
    ("clavicle_r", (0.02, -0.06, 1.48), (0.0, -0.25, 1.46), "chest", False),
    ("upper_arm_r", (0.0, -0.25, 1.46), (0.04, -0.30, 1.14), "clavicle_r", True),
    ("forearm_r", (0.04, -0.30, 1.14), (0.24, -0.28, 0.88), "upper_arm_r", True),
    ("siege_piston_r", (0.14, -0.29, 1.01), (0.26, -0.29, 1.01), "forearm_r", False),
    ("hand_r", (0.24, -0.28, 0.88), (0.38, -0.26, 0.84), "forearm_r", True),
    ("r_hand_socket", (0.38, -0.26, 0.84), (0.50, -0.26, 0.84), "hand_r", False),
    ("thigh_l", (0.0, 0.13, 0.92), (0.06, 0.14, 0.50), "pelvis", False),
    ("shin_l", (0.06, 0.14, 0.50), (0.0, 0.14, 0.12), "thigh_l", True),
    ("foot_l", (0.0, 0.14, 0.12), (0.16, 0.14, 0.04), "shin_l", True),
    ("toe_l", (0.16, 0.14, 0.04), (0.26, 0.14, 0.04), "foot_l", True),
    ("thigh_r", (0.0, -0.13, 0.92), (-0.04, -0.14, 0.50), "pelvis", False),
    ("shin_r", (-0.04, -0.14, 0.50), (-0.08, -0.14, 0.12), "thigh_r", True),
    ("foot_r", (-0.08, -0.14, 0.12), (0.08, -0.14, 0.04), "shin_r", True),
    ("toe_r", (0.08, -0.14, 0.04), (0.18, -0.14, 0.04), "foot_r", True),
    ("smear_5hp_bone", (0.35, -0.22, 1.24), (0.55, -0.22, 1.24), "chest", False),
    ("smear_piston_upper_bone", (0.28, -0.24, 1.15), (0.28, -0.24, 1.45), "root_motion", False),
]


def normalize_bone_key(raw_name: str) -> str:
    """Normalize Mixamo/AccuRIG/Rigify bone names for lookup in EXTERNAL_BONE_MAP."""
    s = raw_name.strip().lower()
    for prefix in ("mixamorig:", "mixamorig_", "def-", "org-", "bip01_", "bip001_", "j_bip_c_", "j_bip_"):
        if s.startswith(prefix):
            s = s[len(prefix):]
    s = s.replace(".", "_").replace(" ", "_")
    return s


def resolve_blender_binary(explicit: str | None = None) -> str | None:
    if explicit and Path(explicit).is_file():
        return explicit
    for cand in DEFAULT_BLENDER_CANDIDATES:
        if cand and Path(cand).is_file():
            return cand
    return None


def inspect_glb_contract(glb_path: Path) -> dict[str, Any]:
    """Read GLB JSON chunk directly (stdlib only) to audit tris, bones, sockets, and smears."""
    raw = glb_path.read_bytes()
    if len(raw) < 20 or raw[:4] != b"glTF":
        raise ValueError(f"{glb_path}: invalid GLB header")
    chunk_len, chunk_type = struct.unpack_from("<II", raw, 12)
    if chunk_type != 0x4E4F534A or 20 + chunk_len > len(raw):
        raise ValueError(f"{glb_path}: missing JSON chunk")
    doc = json.loads(raw[20 : 20 + chunk_len].decode("utf-8"))

    accessors = doc.get("accessors", [])
    total_tris = 0
    for mesh in doc.get("meshes", []):
        for prim in mesh.get("primitives", []):
            mode = prim.get("mode", 4)
            if mode != 4:
                continue
            if "indices" in prim:
                acc = accessors[prim["indices"]]
                total_tris += int(acc["count"]) // 3
            elif "POSITION" in prim.get("attributes", {}):
                acc = accessors[prim["attributes"]["POSITION"]]
                total_tris += int(acc["count"]) // 3

    nodes = doc.get("nodes", [])
    node_names = {str(n.get("name", "")) for n in nodes}
    skins = doc.get("skins", [])
    joint_count = max((len(s.get("joints", [])) for s in skins), default=0)
    anim_names = [str(a.get("name", "")) for a in doc.get("animations", [])]
    materials = doc.get("materials", [])
    has_mr_tex = any(
        isinstance(m.get("pbrMetallicRoughness"), dict)
        and "metallicRoughnessTexture" in m["pbrMetallicRoughness"]
        for m in materials
    )
    has_em_tex = any("emissiveTexture" in m for m in materials)

    return {
        "path": str(glb_path),
        "size_bytes": glb_path.stat().st_size,
        "triangles": total_tris,
        "bones": joint_count,
        "node_names": sorted(node_names),
        "missing_sockets": [s for s in REQUIRED_SOCKETS if s not in node_names],
        "has_smear_5hp": any("smearmesh_5hp" in n.lower() for n in node_names),
        "has_smear_piston_upper": any("smearmesh_pistonupper" in n.lower() for n in node_names),
        "has_metallic_roughness_tex": has_mr_tex,
        "has_emissive_tex": has_em_tex,
        "animations": anim_names,
    }


def update_fighter_manifest_l3(
    manifest_src: Path,
    manifest_dst: Path,
    slug: str,
    rig_rel_path: str,
    anims_rel_dir: str,
) -> dict[str, Any]:
    """Update fighter asset_manifest.json to L3_AAA_RIG while preserving L0_GREYBOX fallback."""
    data = json.loads(manifest_src.read_text(encoding="utf-8"))
    data["tier"] = "L3_AAA_RIG"
    data["primary_format"] = "glTF 2.0"
    data["fallback_tier"] = "L0_GREYBOX"
    data["rig_mesh_path"] = rig_rel_path
    data["required_sockets"] = list(REQUIRED_SOCKETS)

    actions = data.get("actions", {})
    for act_name, act_def in actions.items():
        if isinstance(act_def, dict):
            act_def["asset_path"] = f"{anims_rel_dir}/{act_name}.glb"
            act_def["blend_time"] = 0.0
            act_def["stepped_fps"] = FPS

    manifest_dst.parent.mkdir(parents=True, exist_ok=True)
    manifest_dst.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    return data


# ===========================================================================
# BLENDER HEADLESS EXECUTION ENGINE (runs only when `bpy` is available)
# ===========================================================================
def run_in_blender(args: argparse.Namespace) -> int:
    import bpy  # type: ignore
    import bmesh  # type: ignore
    from mathutils import Euler, Matrix, Vector  # type: ignore

    # Reuse canonical combat pose library & smear mesh helper from build_vex09_l25_rig.py
    if str(SCRIPT_DIR) not in sys.path:
        sys.path.insert(0, str(SCRIPT_DIR))
    import build_vex09_l25_rig as l25  # noqa: E402

    slug: str = args.slug
    input_glb = Path(args.input).resolve()
    if not input_glb.is_file():
        print(f"[ingest_l3] ERROR: input GLB not found: {input_glb}", file=sys.stderr)
        return 1

    target_height = float(args.target_height or FIGHTER_TARGET_HEIGHTS.get(slug, 1.82))
    out_dir = Path(args.out_dir).resolve()
    anims_dir = out_dir / "anims"
    slug_us = slug.replace("-", "_")
    out_rig_glb = out_dir / f"{slug_us}_l3.glb"

    fighter_yaml = REPO_ROOT / "data" / "fighters" / slug / "fighter.yaml"
    manifest_src = REPO_ROOT / "data" / "fighters" / slug / "asset_manifest.json"
    if not fighter_yaml.is_file() or not manifest_src.is_file():
        print(f"[ingest_l3] ERROR: missing fighter.yaml or asset_manifest.json for '{slug}'", file=sys.stderr)
        return 1

    moves = l25.parse_vex09_move_frames(fighter_yaml)
    manifest_data = json.loads(manifest_src.read_text(encoding="utf-8"))
    all_actions: list[str] = list(manifest_data.get("actions", {}).keys())

    # 1. Reset scene cleanly
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = FPS
    scene.render.fps_base = 1.0
    col = scene.collection

    # 2. Import raw external .glb
    bpy.ops.import_scene.gltf(filepath=str(input_glb))
    bpy.context.view_layer.update()

    # Clear imported animations so we bake clean 0-frame-drift 60 FPS clips
    for act in list(bpy.data.actions):
        bpy.data.actions.remove(act)

    imported_meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    imported_armatures = [o for o in bpy.context.scene.objects if o.type == "ARMATURE"]
    if not imported_meshes:
        print(f"[ingest_l3] ERROR: no mesh objects found in {input_glb}", file=sys.stderr)
        return 1

    # Helper to compute world-space bounding box of non-smear meshes
    def compute_mesh_bounds(objs: list[Any]) -> tuple[Vector, Vector]:
        body_objs = [o for o in objs if "smear" not in o.name.lower()] or objs
        min_v = Vector((1e9, 1e9, 1e9))
        max_v = Vector((-1e9, -1e9, -1e9))
        for obj in body_objs:
            for corner in obj.bound_box:
                wc = obj.matrix_world @ Vector(corner)
                min_v.x = min(min_v.x, wc.x)
                min_v.y = min(min_v.y, wc.y)
                min_v.z = min(min_v.z, wc.z)
                max_v.x = max(max_v.x, wc.x)
                max_v.y = max(max_v.y, wc.y)
                max_v.z = max(max_v.z, wc.z)
        return min_v, max_v

    # Determine if already on the canonical EXOSHELL rig
    primary_arm = imported_armatures[0] if imported_armatures else None
    is_exoshell_rig = (
        primary_arm is not None
        and "root_motion" in primary_arm.data.bones
        and "pelvis" in primary_arm.data.bones
        and "chest" in primary_arm.data.bones
    )

    # 3. Normalize transform (upright +Z up, feet at z=0.0 -> glTF y=0.0, target height, facing +X)
    # Remove any non-armature empty wrapper parents cleanly while keeping world transforms
    for obj in list(bpy.context.scene.objects):
        if obj.type == "MESH" and obj.parent is not None and obj.parent.type != "ARMATURE":
            mw = obj.matrix_world.copy()
            obj.parent = None
            obj.matrix_world = mw
    if primary_arm is not None and primary_arm.parent is not None:
        mw = primary_arm.matrix_world.copy()
        primary_arm.parent = None
        primary_arm.matrix_world = mw
    for obj in list(bpy.context.scene.objects):
        if obj.type == "EMPTY":
            bpy.data.objects.remove(obj, do_unlink=True)
    bpy.context.view_layer.update()

    roots_to_norm = [primary_arm] if primary_arm is not None else imported_meshes
    # Include any unparented meshes
    for m in imported_meshes:
        if m.parent is None and m not in roots_to_norm:
            roots_to_norm.append(m)

    # 3a. Detect & stand up Y-up / Y-down external meshes (e.g. TRELLIS.2 exports height along Y)
    min_v, max_v = compute_mesh_bounds(imported_meshes)
    span_x = max_v.x - min_v.x
    span_y = max_v.y - min_v.y
    span_z = max_v.z - min_v.z
    y_axis_stood_up = False
    if not is_exoshell_rig and span_y > span_z * 1.4 and span_y >= span_x * 0.85:
        band_h = span_y * 0.10
        lo_xs: list[float] = []
        hi_xs: list[float] = []
        for mo in imported_meshes:
            if "smear" in mo.name.lower():
                continue
            mw = mo.matrix_world
            for v in mo.data.vertices:
                wc = mw @ v.co
                if wc.y <= min_v.y + band_h:
                    lo_xs.append(wc.x)
                elif wc.y >= max_v.y - band_h:
                    hi_xs.append(wc.x)
        w_lo = (max(lo_xs) - min(lo_xs)) if lo_xs else 1e9
        w_hi = (max(hi_xs) - min(hi_xs)) if hi_xs else 1e9
        if w_lo < w_hi:
            # Head is at -Y, front is -Z, left is +X -> RotZ(+90) @ RotX(-90) maps -Y->+Z, -Z->+X, +X->+Y
            stand_rot = Matrix.Rotation(math.radians(90.0), 4, "Z") @ Matrix.Rotation(math.radians(-90.0), 4, "X")
            print(f"[ingest_l3] Detected -Y-up external mesh (w_lo={w_lo:.3f} < w_hi={w_hi:.3f}); standing upright & facing +X")
        else:
            stand_rot = Matrix.Rotation(math.radians(-90.0), 4, "Z") @ Matrix.Rotation(math.radians(90.0), 4, "X")
            print(f"[ingest_l3] Detected +Y-up external mesh (w_hi={w_hi:.3f} <= w_lo={w_lo:.3f}); standing upright & facing +X")
        for r in roots_to_norm:
            r.matrix_world = stand_rot @ r.matrix_world
        bpy.context.view_layer.update()
        y_axis_stood_up = True

    min_v, max_v = compute_mesh_bounds(imported_meshes)
    cur_h = max(max_v.z - min_v.z, 1e-4)
    cur_w_x = max_v.x - min_v.x
    cur_w_y = max_v.y - min_v.y

    scale_factor = target_height / cur_h
    center_x = 0.5 * (min_v.x + max_v.x)
    center_y = 0.5 * (min_v.y + max_v.y)
    foot_z = min_v.z

    # Auto-orient unrigged / external -Y front-facing characters so they face +X
    rot_z_deg = float(args.rotate_z)
    if rot_z_deg == 0.0 and not is_exoshell_rig and not y_axis_stood_up and cur_w_x > cur_w_y * 1.25:
        rot_z_deg = -90.0

    norm_rot = Matrix.Rotation(math.radians(rot_z_deg), 4, "Z")
    norm_scale = Matrix.Diagonal((scale_factor, scale_factor, scale_factor, 1.0))
    norm_trans = Matrix.Translation(Vector((-center_x, -center_y, -foot_z)))
    norm_xform = norm_rot @ norm_scale @ norm_trans

    # Skip re-centering X/Y if already a canonical EXOSHELL rig at the right scale & feet on floor
    needs_norm = (
        not is_exoshell_rig
        or y_axis_stood_up
        or abs(scale_factor - 1.0) > 0.015
        or abs(foot_z) > 0.015
        or abs(rot_z_deg) > 0.01
    )
    if needs_norm:
        for r in roots_to_norm:
            r.matrix_world = norm_xform @ r.matrix_world
        bpy.context.view_layer.update()
        # Apply transforms cleanly on roots & meshes
        bpy.ops.object.select_all(action="DESELECT")
        for obj in ([primary_arm] if primary_arm else []) + imported_meshes:
            obj.select_set(True)
        bpy.context.view_layer.objects.active = primary_arm if primary_arm else imported_meshes[0]
        bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
        bpy.context.view_layer.update()



    # 3b. Sanitize imported external materials: preserve Base Color + Metallic/Roughness texture
    # (0 Blender glTF export warnings) and auto-extract a clean packed HDR emissive mask per fighter.
    if not is_exoshell_rig:
        import numpy as np  # type: ignore

        def _trace_socket_image(sock: Any, depth: int = 0) -> Any:
            if depth > 6 or not sock.is_linked:
                return None
            src_node = sock.links[0].from_node
            if src_node.type == "TEX_IMAGE" and getattr(src_node, "image", None) is not None:
                return src_node.image
            for inp in src_node.inputs:
                if inp.is_linked:
                    found = _trace_socket_image(inp, depth + 1)
                    if found is not None:
                        return found
            return None

        def _build_auto_emissive_mask(base_img: Any, fighter_slug: str) -> tuple[Any, float]:
            """Extract crisp HDR emissive mask from high-saturation Graphic Redline accent pixels."""
            w, h = int(base_img.size[0]), int(base_img.size[1])
            buf = np.empty(w * h * 4, dtype=np.float32)
            base_img.pixels.foreach_get(buf)
            rgba = buf.reshape((h, w, 4))
            r = rgba[:, :, 0]
            g = rgba[:, :, 1]
            b = rgba[:, :, 2]

            cmax = np.maximum(np.maximum(r, g), b)
            cmin = np.minimum(np.minimum(r, g), b)
            delta = cmax - cmin
            sat = np.where(cmax > 1e-4, delta / np.maximum(cmax, 1e-4), 0.0)

            hue = np.zeros_like(cmax)
            m_r = (delta > 1e-4) & (cmax == r)
            m_g = (delta > 1e-4) & (cmax == g) & (~m_r)
            m_b = (delta > 1e-4) & (~m_r) & (~m_g)
            hue[m_r] = 60.0 * (((g[m_r] - b[m_r]) / delta[m_r]) % 6.0)
            hue[m_g] = 60.0 * (((b[m_g] - r[m_g]) / delta[m_g]) + 2.0)
            hue[m_b] = 60.0 * (((r[m_b] - g[m_b]) / delta[m_b]) + 4.0)

            out = np.zeros((h, w, 4), dtype=np.float32)
            out[:, :, 3] = 1.0

            if fighter_slug == "null-0":
                # Acid volt (#D4FF00) + hyper-cyan (#00F0FF) accents
                volt_w = np.clip((sat - 0.40) / 0.25, 0.0, 1.0) * np.clip((cmax - 0.38) / 0.25, 0.0, 1.0)
                volt_mask = (hue >= 52.0) & (hue <= 118.0) & (volt_w > 0.0)
                cyan_w = np.clip((sat - 0.40) / 0.25, 0.0, 1.0) * np.clip((cmax - 0.38) / 0.25, 0.0, 1.0)
                cyan_mask = (hue >= 165.0) & (hue <= 218.0) & (cyan_w > 0.0)
                out[volt_mask, 0] = 0.831 * volt_w[volt_mask]
                out[volt_mask, 1] = 1.000 * volt_w[volt_mask]
                out[volt_mask, 2] = 0.000
                out[cyan_mask, 0] = 0.000
                out[cyan_mask, 1] = 0.941 * cyan_w[cyan_mask]
                out[cyan_mask, 2] = 1.000 * cyan_w[cyan_mask]
                active_pct = 100.0 * float(np.count_nonzero(volt_mask | cyan_mask)) / float(max(w * h, 1))
            else:
                # Signal orange (#FF3B00) accents (excluding warm desaturated skin tones)
                org_w = np.clip((sat - 0.48) / 0.24, 0.0, 1.0) * np.clip((cmax - 0.42) / 0.24, 0.0, 1.0)
                org_mask = (
                    ((hue <= 38.0) | (hue >= 348.0))
                    & (r > g * 1.24)
                    & (r > b * 1.70)
                    & (org_w > 0.0)
                )
                out[org_mask, 0] = 1.000 * org_w[org_mask]
                out[org_mask, 1] = 0.231 * org_w[org_mask]
                out[org_mask, 2] = 0.000
                active_pct = 100.0 * float(np.count_nonzero(org_mask)) / float(max(w * h, 1))

            em_img = bpy.data.images.new(f"{slug_us.upper()}_EmissiveMask", width=w, height=h, alpha=False)
            em_img.colorspace_settings.name = "sRGB"
            em_img.pixels.foreach_set(out.ravel())
            em_img.pack()
            return em_img, active_pct

        sanitized_mats: set[str] = set()
        for mo in imported_meshes:
            if "smear" in mo.name.lower():
                continue
            for mat in mo.data.materials:
                if mat is None or mat.name in sanitized_mats or not mat.use_nodes:
                    continue
                sanitized_mats.add(mat.name)
                nt = mat.node_tree
                bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
                if bsdf is None:
                    continue
                base_img = _trace_socket_image(bsdf.inputs["Base Color"])
                if base_img is None:
                    continue
                mr_img = _trace_socket_image(bsdf.inputs["Roughness"]) or _trace_socket_image(bsdf.inputs["Metallic"])
                if mr_img is base_img:
                    mr_img = None

                base_img.colorspace_settings.name = "sRGB"
                if not base_img.packed_file:
                    try:
                        base_img.pack()
                    except RuntimeError:
                        pass
                if mr_img is not None:
                    mr_img.colorspace_settings.name = "Non-Color"
                    if not mr_img.packed_file:
                        try:
                            mr_img.pack()
                        except RuntimeError:
                            pass

                em_img, em_pct = _build_auto_emissive_mask(base_img, slug)

                # Rebuild clean Principled BSDF graph (1 Base Color + 1 optional ORM + 1 Emissive; 0 glTF warnings)
                nt.nodes.clear()
                out_node = nt.nodes.new("ShaderNodeOutputMaterial")
                out_node.location = (360, 0)
                new_bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
                new_bsdf.location = (0, 0)
                new_bsdf.inputs["Metallic"].default_value = 0.12
                new_bsdf.inputs["Roughness"].default_value = 0.56

                tex_node = nt.nodes.new("ShaderNodeTexImage")
                tex_node.location = (-380, 220)
                tex_node.image = base_img
                nt.links.new(tex_node.outputs["Color"], new_bsdf.inputs["Base Color"])

                if mr_img is not None:
                    mr_node = nt.nodes.new("ShaderNodeTexImage")
                    mr_node.location = (-560, -40)
                    mr_node.image = mr_img
                    sep_node = nt.nodes.new("ShaderNodeSeparateColor")
                    sep_node.mode = "RGB"
                    sep_node.location = (-260, -40)
                    nt.links.new(mr_node.outputs["Color"], sep_node.inputs["Color"])
                    nt.links.new(sep_node.outputs["Green"], new_bsdf.inputs["Roughness"])
                    nt.links.new(sep_node.outputs["Blue"], new_bsdf.inputs["Metallic"])

                em_node = nt.nodes.new("ShaderNodeTexImage")
                em_node.location = (-380, -320)
                em_node.image = em_img
                nt.links.new(em_node.outputs["Color"], new_bsdf.inputs["Emission"])
                new_bsdf.inputs["Emission Strength"].default_value = 2.5

                nt.links.new(new_bsdf.outputs["BSDF"], out_node.inputs["Surface"])
                print(
                    f"[ingest_l3] Sanitized material '{mat.name}' -> Base Color '{base_img.name}' (sRGB), "
                    f"MR={'preserved:' + mr_img.name if mr_img else 'scalar'}, "
                    f"AutoEmissive='{em_img.name}' ({em_pct:.2f}% accent pixels)"
                )

        for img in list(bpy.data.images):
            if img.users == 0:
                bpy.data.images.remove(img)

    # 4. Geometry cleanup, vertex welding & decimation if > 40,000 tris (guarantees <= 45,000 tris, preserves UVs)
    def count_tris(mesh_objs: list[Any]) -> int:
        total = 0
        for mo in mesh_objs:
            mo.data.calc_loop_triangles()
            total += len(mo.data.loop_triangles)
        return total

    # 4a. Weld unwelded UV-island vertices BEFORE decimation (prevents TRELLIS.2 shard tearing & broken normals)
    if primary_arm is None:
        for mo in imported_meshes:
            if "smear" in mo.name.lower():
                continue
            bm = bmesh.new()
            bm.from_mesh(mo.data)
            v_before = len(bm.verts)
            bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=5e-4)
            v_after = len(bm.verts)
            bm.to_mesh(mo.data)
            bm.free()
            mo.data.update()
            if v_after < v_before:
                print(f"[ingest_l3] Welded '{mo.name}': {v_before} -> {v_after} verts (UVs preserved per loop)")

    total_tris = count_tris(imported_meshes)
    plateau_weld_steps = (1.5e-3, 3.0e-3, 5.0e-3, 8.0e-3)
    plateau_idx = 0
    for dec_pass in range(10):
        if total_tris <= MAX_TRIS_SOFT:
            break
        ratio = max(0.04, min(0.95, (MAX_TRIS_SOFT * 0.90) / float(total_tris)))
        print(f"[ingest_l3] Decimating pass {dec_pass + 1}: {total_tris} tris -> target <= {MAX_TRIS_SOFT} (ratio={ratio:.3f})")
        for mo in imported_meshes:
            if "smear" in mo.name.lower():
                continue
            bpy.ops.object.select_all(action="DESELECT")
            mo.select_set(True)
            bpy.context.view_layer.objects.active = mo
            dec = mo.modifiers.new(name=f"L3_Decimate_{dec_pass}", type="DECIMATE")
            dec.decimate_type = "COLLAPSE"
            dec.ratio = ratio
            dec.use_collapse_triangulate = True
            bpy.ops.object.modifier_apply(modifier=dec.name)
        prev_tris = total_tris
        total_tris = count_tris(imported_meshes)
        if total_tris > MAX_TRIS_SOFT and total_tris >= prev_tris * 0.95:
            if plateau_idx < len(plateau_weld_steps):
                weld_dist = plateau_weld_steps[plateau_idx]
                plateau_idx += 1
                for mo in imported_meshes:
                    if "smear" in mo.name.lower():
                        continue
                    bm = bmesh.new()
                    bm.from_mesh(mo.data)
                    bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=weld_dist)
                    bmesh.ops.dissolve_degenerate(bm, dist=1e-5, edges=bm.edges[:])
                    bm.to_mesh(mo.data)
                    bm.free()
                    mo.data.update()
                total_tris = count_tris(imported_meshes)
                print(f"[ingest_l3] Plateau cleanup weld ({weld_dist*1000:.1f}mm) -> {total_tris} tris")
            else:
                break

    # 4b. Recalculate consistent outward normals & smooth shading on unrigged external meshes
    if primary_arm is None:
        for mo in imported_meshes:
            if "smear" in mo.name.lower():
                continue
            bpy.ops.object.select_all(action="DESELECT")
            mo.select_set(True)
            bpy.context.view_layer.objects.active = mo
            bpy.ops.object.mode_set(mode="EDIT")
            bpy.ops.mesh.select_all(action="SELECT")
            bpy.ops.mesh.normals_make_consistent(inside=False)
            bpy.ops.object.mode_set(mode="OBJECT")
            bpy.ops.object.shade_smooth()

    # 5. Rigging / Retargeting onto canonical 29-bone EXOSHELL armature
    height_scale = target_height / 1.82

    def fit_canonical_bones_to_mesh(body_meshes: list[Any]) -> list[tuple[str, Vector, Vector, str | None, bool]]:
        """Fit canonical 29-bone rest coordinates to the mesh's actual A-pose arms and leg stance."""
        fitted: dict[str, list[Any]] = {
            bname: [Vector(head) * height_scale, Vector(tail) * height_scale, parent_name, use_connect]
            for bname, head, tail, parent_name, use_connect in CANONICAL_BONES
        }
        verts: list[Vector] = []
        for mo in body_meshes:
            verts.extend(v.co.copy() for v in mo.data.vertices)
        if not verts:
            return [(k, v[0], v[1], v[2], v[3]) for k, v in fitted.items()]

        h = target_height

        def _arm_band_centroid(z_frac: float, side_sign: float, min_abs_y_frac: float) -> Vector | None:
            z_c = z_frac * h
            z_tol = 0.035 * h
            min_y = min_abs_y_frac * h
            pts = [v for v in verts if abs(v.z - z_c) <= z_tol and (v.y * side_sign) >= min_y]
            if len(pts) < 8:
                return None
            # Focus on the outer 55% of the arm cluster to avoid torso jacket edges
            pts.sort(key=lambda v: v.y * side_sign, reverse=True)
            outer = pts[: max(8, int(len(pts) * 0.55))]
            return sum(outer, Vector((0.0, 0.0, 0.0))) / float(len(outer))

        for side_sign, suf in ((1.0, "l"), (-1.0, "r")):
            sh = _arm_band_centroid(0.785, side_sign, 0.125)
            el = _arm_band_centroid(0.625, side_sign, 0.165)
            wr = _arm_band_centroid(0.495, side_sign, 0.195)
            hd = _arm_band_centroid(0.410, side_sign, 0.200)
            if sh is not None and el is not None and wr is not None:
                if hd is None:
                    hd = wr + (wr - el).normalized() * (0.11 * h)
                else:
                    hand_dir = hd - wr
                    if hand_dir.length < 0.05 * h or hand_dir.length > 0.16 * h:
                        hd = wr + (hand_dir.normalized() if hand_dir.length > 1e-4 else Vector((0.0, side_sign * 0.3, -1.0)).normalized()) * (0.11 * h)
                fitted[f"clavicle_{suf}"][1] = sh
                fitted[f"upper_arm_{suf}"][0] = sh
                fitted[f"upper_arm_{suf}"][1] = el
                fitted[f"forearm_{suf}"][0] = el
                fitted[f"forearm_{suf}"][1] = wr
                fitted[f"hand_{suf}"][0] = wr
                fitted[f"hand_{suf}"][1] = hd
                sock_dir = (hd - wr).normalized() if (hd - wr).length > 1e-4 else Vector((0.1, 0.0, 0.0))
                fitted[f"{suf}_hand_socket"][0] = hd
                fitted[f"{suf}_hand_socket"][1] = hd + sock_dir * (0.10 * height_scale)
                if suf == "r":
                    mid_fa = 0.5 * (el + wr)
                    fitted["siege_piston_r"][0] = mid_fa
                    fitted["siege_piston_r"][1] = mid_fa + Vector((0.12 * height_scale, 0.0, 0.0))
                print(
                    f"[ingest_l3] Fitted A-pose arm_{suf}: sh=({sh.x:+.2f},{sh.y:+.2f},{sh.z:.2f}) "
                    f"el=({el.x:+.2f},{el.y:+.2f},{el.z:.2f}) wr=({wr.x:+.2f},{wr.y:+.2f},{wr.z:.2f})"
                )

        # Fit lateral leg Y-centers to actual mesh stance width (filtering out outer hands)
        for side_sign, suf in ((1.0, "l"), (-1.0, "r")):
            def _leg_y(z_frac: float, max_y_frac: float) -> float | None:
                z_c = z_frac * h
                pts = [v for v in verts if abs(v.z - z_c) <= 0.04 * h and 0.025 * h <= (v.y * side_sign) <= max_y_frac * h]
                if len(pts) < 12:
                    return None
                return sum(v.y for v in pts) / float(len(pts))

            hip_y = _leg_y(0.47, 0.17)
            knee_y = _leg_y(0.27, 0.18)
            ankle_y = _leg_y(0.07, 0.20)
            if hip_y is not None and knee_y is not None and ankle_y is not None:
                fitted[f"thigh_{suf}"][0].y = hip_y
                fitted[f"thigh_{suf}"][1].y = knee_y
                fitted[f"shin_{suf}"][0].y = knee_y
                fitted[f"shin_{suf}"][1].y = ankle_y
                fitted[f"foot_{suf}"][0].y = ankle_y
                fitted[f"foot_{suf}"][1].y = ankle_y
                fitted[f"toe_{suf}"][0].y = ankle_y
                fitted[f"toe_{suf}"][1].y = ankle_y

        return [(k, v[0], v[1], v[2], v[3]) for k, v in fitted.items()]

    def build_canonical_armature(fitted_bones: list[tuple[str, Vector, Vector, str | None, bool]] | None = None) -> Any:
        arm_data = bpy.data.armatures.new(f"{slug_us.upper()}_L3_Rig")
        arm_obj = bpy.data.objects.new(f"{slug_us.upper()}_Armature", arm_data)
        col.objects.link(arm_obj)
        bpy.context.view_layer.objects.active = arm_obj
        bpy.ops.object.mode_set(mode="EDIT")
        eb = arm_data.edit_bones
        bone_defs = (
            fitted_bones
            if fitted_bones is not None
            else [(n, Vector(h) * height_scale, Vector(t) * height_scale, p, c) for n, h, t, p, c in CANONICAL_BONES]
        )
        for bname, head, tail, parent_name, use_connect in bone_defs:
            b = eb.new(bname)
            b.head = head
            b.tail = tail
            if parent_name is not None and parent_name in eb:
                b.parent = eb[parent_name]
                b.use_connect = use_connect
        bpy.ops.object.mode_set(mode="OBJECT")
        return arm_obj

    def ensure_required_bones_and_sockets(arm_obj: Any) -> None:
        bpy.ops.object.select_all(action="DESELECT")
        arm_obj.select_set(True)
        bpy.context.view_layer.objects.active = arm_obj
        bpy.ops.object.mode_set(mode="EDIT")
        eb = arm_obj.data.edit_bones
        for bname, head, tail, parent_name, use_connect in CANONICAL_BONES:
            if bname not in eb:
                b = eb.new(bname)
                b.head = Vector(head) * height_scale
                b.tail = Vector(tail) * height_scale
                if parent_name is not None and parent_name in eb:
                    b.parent = eb[parent_name]
                    b.use_connect = False
        bpy.ops.object.mode_set(mode="OBJECT")

    if primary_arm is None:
        # Unrigged external L3 mesh -> fit A-pose canonical 29-bone armature + automatic weights + smoothing
        print(f"[ingest_l3] Unrigged mesh detected; fitting A-pose canonical 29-bone EXOSHELL armature ({target_height:.2f}m)")
        body_meshes = [m for m in imported_meshes if "smear" not in m.name.lower()]
        fitted_bones = fit_canonical_bones_to_mesh(body_meshes)
        arm_obj = build_canonical_armature(fitted_bones)
        for mo in body_meshes:
            bpy.ops.object.select_all(action="DESELECT")
            mo.select_set(True)
            arm_obj.select_set(True)
            bpy.context.view_layer.objects.active = arm_obj
            try:
                bpy.ops.object.parent_set(type="ARMATURE_AUTO")
            except RuntimeError:
                mo.parent = arm_obj
                mod = mo.modifiers.new(name="Armature", type="ARMATURE")
                mod.object = arm_obj

            # Guarantee every vertex has clean weights (anatomically-aware 2-bone inverse-distance fallback)
            unweighted = [v for v in mo.data.vertices if len(v.groups) == 0]
            if unweighted:
                print(f"[ingest_l3] Applying anatomically-aware fallback weights for {len(unweighted)}/{len(mo.data.vertices)} verts on '{mo.name}'")
                deform_bones = [
                    b for b in arm_obj.data.bones
                    if "socket" not in b.name and "smear" not in b.name and b.name != "root_motion"
                ]
                vgroups = {
                    b.name: (mo.vertex_groups.get(b.name) or mo.vertex_groups.new(name=b.name))
                    for b in deform_bones
                }
                bone_segs = [(b.name, b.head_local.copy(), b.tail_local.copy()) for b in deform_bones]

                def _pt_seg_dist2(pt: Vector, a: Vector, b: Vector) -> float:
                    ab = b - a
                    l2 = ab.length_squared
                    if l2 < 1e-8:
                        return (pt - a).length_squared
                    t = max(0.0, min(1.0, (pt - a).dot(ab) / l2))
                    proj = a + ab * t
                    return (pt - proj).length_squared

                def _anat_dist2(pt: Vector, bname: str, a: Vector, b: Vector) -> float:
                    d2 = _pt_seg_dist2(pt, a, b)
                    if bname.endswith("_l") and pt.y < -0.02:
                        d2 += 0.25
                    elif bname.endswith("_r") and pt.y > 0.02:
                        d2 += 0.25
                    is_arm = ("arm" in bname or "hand" in bname or "piston" in bname)
                    is_leg = ("thigh" in bname or "shin" in bname or "foot" in bname or "toe" in bname)
                    if is_arm and abs(pt.y) < 0.14 * target_height and pt.z < 0.72 * target_height:
                        d2 += 0.18
                    if is_leg and abs(pt.y) > 0.21 * target_height and pt.z > 0.36 * target_height:
                        d2 += 0.18
                    return d2

                for v in unweighted:
                    dists = sorted(((_anat_dist2(v.co, bn, a, b), bn) for bn, a, b in bone_segs), key=lambda x: x[0])
                    d0, b0 = dists[0]
                    d1, b1 = dists[1]
                    w0 = 1.0 / (math.sqrt(d0) + 0.025)
                    w1 = 1.0 / (math.sqrt(d1) + 0.025)
                    s = w0 + w1
                    vgroups[b0].add([v.index], w0 / s, "REPLACE")
                    if w1 / s > 0.08:
                        vgroups[b1].add([v.index], w1 / s, "REPLACE")

            # Smooth vertex weights across joints & enforce glTF 4-bone influence limit
            bpy.ops.object.select_all(action="DESELECT")
            mo.select_set(True)
            bpy.context.view_layer.objects.active = mo
            if mo.vertex_groups:
                mo.vertex_groups.active_index = 0
                bpy.ops.object.mode_set(mode="WEIGHT_PAINT")
                bpy.ops.object.vertex_group_smooth(group_select_mode="ALL", factor=0.5, repeat=3, expand=0.0)
                bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)
                bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)
                bpy.ops.object.mode_set(mode="OBJECT")
    else:
        arm_obj = primary_arm
        if not is_exoshell_rig:
            # Retarget external skeleton (Mixamo / AccuRIG / Rigify) bone names & vertex groups
            print(f"[ingest_l3] External rig detected ({len(arm_obj.data.bones)} bones); retargeting to EXOSHELL contract")
            renamed_map: dict[str, str] = {}
            existing_targets: set[str] = set()
            for bone in list(arm_obj.data.bones):
                key = normalize_bone_key(bone.name)
                target = EXTERNAL_BONE_MAP.get(key)
                if target and target not in existing_targets:
                    old_name = bone.name
                    bone.name = target
                    renamed_map[old_name] = target
                    existing_targets.add(target)
            for mo in imported_meshes:
                for vg in mo.vertex_groups:
                    if vg.name in renamed_map:
                        vg.name = renamed_map[vg.name]
        ensure_required_bones_and_sockets(arm_obj)

    # 5b. Attach socket-parented hard-surface hero geometry (L3.5 -> L4 silhouette upgrade)
    def attach_fighter_hero_geometry() -> list[Any]:
        added: list[Any] = []
        bones = arm_obj.data.bones
        s = height_scale

        def _bone_dir_euler_deg(v_dir: Vector) -> tuple[float, float, float]:
            d = v_dir.normalized() if v_dir.length > 1e-5 else Vector((1.0, 0.0, 0.0))
            q = Vector((1.0, 0.0, 0.0)).rotation_difference(d)
            e = q.to_euler("XYZ")
            return (math.degrees(e.x), math.degrees(e.y), math.degrees(e.z))

        if slug == "vex-09" and "siege_piston_r" in bones:
            fa = bones.get("forearm_r")
            if fa is not None:
                p0, p1 = fa.head_local.copy(), fa.tail_local.copy()
                mid = 0.5 * (p0 + p1)
                axis = (p1 - p0)
                fa_len = max(axis.length, 0.22 * s)
            else:
                sp = bones["siege_piston_r"]
                mid = sp.head_local.copy()
                axis = Vector((0.20 * s, 0.0, -0.24 * s))
                fa_len = axis.length
            axis_n = axis.normalized()
            rot_deg = _bone_dir_euler_deg(axis_n)

            mat_coil = l25.make_pbr_material(
                "Mat_VEX09_HeroThermalCoil", "#FF3B00", metallic=0.22, roughness=0.20,
                emission_hex="#FF3B00", emission_strength=4.2,
            )
            mat_shroud = l25.make_pbr_material(
                "Mat_VEX09_HeroSmokedPolymer", "#161C24", metallic=0.10, roughness=0.14, alpha=0.42,
            )
            bm_coils = bmesh.new()
            for i in range(4):
                off = (i - 1.5) * (fa_len * 0.20)
                c = mid + axis_n * off
                l25.add_beveled_box(
                    bm_coils, (c.x, c.y, c.z), (0.026 * s, 0.135 * s, 0.135 * s),
                    rot_deg=rot_deg, bevel_width=0.005 * s, bevel_segments=1,
                )
            added.append(l25.build_part_object("VEX09_Hero_ThermalCoils", bm_coils, mat_coil, arm_obj, "siege_piston_r", col))

            bm_shroud = bmesh.new()
            l25.add_beveled_box(
                bm_shroud, (mid.x, mid.y, mid.z), (fa_len * 0.88, 0.185 * s, 0.185 * s),
                rot_deg=rot_deg, bevel_width=0.020 * s, bevel_segments=2,
            )
            added.append(l25.build_part_object("VEX09_Hero_SiegePolymerShroud", bm_shroud, mat_shroud, arm_obj, "siege_piston_r", col))

        elif slug == "null-0":
            mat_hilt = l25.make_pbr_material("Mat_NULL0_BladeHilt", "#141820", metallic=0.72, roughness=0.30)
            blade_specs = (
                ("L", "l_hand_socket", "forearm_l", "hand_l", "#00F0FF"),
                ("R", "r_hand_socket", "forearm_r", "hand_r", "#D4FF00"),
            )
            for side, sock_name, fa_name, hd_name, accent_hex in blade_specs:
                if sock_name not in bones:
                    continue
                sock = bones[sock_name]
                fa = bones.get(fa_name)
                hd = bones.get(hd_name)
                origin = sock.head_local.copy()
                if fa is not None and hd is not None:
                    bdir = (hd.tail_local - fa.head_local).normalized()
                else:
                    bdir = (sock.tail_local - sock.head_local).normalized()
                rot_deg = _bone_dir_euler_deg(bdir)

                mat_core = l25.make_pbr_material(
                    f"Mat_NULL0_BladeCore_{side}", accent_hex, metallic=0.15, roughness=0.18,
                    emission_hex=accent_hex, emission_strength=4.4,
                )
                mat_poly = l25.make_pbr_material(
                    f"Mat_NULL0_BladePolymer_{side}", accent_hex, metallic=0.08, roughness=0.12,
                    emission_hex=accent_hex, emission_strength=1.25, alpha=0.46,
                )

                bm_hilt = bmesh.new()
                hc = origin - bdir * (0.04 * s)
                l25.add_beveled_box(
                    bm_hilt, (hc.x, hc.y, hc.z), (0.11 * s, 0.068 * s, 0.052 * s),
                    rot_deg=rot_deg, bevel_width=0.008 * s, bevel_segments=1,
                )
                added.append(l25.build_part_object(f"NULL0_Hero_BladeHilt_{side}", bm_hilt, mat_hilt, arm_obj, sock_name, col))

                bm_core = bmesh.new()
                cc = origin + bdir * (0.20 * s)
                l25.add_beveled_box(
                    bm_core, (cc.x, cc.y, cc.z), (0.40 * s, 0.016 * s, 0.036 * s),
                    rot_deg=rot_deg, bevel_width=0.003 * s, bevel_segments=1, taper_top=(0.82, 0.65),
                )
                added.append(l25.build_part_object(f"NULL0_Hero_BladeCore_{side}", bm_core, mat_core, arm_obj, sock_name, col))

                bm_poly = bmesh.new()
                pc = origin + bdir * (0.24 * s)
                l25.add_beveled_box(
                    bm_poly, (pc.x, pc.y, pc.z), (0.48 * s, 0.022 * s, 0.082 * s),
                    rot_deg=rot_deg, bevel_width=0.005 * s, bevel_segments=1, taper_top=(0.76, 0.45),
                )
                added.append(l25.build_part_object(f"NULL0_Hero_BladePolymer_{side}", bm_poly, mat_poly, arm_obj, sock_name, col))

        elif slug == "kiln-4" and "chest" in bones:
            ch = bones["chest"]
            anchor = 0.5 * (ch.head_local + ch.tail_local)
            mat_stack = l25.make_pbr_material("Mat_KILN4_VentStack", "#1B2028", metallic=0.76, roughness=0.32)
            mat_slit = l25.make_pbr_material(
                "Mat_KILN4_VentSlit", "#FF3B00", metallic=0.18, roughness=0.20,
                emission_hex="#FF3B00", emission_strength=4.5,
            )
            bm_stacks = bmesh.new()
            bm_slits = bmesh.new()
            # Cross-manifold bridge + twin angular dorsal hydraulic vent stacks
            l25.add_beveled_box(
                bm_stacks, (anchor.x - 0.16 * s, anchor.y, anchor.z + 0.02 * s),
                (0.11 * s, 0.30 * s, 0.16 * s), rot_deg=(0.0, -14.0, 0.0),
                bevel_width=0.014 * s, bevel_segments=1,
            )
            for side_sign in (1.0, -1.0):
                sx = anchor.x - 0.21 * s
                sy = anchor.y + side_sign * 0.145 * s
                sz = anchor.z + 0.17 * s
                l25.add_beveled_box(
                    bm_stacks, (sx, sy, sz), (0.12 * s, 0.11 * s, 0.34 * s),
                    rot_deg=(side_sign * 10.0, -18.0, 0.0), bevel_width=0.012 * s, bevel_segments=1,
                    taper_top=(0.82, 0.85),
                )
                # Top exhaust louver cap
                l25.add_beveled_box(
                    bm_stacks, (sx - 0.04 * s, sy + side_sign * 0.02 * s, sz + 0.17 * s),
                    (0.14 * s, 0.12 * s, 0.045 * s), rot_deg=(side_sign * 10.0, -18.0, 0.0),
                    bevel_width=0.008 * s, bevel_segments=1,
                )
                # Glowing #FF3B00 thermal core slits along rear/side faces
                for k in range(3):
                    kz = sz - 0.06 * s + k * 0.075 * s
                    l25.add_beveled_box(
                        bm_slits, (sx - 0.052 * s, sy + side_sign * 0.018 * s, kz),
                        (0.032 * s, 0.088 * s, 0.026 * s), rot_deg=(side_sign * 10.0, -18.0, 0.0),
                        bevel_width=0.004 * s, bevel_segments=1,
                    )
            added.append(l25.build_part_object("KILN4_Hero_DorsalVentStacks", bm_stacks, mat_stack, arm_obj, "chest", col))
            added.append(l25.build_part_object("KILN4_Hero_ThermalCoreSlits", bm_slits, mat_slit, arm_obj, "chest", col))

        elif slug == "optic-kane":
            mat_ceramic = l25.make_pbr_material("Mat_OPTICKANE_DroneCeramic", "#F2F2F0", metallic=0.14, roughness=0.34)
            mat_obsidian = l25.make_pbr_material("Mat_OPTICKANE_VisorHousing", "#101318", metallic=0.55, roughness=0.28)
            mat_sensor = l25.make_pbr_material(
                "Mat_OPTICKANE_SensorOrange", "#FF3B00", metallic=0.15, roughness=0.18,
                emission_hex="#FF3B00", emission_strength=4.6,
            )
            if "head_socket" in bones:
                hs = bones["head_socket"].head_local.copy()
                bm_vf = bmesh.new()
                l25.add_beveled_box(
                    bm_vf, (hs.x - 0.02 * s, hs.y, hs.z + 0.015 * s),
                    (0.075 * s, 0.175 * s, 0.058 * s), bevel_width=0.008 * s, bevel_segments=1,
                )
                added.append(l25.build_part_object("OPTICKANE_Hero_VisorFrame", bm_vf, mat_obsidian, arm_obj, "head_socket", col))

                bm_sb = bmesh.new()
                l25.add_beveled_box(
                    bm_sb, (hs.x + 0.012 * s, hs.y, hs.z + 0.015 * s),
                    (0.028 * s, 0.155 * s, 0.024 * s), bevel_width=0.004 * s, bevel_segments=1,
                )
                added.append(l25.build_part_object("OPTICKANE_Hero_OpticalSensorBar", bm_sb, mat_sensor, arm_obj, "head_socket", col))

            # Twin hovering matte-white/orange geometric survey drone pods (chest + root_motion)
            drone_specs = (
                ("L", "chest", (bones["chest"].tail_local + Vector((-0.20 * s, 0.34 * s, 0.24 * s))) if "chest" in bones else Vector((-0.16 * s, 0.34 * s, 1.78 * s))),
                ("R", "root_motion", Vector((-0.34 * s, -0.36 * s, 1.56 * s))),
            )
            for side, parent_bone, pos in drone_specs:
                if parent_bone not in bones:
                    continue
                bm_body = bmesh.new()
                l25.add_beveled_box(
                    bm_body, (pos.x, pos.y, pos.z), (0.17 * s, 0.13 * s, 0.11 * s),
                    rot_deg=(0.0, 10.0, -12.0 if side == "L" else 12.0),
                    bevel_width=0.014 * s, bevel_segments=1, taper_top=(0.82, 0.82),
                )
                # Stabilizer winglets
                for wy in (-0.085 * s, 0.085 * s):
                    l25.add_beveled_box(
                        bm_body, (pos.x - 0.03 * s, pos.y + wy, pos.z + 0.01 * s),
                        (0.10 * s, 0.022 * s, 0.065 * s), bevel_width=0.004 * s, bevel_segments=1,
                    )
                added.append(l25.build_part_object(f"OPTICKANE_Hero_SurveyDroneBody_{side}", bm_body, mat_ceramic, arm_obj, parent_bone, col))

                bm_eye = bmesh.new()
                l25.add_beveled_box(
                    bm_eye, (pos.x + 0.082 * s, pos.y, pos.z), (0.026 * s, 0.072 * s, 0.036 * s),
                    bevel_width=0.005 * s, bevel_segments=1,
                )
                # Top orange beacon strip
                l25.add_beveled_box(
                    bm_eye, (pos.x, pos.y, pos.z + 0.058 * s), (0.095 * s, 0.026 * s, 0.018 * s),
                    bevel_width=0.003 * s, bevel_segments=1,
                )
                added.append(l25.build_part_object(f"OPTICKANE_Hero_SurveyDroneCore_{side}", bm_eye, mat_sensor, arm_obj, parent_bone, col))

        return added

    if not is_exoshell_rig:
        hero_parts = attach_fighter_hero_geometry()
        if hero_parts:
            imported_meshes.extend(hero_parts)
            print(f"[ingest_l3] Attached {len(hero_parts)} socket hero geometry parts for '{slug}' ({count_tris(hero_parts)} tris)")

    # 6. Ensure velocity smear meshes (`SmearMesh_5HP`, `SmearMesh_PistonUpper`) exist
    existing_names_lower = {o.name.lower() for o in bpy.context.scene.objects if o.type == "MESH"}
    if "smearmesh_5hp" not in existing_names_lower:
        mat_smear_orange = l25.make_pbr_material(
            "Mat_Smear_5HP", "#FF3B00", metallic=0.0, roughness=0.15,
            emission_hex="#FF3B00", emission_strength=4.2, alpha=0.78,
        )
        smear_5hp = l25.create_smear_arc_mesh(
            "SmearMesh_5HP",
            radius_inner=0.45 * height_scale,
            radius_outer=1.08 * height_scale,
            start_deg=-75.0,
            end_deg=48.0,
            plane="XY",
            center=(0.24 * height_scale, -0.20 * height_scale, 1.22 * height_scale),
            material=mat_smear_orange,
            armature_obj=arm_obj,
            bone_name="smear_5hp_bone",
            collection=col,
        )
        imported_meshes.append(smear_5hp)

    if "smearmesh_pistonupper" not in existing_names_lower:
        mat_smear_cyan = l25.make_pbr_material(
            "Mat_Smear_PistonUpper", "#00F0FF", metallic=0.0, roughness=0.15,
            emission_hex="#00F0FF", emission_strength=4.5, alpha=0.82,
        )
        smear_dp = l25.create_smear_arc_mesh(
            "SmearMesh_PistonUpper",
            radius_inner=0.52 * height_scale,
            radius_outer=1.32 * height_scale,
            start_deg=-42.0,
            end_deg=118.0,
            plane="XZ",
            center=(0.18 * height_scale, -0.22 * height_scale, 1.28 * height_scale),
            material=mat_smear_cyan,
            armature_obj=arm_obj,
            bone_name="smear_piston_upper_bone",
            collection=col,
        )
        imported_meshes.append(smear_dp)

    final_tris = count_tris([o for o in bpy.context.scene.objects if o.type == "MESH"])
    bone_count = len(arm_obj.data.bones)
    print(f"[ingest_l3] Normalized '{slug}': {final_tris} tris, {bone_count} bones, height={target_height:.2f}m")
    if final_tris > MAX_TRIS_HARD:
        print(f"[ingest_l3] FAIL: triangle budget exceeded ({final_tris} > {MAX_TRIS_HARD})", file=sys.stderr)
        return 1
    if bone_count > MAX_BONES_HARD:
        print(f"[ingest_l3] FAIL: bone budget exceeded ({bone_count} > {MAX_BONES_HARD})", file=sys.stderr)
        return 1

    # 7. Bake all stepped (CONSTANT interpolation) 60 FPS clips synced 1:1 to fighter.yaml
    archetype = l25.FIGHTER_ARCHETYPES.get(slug, "shoto")
    print(f"[ingest_l3] Baking {len(all_actions)} stepped 60 FPS clips using archetype='{archetype}'")
    anims_dir.mkdir(parents=True, exist_ok=True)
    showcase_baked: dict[str, tuple[Any, int]] = {}
    showcase_set = set(l25.SHOWCASE_CLIPS) | {
        "vector_rekka_1", "phase_drift", "synapse_shredder",
        "smelter_press", "vapor_lariat", "thermal_vent",
        "scanline_beam", "survey_trap", "vector_drop",
    }

    for act_name in all_actions:
        if act_name in moves:
            m = moves[act_name]
            startup = int(m["startup"])
            active = int(m["active"])
            recovery = int(m["recovery"])
            total_f = int(m["total"])
            cat = str(m["category"])
            hh = str(m["hit_height"])
        else:
            total_f = l25.UNIVERSAL_CLIP_FRAMES.get(act_name, 24)
            startup, active, recovery = 0, total_f, 0
            cat, hh = "UNIVERSAL", "NONE"

        kfs = l25.build_clip_keyframes(act_name, total_f, startup, active, cat, hh, archetype=archetype)
        act = l25.bake_action(arm_obj, act_name, total_f, kfs)

        l25.clear_nla_tracks(arm_obj)
        track = arm_obj.animation_data.nla_tracks.new()
        track.name = act_name
        track.strips.new(act_name, 0, act)
        arm_obj.animation_data.action = None

        scene.frame_start = 0
        scene.frame_end = total_f

        bpy.ops.object.select_all(action="DESELECT")
        arm_obj.select_set(True)
        bpy.context.view_layer.objects.active = arm_obj

        clip_path = anims_dir / f"{act_name}.glb"
        l25.export_glb(clip_path, export_animations=True, selected_only=True)
        l25.inject_glb_frame_sync_extras(clip_path, act_name, startup, active, recovery, total_f)

        if act_name in showcase_set or act_name in ("idle", "walk_forward", "crouch", "5_lp", "2_mk", "5_hp", "override_l3_flatline"):
            showcase_baked[act_name] = (act, total_f)
        else:
            bpy.data.actions.remove(act)

    # 8. Export master `<slug>_l3.glb` with embedded showcase NLA clips
    l25.clear_nla_tracks(arm_obj)
    arm_obj.animation_data.action = None
    max_showcase_f = 0
    for clip_name, (act, total_f) in showcase_baked.items():
        track = arm_obj.animation_data.nla_tracks.new()
        track.name = clip_name
        strip = track.strips.new(clip_name, 0, act)
        strip.name = clip_name
        max_showcase_f = max(max_showcase_f, total_f)

    l25.apply_pose_dict(arm_obj, l25.pose_neutral_guard(archetype=archetype))
    scene.frame_start = 0
    scene.frame_end = max(1, max_showcase_f)

    bpy.ops.object.select_all(action="SELECT")
    bpy.context.view_layer.objects.active = arm_obj
    l25.export_glb(out_rig_glb, export_animations=True, selected_only=False)

    print(
        f"[ingest_l3] EXPORTED: {out_rig_glb} ({out_rig_glb.stat().st_size // 1024} KB, "
        f"{final_tris} tris, {bone_count} bones, {len(all_actions)} clips baked at 60 FPS CONSTANT)"
    )
    return 0


# ===========================================================================
# OUTER PYTHON CLI DRIVER (spawns Blender headless + validates output gates)
# ===========================================================================
def run_smoke_test(blender_bin: str) -> int:
    """End-to-end CI verification of the L3 pipeline on `vex_09_l25.glb` in an isolated temp dir."""
    if str(SCRIPT_DIR) not in sys.path:
        sys.path.insert(0, str(SCRIPT_DIR))
    import verify_frame_sync as vfs  # noqa: E402
    import verify_manifest as vm  # noqa: E402

    src_glb = REPO_ROOT / "client" / "rendering" / "assets" / "fighters" / "vex-09" / "vex_09_l25.glb"
    if not src_glb.is_file():
        print(f"FAIL: smoke-test input missing: {src_glb}", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="exoshell_l3_smoke_") as tmp:
        tmp_root = Path(tmp)
        out_dir = tmp_root / "client" / "rendering" / "assets" / "fighters" / "vex-09"
        cmd = [
            blender_bin,
            "--background",
            "--factory-startup",
            "--python-exit-code",
            "1",
            "--python",
            str(Path(__file__).resolve()),
            "--",
            "--slug",
            "vex-09",
            "--input",
            str(src_glb),
            "--out-dir",
            str(out_dir),
            "--skip-manifest",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            print(f"FAIL: Blender L3 ingestion failed (rc={proc.returncode}):\n{proc.stdout}\n{proc.stderr}", file=sys.stderr)
            return 1

        out_rig = out_dir / "vex_09_l3.glb"
        if not out_rig.is_file():
            print(f"FAIL: expected L3 GLB not created: {out_rig}", file=sys.stderr)
            return 1

        audit = inspect_glb_contract(out_rig)
        if audit["triangles"] > MAX_TRIS_HARD:
            print(f"FAIL: triangle budget exceeded: {audit['triangles']} > {MAX_TRIS_HARD}", file=sys.stderr)
            return 1
        if audit["bones"] > MAX_BONES_HARD:
            print(f"FAIL: bone budget exceeded: {audit['bones']} > {MAX_BONES_HARD}", file=sys.stderr)
            return 1
        if audit["missing_sockets"]:
            print(f"FAIL: missing required sockets: {audit['missing_sockets']}", file=sys.stderr)
            return 1
        if not audit["has_smear_5hp"] or not audit["has_smear_piston_upper"]:
            print("FAIL: missing required velocity smear meshes (SmearMesh_5HP / SmearMesh_PistonUpper)", file=sys.stderr)
            return 1

        # Build & validate L3 manifest + 1:1 0-frame-drift verification in temp workspace
        tmp_fdir = tmp_root / "data" / "fighters" / "vex-09"
        tmp_fdir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / "data" / "fighters" / "vex-09" / "fighter.yaml", tmp_fdir / "fighter.yaml")
        tmp_manifest = tmp_fdir / "asset_manifest.json"
        update_fighter_manifest_l3(
            manifest_src=REPO_ROOT / "data" / "fighters" / "vex-09" / "asset_manifest.json",
            manifest_dst=tmp_manifest,
            slug="vex-09",
            rig_rel_path="client/rendering/assets/fighters/vex-09/vex_09_l3.glb",
            anims_rel_dir="client/rendering/assets/fighters/vex-09/anims",
        )

        schema = json.loads((REPO_ROOT / "contracts" / "schemas" / "asset_manifest.json").read_text(encoding="utf-8"))
        manifest_errs = vm.verify_manifest(tmp_manifest, schema)
        if manifest_errs:
            for e in manifest_errs:
                print(f"FAIL: {e}", file=sys.stderr)
            return 1

        sync_summary, sync_errs = vfs.verify_fighter_frame_sync(tmp_fdir, asset_root=tmp_root)
        if sync_errs:
            for e in sync_errs:
                print(f"FAIL: {e}", file=sys.stderr)
            return 1

        print(
            f"PASS: ingest_l3_fighter.py --smoke-test | "
            f"tris={audit['triangles']}/{MAX_TRIS_HARD}, bones={audit['bones']}/{MAX_BONES_HARD}, "
            f"sockets=4/4, smears=2/2, moves={sync_summary['moves_checked']} "
            f"(on_disk_clips={sync_summary['clips_verified_on_disk']}, 0f drift), "
            f"manifest=L3_AAA_RIG (fallback=L0_GREYBOX)"
        )
        return 0


def parse_cli_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="EXOSHELL Blender CLI L3 Mesh Ingestion & Retargeting Pipeline")
    parser.add_argument("--slug", type=str, choices=sorted(FIGHTER_TARGET_HEIGHTS.keys()), default="vex-09")
    parser.add_argument("--input", type=str, default=None, help="Path to raw external L3 .glb mesh")
    parser.add_argument("--out-dir", type=str, default=None, help="Override output directory for exported GLBs")
    parser.add_argument("--target-height", type=float, default=None, help="Override normalized character height (m)")
    parser.add_argument("--rotate-z", type=float, default=0.0, help="Explicit Z-rotation in degrees before applying transforms")
    parser.add_argument("--blender", type=str, default=None, help="Explicit Blender binary path")
    parser.add_argument("--skip-manifest", action="store_true", help="Do not modify data/fighters/<slug>/asset_manifest.json")
    parser.add_argument("--smoke-test", action="store_true", help="Run end-to-end CI smoke test on vex_09_l25.glb")
    return parser.parse_args(argv)


def main() -> int:
    # Detect whether we are running inside Blender's embedded Python
    inside_blender = False
    try:
        import bpy  # type: ignore  # noqa: F401
        inside_blender = True
    except ImportError:
        inside_blender = False

    if inside_blender:
        argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
        args = parse_cli_args(argv)
        return run_in_blender(args)

    args = parse_cli_args(sys.argv[1:])
    blender_bin = resolve_blender_binary(args.blender)
    if not blender_bin:
        print("FAIL: Blender binary not found (install /Applications/Blender.app or set BLENDER_BIN)", file=sys.stderr)
        return 1

    if args.smoke_test:
        return run_smoke_test(blender_bin)

    if not args.input:
        print("FAIL: --input <raw.glb> is required (or pass --smoke-test)", file=sys.stderr)
        return 1

    out_dir = Path(args.out_dir).resolve() if args.out_dir else (REPO_ROOT / "client" / "rendering" / "assets" / "fighters" / args.slug)
    cmd = [
        blender_bin,
        "--background",
        "--factory-startup",
        "--python-exit-code",
        "1",
        "--python",
        str(Path(__file__).resolve()),
        "--",
        "--slug",
        args.slug,
        "--input",
        str(Path(args.input).resolve()),
        "--out-dir",
        str(out_dir),
        "--rotate-z",
        str(args.rotate_z),
    ]
    if args.target_height is not None:
        cmd.extend(["--target-height", str(args.target_height)])

    proc = subprocess.run(cmd)
    if proc.returncode != 0:
        return proc.returncode

    slug_us = args.slug.replace("-", "_")
    out_rig = out_dir / f"{slug_us}_l3.glb"
    audit = inspect_glb_contract(out_rig)
    print(
        f"[ingest_l3] AUDIT: tris={audit['triangles']}/{MAX_TRIS_HARD}, "
        f"bones={audit['bones']}/{MAX_BONES_HARD}, missing_sockets={audit['missing_sockets']}, "
        f"mr_tex={audit['has_metallic_roughness_tex']}, emissive_tex={audit['has_emissive_tex']}"
    )
    if audit["triangles"] > MAX_TRIS_HARD or audit["bones"] > MAX_BONES_HARD or audit["missing_sockets"]:
        return 1

    if not args.skip_manifest:
        manifest_path = REPO_ROOT / "data" / "fighters" / args.slug / "asset_manifest.json"
        rel_rig = str(out_rig.relative_to(REPO_ROOT))
        rel_anims = str((out_dir / "anims").relative_to(REPO_ROOT))
        update_fighter_manifest_l3(manifest_path, manifest_path, args.slug, rel_rig, rel_anims)
        print(f"[ingest_l3] UPDATED: {manifest_path.relative_to(REPO_ROOT)} -> tier=L3_AAA_RIG (fallback=L0_GREYBOX)")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
