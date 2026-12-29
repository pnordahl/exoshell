#!/usr/bin/env python3
"""
EXOSHELL — VEX-09 L2.5 Stylized Hard-Surface Articulated Rig & Stepped Clip Builder (WS8 / Track C)

Invoked via Blender 3.4+ CLI in headless background mode:
  /Applications/Blender.app/Contents/MacOS/Blender --background --factory-startup \
    --python tools/art-pipeline/build_vex09_l25_rig.py

Outputs:
  - `client/rendering/assets/fighters/vex-09/vex_09_l25.glb`
      Stylized L2.5 hard-surface articulated glTF 2.0 hero rig with:
        * Matte-obsidian techwear jacket (#0A0B0D, roughness 0.72)
        * Ceramic bone-white composite shoulder/chest/knee plates (#F2F2F0, roughness 0.35)
        * Procedural packed 1024x1024 stencil texture: signal-orange (#FF3B00) 45-deg hazard
          chevrons & crisp "09" Swiss stencil markings
        * Oversized right siege arm (1.25x combat proportion) with brushed titanium frame +
          translucent smoked-polymer forearm shell revealing glowing #FF3B00 thermal coils
        * 1.15x-1.25x combat-exaggerated forearms, gauntlets, and combat boots
        * Required sockets: head_socket, l_hand_socket, r_hand_socket, root_motion
        * <= 45,000 tris, <= 96 bones
        * Attached low-poly velocity smear meshes for `5_hp` and `piston_upper`
        * Embedded stepped 60 FPS NLA clips for all 10 signature showcase states
  - `client/rendering/assets/fighters/vex-09/anims/<action>.glb`
      Individual stepped 60 FPS glTF 2.0 clips synced 1:1 to `data/fighters/vex-09/fighter.yaml`
      (0-frame drift verified by `tools/art-pipeline/verify_frame_sync.py --all`).
"""

from __future__ import annotations

import json
import math
import os
import re
import struct
import sys
from pathlib import Path

import bpy
import bmesh
from mathutils import Euler, Matrix, Vector

REPO_ROOT = Path(__file__).resolve().parents[2]
FIGHTER_YAML = REPO_ROOT / "data" / "fighters" / "vex-09" / "fighter.yaml"
MANIFEST_JSON = REPO_ROOT / "data" / "fighters" / "vex-09" / "asset_manifest.json"
OUT_DIR = REPO_ROOT / "client" / "rendering" / "assets" / "fighters" / "vex-09"
ANIMS_DIR = OUT_DIR / "anims"
RIG_GLB_PATH = OUT_DIR / "vex_09_l25.glb"

FPS = 60

# Showcase 10 signature actions explicitly requested by Phase 3A Track C
SHOWCASE_CLIPS = [
    "idle",
    "walk_forward",
    "crouch",
    "5_lp",
    "2_mk",
    "5_hp",
    "arc_bolt",
    "piston_upper",
    "rail_slide",
    "override_l3_flatline",
]

UNIVERSAL_CLIP_FRAMES = {
    "idle": 36,
    "walk_forward": 24,
    "walk_back": 24,
    "crouch": 18,
    "jump_neutral": 44,
    "jump_forward": 44,
    "jump_back": 44,
    "block_high": 16,
    "block_low": 16,
    "hitstun": 18,
    "knockdown": 32,
    "system_lockout": 82,
}


def parse_vex09_move_frames(yaml_path: Path) -> dict[str, dict[str, int | str]]:
    """Lightweight stdlib parser extracting move frame counts & categories from fighter.yaml."""
    moves: dict[str, dict[str, int | str]] = {}
    cur_id: str | None = None
    for raw in yaml_path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line.startswith("- move_id:"):
            cur_id = line.split(":", 1)[1].strip().strip('"')
            moves[cur_id] = {
                "startup": 4,
                "active": 3,
                "recovery": 7,
                "total": 14,
                "category": "NORMAL",
                "hit_height": "MID",
            }
        elif cur_id is not None:
            for key, dest in (
                ("startup_frames:", "startup"),
                ("active_frames:", "active"),
                ("recovery_frames:", "recovery"),
                ("total_frames:", "total"),
            ):
                if line.startswith(key):
                    moves[cur_id][dest] = int(line.split(":", 1)[1].strip())
            if line.startswith("category:"):
                moves[cur_id]["category"] = line.split(":", 1)[1].strip().strip('"')
            elif line.startswith("hit_height:"):
                moves[cur_id]["hit_height"] = line.split(":", 1)[1].strip().strip('"')
    return moves


def srgb_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def hex_rgba(hex_str: str, alpha: float = 1.0) -> tuple[float, float, float, float]:
    h = hex_str.lstrip("#")
    r = srgb_to_linear(int(h[0:2], 16) / 255.0)
    g = srgb_to_linear(int(h[2:4], 16) / 255.0)
    b = srgb_to_linear(int(h[4:6], 16) / 255.0)
    return (r, g, b, alpha)


def create_stencil_texture_image() -> bpy.types.Image:
    """Generate a crisp 1024x1024 Swiss-grid ceramic + signal-orange 45-deg hazard chevron & '09' stencil."""
    size = 1024
    img = bpy.data.images.new("VEX09_Stencil_Albedo", width=size, height=size, alpha=True)

    # Base ceramic bone-white (#F2F2F0) in sRGB values (Blender image pixels are float sRGB/linear)
    bg_r, bg_g, bg_b = 0.949, 0.949, 0.941
    org_r, org_g, org_b = 1.0, 0.231, 0.0
    obs_r, obs_g, obs_b = 0.04, 0.043, 0.051
    slate_r, slate_g, slate_b = 0.16, 0.19, 0.23

    pixels = [bg_r, bg_g, bg_b, 1.0] * (size * size)

    def set_rect(x0: int, y0: int, x1: int, y1: int, r: float, g: float, b: float) -> None:
        xa, xb = max(0, x0), min(size, x1)
        ya, yb = max(0, y0), min(size, y1)
        for y in range(ya, yb):
            row = y * size * 4
            for x in range(xa, xb):
                idx = row + x * 4
                pixels[idx] = r
                pixels[idx + 1] = g
                pixels[idx + 2] = b
                pixels[idx + 3] = 1.0

    # Top half (y: 512..1024): Ceramic bone-white armor zone with 45-deg signal-orange hazard chevrons & '09' stencil
    # Bottom half (y: 0..512): Matte-obsidian jacket back zone with bold twin signal-orange V-chevrons
    set_rect(0, 0, size, 512, obs_r, obs_g, obs_b)

    # 45-degree signal-orange hazard chevron band along y = 840..980
    for y in range(840, 980):
        row = y * size * 4
        for x in range(size):
            # 45-degree diagonal stripe pattern
            stripe = ((x + y) // 48) % 2
            if stripe == 0:
                idx = row + x * 4
                pixels[idx] = org_r
                pixels[idx + 1] = org_g
                pixels[idx + 2] = org_b

    # Crisp dark technical border lines & Swiss micro-grid rules
    set_rect(0, 832, size, 840, obs_r, obs_g, obs_b)
    set_rect(0, 980, size, 990, obs_r, obs_g, obs_b)
    set_rect(0, 512, size, 524, slate_r, slate_g, slate_b)

    # Draw crisp geometric Swiss "09" stencil in upper ceramic quadrant (x: 100..660, y: 560..790)
    # Digit '0' (blocky grotesque chamfered rectangle with inner cutout)
    set_rect(120, 575, 340, 795, obs_r, obs_g, obs_b)
    set_rect(175, 625, 285, 745, bg_r, bg_g, bg_b)
    # Diagonal stencil slash inside '0'
    for y in range(620, 750):
        dx = int((y - 620) * 0.7)
        set_rect(180 + dx, y, 206 + dx, y + 1, obs_r, obs_g, obs_b)

    # Digit '9' in bold signal-orange (#FF3B00)
    set_rect(390, 575, 610, 795, org_r, org_g, org_b)
    set_rect(445, 685, 555, 745, bg_r, bg_g, bg_b)  # top loop hole
    set_rect(390, 625, 555, 650, bg_r, bg_g, bg_b)  # lower-left cutout
    set_rect(390, 575, 555, 625, bg_r, bg_g, bg_b)  # bottom-left open
    set_rect(410, 575, 610, 625, org_r, org_g, org_b)  # bottom bar of '9'

    # Swiss barcode decal block on right side of ceramic zone (x: 700..960, y: 580..780)
    bar_x = 700
    widths = (16, 8, 24, 6, 12, 18, 8, 26, 10, 14, 6, 22)
    for bi, bw in enumerate(widths):
        if bi % 2 == 0:
            set_rect(bar_x, 600, bar_x + bw, 770, obs_r, obs_g, obs_b)
        bar_x += bw + 6
    set_rect(700, 575, 950, 590, org_r, org_g, org_b)

    # Bottom obsidian jacket zone (y: 0..512): Twin bold downward signal-orange V-chevrons (like keyframe jacket back!)
    for cy in (190, 320):
        for y in range(cy - 55, cy + 55):
            row = y * size * 4
            for x in range(280, 744):
                dx = abs(x - 512)
                # V-shape downward chevron band
                v_y = cy - (230 - dx) * 0.45
                if abs(y - v_y) < 26.0 and dx < 210:
                    idx = row + x * 4
                    pixels[idx] = org_r
                    pixels[idx + 1] = org_g
                    pixels[idx + 2] = org_b

    # Subtle obsidian tech-panel seam lines in lower half
    for sx in (180, 844):
        set_rect(sx, 0, sx + 8, 512, slate_r, slate_g, slate_b)

    img.pixels.foreach_set(pixels)
    img.pack()
    return img


def make_pbr_material(
    name: str,
    base_hex: str,
    metallic: float,
    roughness: float,
    emission_hex: str | None = None,
    emission_strength: float = 0.0,
    alpha: float = 1.0,
    texture_img: bpy.types.Image | None = None,
) -> bpy.types.Material:
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    assert bsdf is not None

    bsdf.inputs["Base Color"].default_value = hex_rgba(base_hex, 1.0)
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness

    if texture_img is not None:
        tex_node = nt.nodes.new("ShaderNodeTexImage")
        tex_node.image = texture_img
        nt.links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])

    if emission_hex is not None and emission_strength > 0.0:
        bsdf.inputs["Emission"].default_value = hex_rgba(emission_hex, 1.0)
        bsdf.inputs["Emission Strength"].default_value = emission_strength

    if alpha < 0.999:
        bsdf.inputs["Alpha"].default_value = alpha
        mat.blend_method = "BLEND"
        mat.shadow_method = "NONE"

    return mat


def add_beveled_box(
    bm: bmesh.types.BMesh,
    center: tuple[float, float, float],
    size: tuple[float, float, float],
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
    bevel_width: float = 0.012,
    bevel_segments: int = 2,
    taper_top: tuple[float, float] = (1.0, 1.0),
    uv_bounds: tuple[float, float, float, float] = (0.05, 0.55, 0.45, 0.95),
) -> list[bmesh.types.BMVert]:
    """Create a hard-surface tapered & beveled panel box with clean box-projected UVs."""
    temp = bmesh.new()
    bmesh.ops.create_cube(temp, size=1.0)
    sx, sy, sz = size
    for v in temp.verts:
        v.co.x *= sx
        v.co.y *= sy
        v.co.z *= sz
        if v.co.z > 0.0:
            v.co.x *= taper_top[0]
            v.co.y *= taper_top[1]

    if bevel_width > 0.0:
        max_b = min(sx, sy, sz) * 0.24
        bw = min(bevel_width, max_b)
        bmesh.ops.bevel(
            temp,
            geom=list(temp.edges),
            offset=bw,
            segments=bevel_segments,
            affect="EDGES",
            clamp_overlap=True,
        )

    rot_m = Euler([math.radians(a) for a in rot_deg], "XYZ").to_matrix().to_4x4()
    trans_m = Matrix.Translation(Vector(center))
    xform = trans_m @ rot_m

    u0, v0, u1, v1 = uv_bounds
    uv_layer = bm.loops.layers.uv.verify()
    vert_map: dict[int, bmesh.types.BMVert] = {}
    new_verts: list[bmesh.types.BMVert] = []
    for tv in temp.verts:
        nv = bm.verts.new(xform @ tv.co)
        vert_map[tv.index] = nv
        new_verts.append(nv)

    for tf in temp.faces:
        try:
            nf = bm.faces.new([vert_map[tv.index] for tv in tf.verts])
        except ValueError:
            continue
        nf.smooth = False
        # Clean planar UV mapping inside the requested atlas sub-rectangle
        nrm = tf.normal
        ax = abs(nrm.x)
        ay = abs(nrm.y)
        az = abs(nrm.z)
        for loop, tv in zip(nf.loops, tf.verts):
            if ax >= ay and ax >= az:
                lu = (tv.co.y / max(sy, 1e-4)) + 0.5
                lv = (tv.co.z / max(sz, 1e-4)) + 0.5
            elif ay >= ax and ay >= az:
                lu = (tv.co.x / max(sx, 1e-4)) + 0.5
                lv = (tv.co.z / max(sz, 1e-4)) + 0.5
            else:
                lu = (tv.co.x / max(sx, 1e-4)) + 0.5
                lv = (tv.co.y / max(sy, 1e-4)) + 0.5
            lu = max(0.0, min(1.0, lu))
            lv = max(0.0, min(1.0, lv))
            loop[uv_layer].uv = (u0 + (u1 - u0) * lu, v0 + (v1 - v0) * lv)

    temp.free()
    return new_verts


def add_cylinder_part(
    bm: bmesh.types.BMesh,
    center: tuple[float, float, float],
    radius1: float,
    radius2: float,
    depth: float,
    segments: int = 18,
    rot_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
    smooth: bool = True,
) -> list[bmesh.types.BMVert]:
    temp = bmesh.new()
    bmesh.ops.create_cone(
        temp,
        cap_ends=True,
        cap_tris=False,
        segments=segments,
        radius1=radius1,
        radius2=radius2,
        depth=depth,
    )
    rot_m = Euler([math.radians(a) for a in rot_deg], "XYZ").to_matrix().to_4x4()
    xform = Matrix.Translation(Vector(center)) @ rot_m
    uv_layer = bm.loops.layers.uv.verify()
    vert_map: dict[int, bmesh.types.BMVert] = {}
    new_verts: list[bmesh.types.BMVert] = []
    for tv in temp.verts:
        nv = bm.verts.new(xform @ tv.co)
        vert_map[tv.index] = nv
        new_verts.append(nv)
    for tf in temp.faces:
        try:
            nf = bm.faces.new([vert_map[tv.index] for tv in tf.verts])
        except ValueError:
            continue
        nf.smooth = smooth
        for loop, tv in zip(nf.loops, tf.verts):
            ang = math.atan2(tv.co.y, tv.co.x) / (2.0 * math.pi) + 0.5
            lv = (tv.co.z / max(depth, 1e-4)) + 0.5
            loop[uv_layer].uv = (ang, max(0.0, min(1.0, lv)))
    temp.free()
    return new_verts


def build_part_object(
    name: str,
    bm: bmesh.types.BMesh,
    material: bpy.types.Material,
    armature_obj: bpy.types.Object,
    bone_name: str,
    collection: bpy.types.Collection,
) -> bpy.types.Object:
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh)
    bm.free()
    mesh.materials.append(material)

    obj = bpy.data.objects.new(name, mesh)
    collection.objects.link(obj)
    obj.parent = armature_obj

    # Rigidly skin all vertices of this hard-surface armor/chassis sub-assembly to its bone
    vg = obj.vertex_groups.new(name=bone_name)
    vg.add(list(range(len(mesh.vertices))), 1.0, "REPLACE")

    mod = obj.modifiers.new(name="Armature", type="ARMATURE")
    mod.object = armature_obj
    return obj


def create_smear_arc_mesh(
    name: str,
    radius_inner: float,
    radius_outer: float,
    start_deg: float,
    end_deg: float,
    plane: str,
    center: tuple[float, float, float],
    material: bpy.types.Material,
    armature_obj: bpy.types.Object,
    bone_name: str,
    collection: bpy.types.Collection,
) -> bpy.types.Object:
    """Create a low-poly geometric velocity smear fin for single-frame/active attack swings."""
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.verify()
    steps = 16
    cx, cy, cz = center
    ring_inner = []
    ring_outer = []
    for i in range(steps + 1):
        u = i / float(steps)
        ang = math.radians(start_deg + (end_deg - start_deg) * u)
        # Taper thickness at trailing tail and leading edge
        taper = math.sin(math.pi * u) ** 0.65
        r_in = radius_inner + (radius_outer - radius_inner) * (1.0 - taper) * 0.45
        r_out = radius_outer
        thickness = 0.025 * taper

        if plane == "XZ":  # Rising vertical crescent arc (Piston Upper)
            pi = Vector((cx + math.cos(ang) * r_in, cy, cz + math.sin(ang) * r_in))
            po = Vector((cx + math.cos(ang) * r_out, cy, cz + math.sin(ang) * r_out))
            offset = Vector((0.0, thickness, 0.0))
        else:  # Horizontal sweeping haymaker fin (5HP)
            pi = Vector((cx + math.cos(ang) * r_in, cy + math.sin(ang) * r_in, cz))
            po = Vector((cx + math.cos(ang) * r_out, cy + math.sin(ang) * r_out, cz))
            offset = Vector((0.0, 0.0, thickness))

        ring_inner.append((bm.verts.new(pi + offset), bm.verts.new(pi - offset), u))
        ring_outer.append((bm.verts.new(po + offset * 0.3), bm.verts.new(po - offset * 0.3), u))

    for i in range(steps):
        i0a, i0b, u0 = ring_inner[i]
        i1a, i1b, u1 = ring_inner[i + 1]
        o0a, o0b, _ = ring_outer[i]
        o1a, o1b, _ = ring_outer[i + 1]
        for quad in (
            (i0a, o0a, o1a, i1a),
            (o0b, i0b, i1b, o1b),
            (o0a, o0b, o1b, o1a),
        ):
            try:
                f = bm.faces.new(quad)
                f.smooth = True
                for loop, uv in zip(f.loops, ((u0, 0.0), (u0, 1.0), (u1, 1.0), (u1, 0.0))):
                    loop[uv_layer].uv = uv
            except ValueError:
                pass

    return build_part_object(name, bm, material, armature_obj, bone_name, collection)


def build_vex09_armature(collection: bpy.types.Collection) -> bpy.types.Object:
    """Create the standardized combat skeleton with all 4 required sockets (<= 96 bones)."""
    arm_data = bpy.data.armatures.new("VEX09_Rig")
    arm_obj = bpy.data.objects.new("VEX09_Armature", arm_data)
    collection.objects.link(arm_obj)

    bpy.context.view_layer.objects.active = arm_obj
    bpy.ops.object.mode_set(mode="EDIT")
    eb = arm_data.edit_bones

    def add_bone(
        name: str,
        head: tuple[float, float, float],
        tail: tuple[float, float, float],
        parent_name: str | None = None,
        use_connect: bool = False,
    ) -> bpy.types.EditBone:
        b = eb.new(name)
        b.head = Vector(head)
        b.tail = Vector(tail)
        if parent_name is not None:
            b.parent = eb[parent_name]
            b.use_connect = use_connect
        return b

    # Coordinate convention (Blender -> glTF Y-up -> Godot):
    # +X = Combat Forward | +Z = Up (0..1.84m) | -Y = Right (Camera side) | +Y = Left (Far side)
    add_bone("root_motion", (0.0, 0.0, 0.0), (0.0, 0.0, 0.25))
    add_bone("pelvis", (0.0, 0.0, 0.94), (0.0, 0.0, 1.06), "root_motion")
    add_bone("spine_01", (0.0, 0.0, 1.06), (0.02, 0.0, 1.24), "pelvis", True)
    add_bone("spine_02", (0.02, 0.0, 1.24), (0.03, 0.0, 1.44), "spine_01", True)
    add_bone("chest", (0.03, 0.0, 1.44), (0.04, 0.0, 1.54), "spine_02", True)
    add_bone("neck", (0.04, 0.0, 1.54), (0.05, 0.0, 1.62), "chest", True)
    add_bone("head", (0.05, 0.0, 1.62), (0.06, 0.0, 1.84), "neck", True)
    add_bone("head_socket", (0.14, 0.0, 1.72), (0.24, 0.0, 1.72), "head")

    # Left Arm (+Y = far side)
    add_bone("clavicle_l", (0.02, 0.06, 1.48), (0.0, 0.23, 1.46), "chest")
    add_bone("upper_arm_l", (0.0, 0.23, 1.46), (0.04, 0.26, 1.16), "clavicle_l", True)
    add_bone("forearm_l", (0.04, 0.26, 1.16), (0.16, 0.24, 0.92), "upper_arm_l", True)
    add_bone("hand_l", (0.16, 0.24, 0.92), (0.25, 0.22, 0.86), "forearm_l", True)
    add_bone("l_hand_socket", (0.25, 0.22, 0.86), (0.35, 0.22, 0.86), "hand_l")

    # Right Arm (-Y = camera-facing oversized Siege Arm!)
    add_bone("clavicle_r", (0.02, -0.06, 1.48), (0.0, -0.25, 1.46), "chest")
    add_bone("upper_arm_r", (0.0, -0.25, 1.46), (0.04, -0.30, 1.14), "clavicle_r", True)
    add_bone("forearm_r", (0.04, -0.30, 1.14), (0.24, -0.28, 0.88), "upper_arm_r", True)
    add_bone("siege_piston_r", (0.14, -0.29, 1.01), (0.26, -0.29, 1.01), "forearm_r")
    add_bone("hand_r", (0.24, -0.28, 0.88), (0.38, -0.26, 0.84), "forearm_r", True)
    add_bone("r_hand_socket", (0.38, -0.26, 0.84), (0.50, -0.26, 0.84), "hand_r")

    # Left Leg (+Y)
    add_bone("thigh_l", (0.0, 0.13, 0.92), (0.06, 0.14, 0.50), "pelvis")
    add_bone("shin_l", (0.06, 0.14, 0.50), (0.0, 0.14, 0.12), "thigh_l", True)
    add_bone("foot_l", (0.0, 0.14, 0.12), (0.16, 0.14, 0.04), "shin_l", True)
    add_bone("toe_l", (0.16, 0.14, 0.04), (0.26, 0.14, 0.04), "foot_l", True)

    # Right Leg (-Y)
    add_bone("thigh_r", (0.0, -0.13, 0.92), (-0.04, -0.14, 0.50), "pelvis")
    add_bone("shin_r", (-0.04, -0.14, 0.50), (-0.08, -0.14, 0.12), "thigh_r", True)
    add_bone("foot_r", (-0.08, -0.14, 0.12), (0.08, -0.14, 0.04), "shin_r", True)
    add_bone("toe_r", (0.08, -0.14, 0.04), (0.18, -0.14, 0.04), "foot_r", True)

    # Smear mesh anchor bones (scaled 0.0001 when hidden, 1.0 on active strike frames)
    add_bone("smear_5hp_bone", (0.35, -0.22, 1.24), (0.55, -0.22, 1.24), "chest")
    add_bone("smear_piston_upper_bone", (0.28, -0.24, 1.15), (0.28, -0.24, 1.45), "root_motion")

    bpy.ops.object.mode_set(mode="OBJECT")
    return arm_obj


def build_vex09_geometry(arm_obj: bpy.types.Object, collection: bpy.types.Collection) -> list[bpy.types.Object]:
    """Construct stylized L2.5 hard-surface mesh assemblies matching Graphic Redline specs."""
    stencil_img = create_stencil_texture_image()

    # Approved Graphic Redline PBR materials (zero steampunk, zero gothic)
    mat_obsidian_jacket = make_pbr_material("Mat_ObsidianTechwear", "#0A0B0D", metallic=0.12, roughness=0.72, texture_img=stencil_img)
    mat_obsidian_pants = make_pbr_material("Mat_ObsidianCargo", "#12151B", metallic=0.08, roughness=0.76)
    mat_ceramic_stencil = make_pbr_material("Mat_CeramicComposite_Stencil", "#F2F2F0", metallic=0.14, roughness=0.35, texture_img=stencil_img)
    mat_ceramic_plain = make_pbr_material("Mat_CeramicComposite", "#F2F2F0", metallic=0.14, roughness=0.35)
    mat_titanium = make_pbr_material("Mat_BrushedTitanium", "#7A8492", metallic=0.86, roughness=0.28)
    mat_smoked_polymer = make_pbr_material("Mat_SmokedPolymerShell", "#1A2029", metallic=0.10, roughness=0.14, alpha=0.42)
    mat_thermal_coil = make_pbr_material("Mat_ThermalCoil_Orange", "#FF3B00", metallic=0.20, roughness=0.22, emission_hex="#FF3B00", emission_strength=3.8)
    mat_signal_orange = make_pbr_material("Mat_SignalOrange_Trim", "#FF3B00", metallic=0.18, roughness=0.38, emission_hex="#FF3B00", emission_strength=0.45)
    mat_skin = make_pbr_material("Mat_PilotSkin", "#D4A182", metallic=0.0, roughness=0.58)
    mat_hair = make_pbr_material("Mat_DarkHair", "#181B22", metallic=0.05, roughness=0.62)
    mat_smear_orange = make_pbr_material("Mat_Smear_5HP", "#FF3B00", metallic=0.0, roughness=0.15, emission_hex="#FF3B00", emission_strength=4.2, alpha=0.78)
    mat_smear_cyan = make_pbr_material("Mat_Smear_PistonUpper", "#00F0FF", metallic=0.0, roughness=0.15, emission_hex="#00F0FF", emission_strength=4.5, alpha=0.82)

    parts: list[bpy.types.Object] = []

    # 1. TORSO & MATTE-OBSIDIAN TECHWEAR JACKET (spine_01 / spine_02 / chest)
    bm = bmesh.new()
    # Lower abdomen / inner vest under jacket
    add_beveled_box(bm, (0.01, 0.0, 1.10), (0.22, 0.30, 0.22), bevel_width=0.02, taper_top=(1.08, 1.10), uv_bounds=(0.05, 0.05, 0.45, 0.45))
    # Main cropped techwear jacket body with V-chevron back UV region
    add_beveled_box(bm, (0.02, 0.0, 1.32), (0.28, 0.40, 0.32), bevel_width=0.024, taper_top=(1.10, 1.12), uv_bounds=(0.20, 0.08, 0.80, 0.46))
    # Angular techwear front lapels (left & right)
    add_beveled_box(bm, (0.14, 0.11, 1.35), (0.08, 0.14, 0.30), rot_deg=(0, 8, -12), bevel_width=0.014, uv_bounds=(0.02, 0.02, 0.18, 0.40))
    add_beveled_box(bm, (0.14, -0.11, 1.35), (0.08, 0.14, 0.30), rot_deg=(0, 8, 12), bevel_width=0.014, uv_bounds=(0.02, 0.02, 0.18, 0.40))
    # High structured stand collar (iconic cyberpunk silhouette)
    add_beveled_box(bm, (-0.01, 0.0, 1.54), (0.22, 0.24, 0.13), rot_deg=(0, -6, 0), bevel_width=0.012, taper_top=(1.08, 1.12), uv_bounds=(0.02, 0.02, 0.18, 0.40))
    # Dorsal spine stabilizer shell
    add_beveled_box(bm, (-0.13, 0.0, 1.34), (0.09, 0.22, 0.30), rot_deg=(0, -8, 0), bevel_width=0.016, uv_bounds=(0.25, 0.10, 0.75, 0.45))
    parts.append(build_part_object("VEX09_TechwearJacket", bm, mat_obsidian_jacket, arm_obj, "chest", collection))

    # Inner tactical signal-orange vest & collar liner
    bm = bmesh.new()
    add_beveled_box(bm, (0.11, 0.0, 1.30), (0.12, 0.16, 0.28), bevel_width=0.012)
    add_beveled_box(bm, (0.04, 0.0, 1.53), (0.17, 0.18, 0.09), bevel_width=0.01)
    add_beveled_box(bm, (0.0, 0.0, 1.02), (0.26, 0.35, 0.05), bevel_width=0.008)  # Belt orange accent
    parts.append(build_part_object("VEX09_OrangeVestTrim", bm, mat_signal_orange, arm_obj, "spine_02", collection))

    # 2. CERAMIC BONE-WHITE COMPOSITE CHEST & SHOULDER PLATES (#F2F2F0 + #FF3B00 chevrons & 09 stencil)
    bm = bmesh.new()
    # Chest sternum & clavicle ceramic composite plates
    add_beveled_box(bm, (0.16, 0.10, 1.44), (0.08, 0.15, 0.12), rot_deg=(0, 14, -14), bevel_width=0.012, uv_bounds=(0.08, 0.54, 0.62, 0.80))
    add_beveled_box(bm, (0.16, -0.10, 1.44), (0.08, 0.15, 0.12), rot_deg=(0, 14, 14), bevel_width=0.012, uv_bounds=(0.08, 0.54, 0.62, 0.80))
    # Dorsal ceramic yoke with hazard chevron band
    add_beveled_box(bm, (-0.11, 0.0, 1.48), (0.11, 0.34, 0.12), rot_deg=(0, -14, 0), bevel_width=0.014, uv_bounds=(0.05, 0.82, 0.95, 0.99))
    parts.append(build_part_object("VEX09_CeramicChestPlates", bm, mat_ceramic_stencil, arm_obj, "chest", collection))

    # Right Shoulder Asymmetric Heavy Ceramic Pauldron (oversized with '09' stencil & chevrons)
    bm = bmesh.new()
    add_beveled_box(bm, (0.01, -0.27, 1.47), (0.24, 0.17, 0.22), rot_deg=(14, 4, 0), bevel_width=0.022, taper_top=(0.86, 0.82), uv_bounds=(0.08, 0.54, 0.64, 0.98))
    add_beveled_box(bm, (0.02, -0.32, 1.38), (0.20, 0.11, 0.14), rot_deg=(20, 0, 0), bevel_width=0.015, uv_bounds=(0.05, 0.82, 0.95, 0.99))
    parts.append(build_part_object("VEX09_CeramicPauldron_R", bm, mat_ceramic_stencil, arm_obj, "upper_arm_r", collection))

    # Left Shoulder Sleek Ceramic Pauldron
    bm = bmesh.new()
    add_beveled_box(bm, (0.01, 0.24, 1.47), (0.20, 0.13, 0.18), rot_deg=(-14, 4, 0), bevel_width=0.018, taper_top=(0.88, 0.85), uv_bounds=(0.05, 0.82, 0.95, 0.99))
    parts.append(build_part_object("VEX09_CeramicPauldron_L", bm, mat_ceramic_stencil, arm_obj, "upper_arm_l", collection))

    # 3. HEAD, NECK, FACE & SWEPT ANIME CYBER-HAIR
    bm = bmesh.new()
    add_cylinder_part(bm, (0.045, 0.0, 1.58), 0.062, 0.058, 0.11, segments=14)
    # Angular stylized face/cranium
    add_beveled_box(bm, (0.065, 0.0, 1.71), (0.20, 0.165, 0.21), rot_deg=(0, 4, 0), bevel_width=0.036, taper_top=(1.06, 1.06))
    # Sharp chin/jaw wedge
    add_beveled_box(bm, (0.11, 0.0, 1.63), (0.12, 0.11, 0.08), rot_deg=(0, 18, 0), bevel_width=0.02)
    parts.append(build_part_object("VEX09_Head", bm, mat_skin, arm_obj, "head", collection))

    # Swept-back sharp anime hair spikes (matching keyframe silhouette!)
    bm = bmesh.new()
    add_beveled_box(bm, (0.03, 0.0, 1.80), (0.22, 0.185, 0.11), rot_deg=(0, -14, 0), bevel_width=0.025, taper_top=(0.85, 0.88))
    add_beveled_box(bm, (-0.04, 0.0, 1.77), (0.16, 0.17, 0.13), rot_deg=(0, -28, 0), bevel_width=0.02, taper_top=(0.70, 0.78))
    # Swept hair spikes crowning the silhouette
    for sx, sy, sz, pitch, yaw in (
        (0.08, 0.0, 1.86, -34, 0),
        (0.02, 0.05, 1.87, -38, 12),
        (0.02, -0.05, 1.87, -38, -12),
        (-0.05, 0.03, 1.83, -46, 8),
        (-0.05, -0.03, 1.83, -46, -8),
    ):
        add_beveled_box(bm, (sx, sy, sz), (0.14, 0.055, 0.055), rot_deg=(0, pitch, yaw), bevel_width=0.01, taper_top=(0.35, 0.45))
    parts.append(build_part_object("VEX09_Hair", bm, mat_hair, arm_obj, "head", collection))

    # Cybernetic ear-comm / temple neural-link piece
    bm = bmesh.new()
    add_beveled_box(bm, (0.05, -0.09, 1.70), (0.07, 0.03, 0.06), bevel_width=0.006)
    add_beveled_box(bm, (0.05, 0.09, 1.70), (0.07, 0.03, 0.06), bevel_width=0.006)
    parts.append(build_part_object("VEX09_HeadComms", bm, mat_ceramic_plain, arm_obj, "head", collection))

    # 4. OVERSIZED RIGHT SIEGE ARM (1.25x PROPORTION — HERO LANDMARK!)
    # Upper arm: brushed titanium hydraulic frame + dual pistons
    bm = bmesh.new()
    add_cylinder_part(bm, (0.02, -0.275, 1.30), 0.078, 0.085, 0.30, segments=16, rot_deg=(8, -6, 0))
    add_cylinder_part(bm, (0.08, -0.32, 1.28), 0.022, 0.022, 0.26, segments=10, rot_deg=(6, -12, 0))  # hydraulic piston rod
    add_cylinder_part(bm, (-0.04, -0.31, 1.28), 0.020, 0.020, 0.26, segments=10, rot_deg=(6, -6, 0))
    # Heavy titanium elbow servo drum
    add_cylinder_part(bm, (0.04, -0.30, 1.14), 0.088, 0.088, 0.14, segments=16, rot_deg=(90, 0, 0))
    parts.append(build_part_object("VEX09_SiegeUpperArm_Titanium", bm, mat_titanium, arm_obj, "upper_arm_r", collection))

    # Forearm inner brushed titanium structural spine + wrist collar + nitrogen exhaust ports
    bm = bmesh.new()
    add_beveled_box(bm, (0.14, -0.29, 1.01), (0.34, 0.14, 0.15), rot_deg=(0, 50, -5), bevel_width=0.018)
    # Brushed titanium hydraulic bracing struts along the oversized forearm
    add_beveled_box(bm, (0.17, -0.36, 1.03), (0.28, 0.035, 0.05), rot_deg=(0, 50, -5), bevel_width=0.006)
    add_beveled_box(bm, (0.12, -0.22, 1.00), (0.28, 0.035, 0.05), rot_deg=(0, 50, -5), bevel_width=0.006)
    # Elbow nitrogen exhaust nozzle
    add_cylinder_part(bm, (0.01, -0.33, 1.10), 0.042, 0.056, 0.09, segments=12, rot_deg=(0, -45, 0))
    parts.append(build_part_object("VEX09_SiegeForearm_Titanium", bm, mat_titanium, arm_obj, "forearm_r", collection))

    # Ceramic white armor cuff & wrist guard on siege forearm
    bm = bmesh.new()
    add_beveled_box(bm, (0.22, -0.28, 0.91), (0.11, 0.19, 0.19), rot_deg=(0, 50, -5), bevel_width=0.016, uv_bounds=(0.08, 0.54, 0.64, 0.98))
    add_beveled_box(bm, (0.08, -0.31, 1.09), (0.10, 0.18, 0.17), rot_deg=(0, 50, -5), bevel_width=0.016, uv_bounds=(0.05, 0.82, 0.95, 0.99))
    parts.append(build_part_object("VEX09_SiegeForearm_Ceramic", bm, mat_ceramic_stencil, arm_obj, "forearm_r", collection))

    # Glowing #FF3B00 ribbed thermal coils inside the oversized forearm!
    bm = bmesh.new()
    for step_i in range(5):
        frac = -0.11 + step_i * 0.055
        cx = 0.14 + frac * 0.65
        cz = 1.01 - frac * 0.78
        add_beveled_box(bm, (cx, -0.295, cz), (0.036, 0.155, 0.155), rot_deg=(0, 50, -5), bevel_width=0.006)
    parts.append(build_part_object("VEX09_SiegeThermalCoils", bm, mat_thermal_coil, arm_obj, "siege_piston_r", collection))

    # Translucent smoked-polymer outer forearm casing revealing the glowing #FF3B00 coils!
    bm = bmesh.new()
    add_beveled_box(bm, (0.145, -0.295, 1.005), (0.28, 0.215, 0.215), rot_deg=(0, 50, -5), bevel_width=0.026, bevel_segments=3)
    parts.append(build_part_object("VEX09_SiegePolymerShell", bm, mat_smoked_polymer, arm_obj, "forearm_r", collection))

    # Oversized Right Cybernetic Gauntlet / Fist (1.25x combat scale!)
    bm = bmesh.new()
    add_beveled_box(bm, (0.31, -0.27, 0.855), (0.17, 0.155, 0.165), rot_deg=(0, 18, 0), bevel_width=0.022)
    # Articulated armored finger block + thumb block
    add_beveled_box(bm, (0.38, -0.27, 0.825), (0.085, 0.14, 0.11), rot_deg=(0, 26, 0), bevel_width=0.014)
    add_beveled_box(bm, (0.32, -0.20, 0.86), (0.09, 0.06, 0.07), rot_deg=(0, 12, 22), bevel_width=0.01)
    parts.append(build_part_object("VEX09_SiegeFist_Titanium", bm, mat_titanium, arm_obj, "hand_r", collection))

    # Glowing thermal knuckle strip on right gauntlet
    bm = bmesh.new()
    add_beveled_box(bm, (0.39, -0.27, 0.875), (0.045, 0.13, 0.036), rot_deg=(0, 18, 0), bevel_width=0.006)
    parts.append(build_part_object("VEX09_SiegeFist_Coils", bm, mat_thermal_coil, arm_obj, "hand_r", collection))

    # 5. LEFT ARM (Obsidian techwear sleeve + ceramic forearm bracer + 1.18x tactical fist)
    bm = bmesh.new()
    add_beveled_box(bm, (0.02, 0.245, 1.31), (0.125, 0.13, 0.30), rot_deg=(-5, -6, 0), bevel_width=0.024, uv_bounds=(0.02, 0.02, 0.18, 0.40))
    parts.append(build_part_object("VEX09_UpperArm_L", bm, mat_obsidian_jacket, arm_obj, "upper_arm_l", collection))

    bm = bmesh.new()
    add_beveled_box(bm, (0.10, 0.25, 1.04), (0.13, 0.125, 0.28), rot_deg=(4, 28, 0), bevel_width=0.02, uv_bounds=(0.05, 0.82, 0.95, 0.99))
    parts.append(build_part_object("VEX09_ForearmCeramic_L", bm, mat_ceramic_stencil, arm_obj, "forearm_l", collection))

    bm = bmesh.new()
    add_beveled_box(bm, (0.21, 0.23, 0.89), (0.13, 0.11, 0.12), rot_deg=(0, 18, 0), bevel_width=0.02)
    parts.append(build_part_object("VEX09_GloveFist_L", bm, mat_obsidian_pants, arm_obj, "hand_l", collection))

    # 6. PELVIS, CARGO TECHWEAR LEGS, CERAMIC KNEE GUARDS & 1.22x COMBAT BOOTS
    bm = bmesh.new()
    add_beveled_box(bm, (0.0, 0.0, 0.95), (0.24, 0.34, 0.18), bevel_width=0.026)
    parts.append(build_part_object("VEX09_Pelvis", bm, mat_obsidian_pants, arm_obj, "pelvis", collection))

    # Thighs (left & right)
    for side, y_pos, bone_n, x_mid in (("L", 0.135, "thigh_l", 0.03), ("R", -0.135, "thigh_r", -0.02)):
        bm = bmesh.new()
        add_beveled_box(bm, (x_mid, y_pos, 0.71), (0.19, 0.18, 0.42), rot_deg=(0, 6 if side == "L" else -5, 0), bevel_width=0.03, taper_top=(1.12, 1.12))
        # Cargo thigh pocket plate
        add_beveled_box(bm, (x_mid, y_pos + (0.095 if side == "L" else -0.095), 0.70), (0.12, 0.04, 0.18), bevel_width=0.008)
        parts.append(build_part_object(f"VEX09_Thigh_{side}", bm, mat_obsidian_pants, arm_obj, bone_n, collection))

    # Shins + Ceramic Knee Guards + Shin Greaves
    for side, y_pos, bone_n, x_top, x_bot in (("L", 0.14, "shin_l", 0.06, 0.0), ("R", -0.14, "shin_r", -0.04, -0.08)):
        x_mid = 0.5 * (x_top + x_bot)
        bm = bmesh.new()
        add_beveled_box(bm, (x_mid, y_pos, 0.31), (0.155, 0.15, 0.38), rot_deg=(0, -7, 0), bevel_width=0.024, taper_top=(1.10, 1.10))
        parts.append(build_part_object(f"VEX09_Shin_{side}", bm, mat_obsidian_pants, arm_obj, bone_n, collection))

        # Ceramic bone-white knee pad & shin armor
        bm = bmesh.new()
        add_beveled_box(bm, (x_top + 0.075, y_pos, 0.49), (0.08, 0.13, 0.13), rot_deg=(0, 12, 0), bevel_width=0.015)
        add_beveled_box(bm, (x_mid + 0.07, y_pos, 0.28), (0.055, 0.11, 0.20), rot_deg=(0, -6, 0), bevel_width=0.012)
        parts.append(build_part_object(f"VEX09_CeramicKnee_{side}", bm, mat_ceramic_plain, arm_obj, bone_n, collection))

    # 1.22x Oversized Tactical Cyber-Boots (matte-obsidian upper + ceramic white sole rim + orange heel tab)
    for side, y_pos, bone_n, x_heel in (("L", 0.14, "foot_l", 0.0), ("R", -0.14, "foot_r", -0.08)):
        bm = bmesh.new()
        add_beveled_box(bm, (x_heel + 0.09, y_pos, 0.085), (0.31, 0.15, 0.13), bevel_width=0.02, taper_top=(0.82, 0.86))
        parts.append(build_part_object(f"VEX09_Boot_{side}", bm, mat_obsidian_jacket, arm_obj, bone_n, collection))

        bm = bmesh.new()
        add_beveled_box(bm, (x_heel + 0.095, y_pos, 0.024), (0.33, 0.16, 0.048), bevel_width=0.008)
        parts.append(build_part_object(f"VEX09_BootSoleCeramic_{side}", bm, mat_ceramic_plain, arm_obj, bone_n, collection))

        bm = bmesh.new()
        add_beveled_box(bm, (x_heel - 0.065, y_pos, 0.09), (0.04, 0.11, 0.07), bevel_width=0.006)
        parts.append(build_part_object(f"VEX09_BootHeelOrange_{side}", bm, mat_signal_orange, arm_obj, bone_n, collection))

    # 7. LOW-POLY VELOCITY SMEAR MESHES (for 5_hp and piston_upper!)
    parts.append(
        create_smear_arc_mesh(
            "SmearMesh_5HP",
            radius_inner=0.45,
            radius_outer=1.08,
            start_deg=-75.0,
            end_deg=48.0,
            plane="XY",
            center=(0.24, -0.20, 1.22),
            material=mat_smear_orange,
            armature_obj=arm_obj,
            bone_name="smear_5hp_bone",
            collection=collection,
        )
    )
    parts.append(
        create_smear_arc_mesh(
            "SmearMesh_PistonUpper",
            radius_inner=0.52,
            radius_outer=1.32,
            start_deg=-42.0,
            end_deg=118.0,
            plane="XZ",
            center=(0.18, -0.22, 1.28),
            material=mat_smear_cyan,
            armature_obj=arm_obj,
            bone_name="smear_piston_upper_bone",
            collection=collection,
        )
    )

    return parts


def clear_pose(arm_obj: bpy.types.Object) -> None:
    for pb in arm_obj.pose.bones:
        pb.rotation_mode = "XYZ"
        pb.location = (0.0, 0.0, 0.0)
        pb.rotation_euler = (0.0, 0.0, 0.0)
        pb.scale = (1.0, 1.0, 1.0)
    # Hide smear meshes by default (scale near-zero)
    for sb in ("smear_5hp_bone", "smear_piston_upper_bone"):
        if sb in arm_obj.pose.bones:
            arm_obj.pose.bones[sb].scale = (0.0001, 0.0001, 0.0001)


def apply_pose_dict(arm_obj: bpy.types.Object, pose: dict[str, dict[str, tuple[float, float, float]]]) -> None:
    clear_pose(arm_obj)
    for bname, vals in pose.items():
        if bname not in arm_obj.pose.bones:
            continue
        pb = arm_obj.pose.bones[bname]
        if "loc" in vals:
            pb.location = vals["loc"]
        if "rot" in vals:
            rx, ry, rz = vals["rot"]
            pb.rotation_euler = (math.radians(rx), math.radians(ry), math.radians(rz))
        if "scale" in vals:
            pb.scale = vals["scale"]


def keyframe_all_bones(arm_obj: bpy.types.Object, frame: int) -> None:
    for pb in arm_obj.pose.bones:
        pb.keyframe_insert(data_path="location", frame=frame)
        pb.keyframe_insert(data_path="rotation_euler", frame=frame)
        pb.keyframe_insert(data_path="scale", frame=frame)


def set_action_stepped_constant(action: bpy.types.Action) -> None:
    """Enforce stepped keyframe animation (CONSTANT interpolation — zero mechanical linear blend)."""
    for fc in action.fcurves:
        for kp in fc.keyframe_points:
            kp.interpolation = "CONSTANT"


# ---------------------------------------------------------------------------
# Archetype-Specific Canonical Combat Pose Libraries (L3.5 -> L4)
# Degrees in bone local XYZ; +X forward, +Z up, -Y right (camera side).
# Profiles:
#   - shoto    (VEX-09):     Balanced athletic guard + oversized right siege arm
#   - rushdown (NULL-0):     Low crouching predator blade stance (keyframe silhouette)
#   - grappler (KILN-4):     Heavy hunched wide-base hydraulic brawler stance
#   - zoner    (OPTIC KANE): Upright clinical trench stance directing survey drones
# ---------------------------------------------------------------------------
FIGHTER_ARCHETYPES: dict[str, str] = {
    "vex-09": "shoto",
    "null-0": "rushdown",
    "kiln-4": "grappler",
    "optic-kane": "zoner",
}


def pose_neutral_guard(bob: float = 0.0, breath: float = 0.0, archetype: str = "shoto") -> dict:
    if archetype == "rushdown":
        # NULL-0: Low crouching agile blade stance matching keyframe-deck09-rainfall-v1.jpg
        return {
            "pelvis": {"loc": (0.04, 0.0, -0.22 + bob * 1.1), "rot": (0.0, 18.0, -18.0)},
            "spine_01": {"rot": (0.0, 14.0 + breath * 2.5, 10.0)},
            "chest": {"rot": (0.0, 10.0 + breath * 2.0, 14.0)},
            "head": {"rot": (0.0, -24.0, -6.0)},
            "upper_arm_l": {"rot": (24.0, -48.0, 34.0)},
            "forearm_l": {"rot": (0.0, -32.0, -18.0)},
            "upper_arm_r": {"rot": (-26.0, 28.0 - breath * 4.0, -36.0)},
            "forearm_r": {"rot": (0.0, -44.0 + breath * 3.0, 16.0)},
            "thigh_l": {"rot": (0.0, -52.0, 0.0)},
            "shin_l": {"rot": (0.0, 68.0, 0.0)},
            "foot_l": {"rot": (0.0, -16.0, 0.0)},
            "thigh_r": {"rot": (0.0, 24.0, 0.0)},
            "shin_r": {"rot": (0.0, 36.0, 0.0)},
            "foot_r": {"rot": (0.0, -42.0, 0.0)},
        }
    if archetype == "grappler":
        # KILN-4: Heavy hunched wide-base stance with broad grappling forearms
        return {
            "pelvis": {"loc": (0.0, 0.0, -0.14 + bob * 0.75), "rot": (0.0, 12.0, -10.0)},
            "spine_01": {"rot": (0.0, 12.0 + breath * 1.5, 4.0)},
            "chest": {"rot": (0.0, 10.0 + breath * 1.8, 8.0)},
            "head": {"rot": (0.0, -18.0, -4.0)},
            "clavicle_l": {"rot": (0.0, 6.0, 10.0)},
            "clavicle_r": {"rot": (0.0, 6.0, -10.0)},
            "upper_arm_l": {"rot": (32.0, -42.0, 36.0)},
            "forearm_l": {"rot": (0.0, -74.0, -24.0)},
            "upper_arm_r": {"rot": (-32.0, -34.0 - breath * 3.0, -34.0)},
            "forearm_r": {"rot": (0.0, -78.0 + breath * 2.5, 24.0)},
            "thigh_l": {"rot": (-12.0, -34.0, 0.0)},
            "shin_l": {"rot": (0.0, 44.0, 0.0)},
            "foot_l": {"rot": (0.0, -10.0, 0.0)},
            "thigh_r": {"rot": (12.0, 22.0, 0.0)},
            "shin_r": {"rot": (0.0, 26.0, 0.0)},
            "foot_r": {"rot": (0.0, -34.0, 0.0)},
        }
    if archetype == "zoner":
        # OPTIC KANE: Upright clinical trench stance (tall composed silhouette, tactical lead hand)
        return {
            "pelvis": {"loc": (0.0, 0.0, -0.02 + bob * 0.5), "rot": (0.0, 2.0, -20.0)},
            "spine_01": {"rot": (0.0, 2.0 + breath * 1.0, 10.0)},
            "chest": {"rot": (0.0, 1.0 + breath * 1.0, 12.0)},
            "head": {"rot": (0.0, -2.0, -4.0)},
            "upper_arm_l": {"rot": (10.0, -48.0, 14.0)},
            "forearm_l": {"rot": (0.0, -46.0, -8.0)},
            "upper_arm_r": {"rot": (-8.0, 14.0 - breath * 1.5, -14.0)},
            "forearm_r": {"rot": (0.0, -64.0 + breath * 1.5, 18.0)},
            "thigh_l": {"rot": (0.0, -12.0, 0.0)},
            "shin_l": {"rot": (0.0, 14.0, 0.0)},
            "foot_l": {"rot": (0.0, -2.0, 0.0)},
            "thigh_r": {"rot": (0.0, 10.0, 0.0)},
            "shin_r": {"rot": (0.0, 10.0, 0.0)},
            "foot_r": {"rot": (0.0, -18.0, 0.0)},
        }
    # Default: shoto (VEX-09)
    return {
        "pelvis": {"loc": (0.0, 0.0, -0.05 + bob), "rot": (0.0, 6.0, -14.0)},
        "spine_01": {"rot": (0.0, 6.0 + breath * 2.0, 8.0)},
        "chest": {"rot": (0.0, 4.0 + breath * 2.0, 12.0)},
        "head": {"rot": (0.0, -8.0, -6.0)},
        "upper_arm_l": {"rot": (16.0, -34.0, 26.0)},
        "forearm_l": {"rot": (0.0, -52.0, -12.0)},
        "upper_arm_r": {"rot": (-12.0, -24.0 - breath * 4.0, -18.0)},
        "forearm_r": {"rot": (0.0, -68.0 + breath * 3.0, 10.0)},
        "thigh_l": {"rot": (0.0, -24.0, 0.0)},
        "shin_l": {"rot": (0.0, 30.0, 0.0)},
        "foot_l": {"rot": (0.0, -6.0, 0.0)},
        "thigh_r": {"rot": (0.0, 16.0, 0.0)},
        "shin_r": {"rot": (0.0, 18.0, 0.0)},
        "foot_r": {"rot": (0.0, -28.0, 0.0)},
    }


def pose_crouch(bob: float = 0.0, archetype: str = "shoto") -> dict:
    if archetype == "rushdown":
        return {
            "pelvis": {"loc": (0.06, 0.0, -0.50 + bob), "rot": (0.0, 22.0, -14.0)},
            "spine_01": {"rot": (0.0, 16.0, 8.0)},
            "chest": {"rot": (0.0, 12.0, 10.0)},
            "head": {"rot": (0.0, -34.0, -6.0)},
            "upper_arm_l": {"rot": (24.0, -54.0, 28.0)},
            "forearm_l": {"rot": (0.0, -38.0, -16.0)},
            "upper_arm_r": {"rot": (-24.0, 26.0, -28.0)},
            "forearm_r": {"rot": (0.0, -48.0, 14.0)},
            "thigh_l": {"rot": (0.0, -82.0, 0.0)},
            "shin_l": {"rot": (0.0, 108.0, 0.0)},
            "foot_l": {"rot": (0.0, -26.0, 0.0)},
            "thigh_r": {"rot": (0.0, -62.0, 0.0)},
            "shin_r": {"rot": (0.0, 98.0, 0.0)},
            "foot_r": {"rot": (0.0, -34.0, 0.0)},
        }
    if archetype == "grappler":
        return {
            "pelvis": {"loc": (0.0, 0.0, -0.38 + bob), "rot": (0.0, 18.0, -8.0)},
            "spine_01": {"rot": (0.0, 14.0, 4.0)},
            "chest": {"rot": (0.0, 12.0, 6.0)},
            "head": {"rot": (0.0, -28.0, -4.0)},
            "upper_arm_l": {"rot": (30.0, -46.0, 32.0)},
            "forearm_l": {"rot": (0.0, -80.0, -22.0)},
            "upper_arm_r": {"rot": (-30.0, -38.0, -30.0)},
            "forearm_r": {"rot": (0.0, -84.0, 22.0)},
            "thigh_l": {"rot": (-14.0, -68.0, 0.0)},
            "shin_l": {"rot": (0.0, 90.0, 0.0)},
            "foot_l": {"rot": (0.0, -22.0, 0.0)},
            "thigh_r": {"rot": (14.0, -52.0, 0.0)},
            "shin_r": {"rot": (0.0, 84.0, 0.0)},
            "foot_r": {"rot": (0.0, -30.0, 0.0)},
        }
    if archetype == "zoner":
        return {
            "pelvis": {"loc": (0.0, 0.0, -0.36 + bob), "rot": (0.0, 10.0, -16.0)},
            "spine_01": {"rot": (0.0, 8.0, 8.0)},
            "chest": {"rot": (0.0, 6.0, 10.0)},
            "head": {"rot": (0.0, -16.0, -4.0)},
            "upper_arm_l": {"rot": (14.0, -52.0, 16.0)},
            "forearm_l": {"rot": (0.0, -50.0, -8.0)},
            "upper_arm_r": {"rot": (-10.0, 10.0, -16.0)},
            "forearm_r": {"rot": (0.0, -68.0, 16.0)},
            "thigh_l": {"rot": (0.0, -66.0, 0.0)},
            "shin_l": {"rot": (0.0, 88.0, 0.0)},
            "foot_l": {"rot": (0.0, -22.0, 0.0)},
            "thigh_r": {"rot": (0.0, -48.0, 0.0)},
            "shin_r": {"rot": (0.0, 80.0, 0.0)},
            "foot_r": {"rot": (0.0, -28.0, 0.0)},
        }
    return {
        "pelvis": {"loc": (0.0, 0.0, -0.42 + bob), "rot": (0.0, 14.0, -10.0)},
        "spine_01": {"rot": (0.0, 12.0, 6.0)},
        "chest": {"rot": (0.0, 8.0, 8.0)},
        "head": {"rot": (0.0, -26.0, -4.0)},
        "upper_arm_l": {"rot": (18.0, -42.0, 22.0)},
        "forearm_l": {"rot": (0.0, -62.0, -10.0)},
        "upper_arm_r": {"rot": (-14.0, -30.0, -14.0)},
        "forearm_r": {"rot": (0.0, -76.0, 8.0)},
        "thigh_l": {"rot": (0.0, -72.0, 0.0)},
        "shin_l": {"rot": (0.0, 96.0, 0.0)},
        "foot_l": {"rot": (0.0, -24.0, 0.0)},
        "thigh_r": {"rot": (0.0, -54.0, 0.0)},
        "shin_r": {"rot": (0.0, 88.0, 0.0)},
        "foot_r": {"rot": (0.0, -32.0, 0.0)},
    }


def pose_5hp_windup(archetype: str = "shoto") -> dict:
    if archetype == "rushdown":
        # Low twin-blade X-coil before leaping cross-slash
        return {
            "pelvis": {"loc": (-0.06, 0.0, -0.28), "rot": (0.0, 20.0, -28.0)},
            "spine_01": {"rot": (0.0, 14.0, -12.0)},
            "chest": {"rot": (0.0, 12.0, -20.0)},
            "head": {"rot": (0.0, -26.0, 36.0)},
            "upper_arm_l": {"rot": (30.0, -38.0, 42.0)},
            "forearm_l": {"rot": (0.0, -64.0, -24.0)},
            "upper_arm_r": {"rot": (-30.0, 38.0, -42.0)},
            "forearm_r": {"rot": (0.0, -64.0, 24.0)},
            "thigh_l": {"rot": (0.0, -56.0, 0.0)},
            "shin_l": {"rot": (0.0, 74.0, 0.0)},
            "thigh_r": {"rot": (0.0, 26.0, 0.0)},
            "shin_r": {"rot": (0.0, 38.0, 0.0)},
        }
    if archetype == "grappler":
        # Wide dual-arm hydraulic heave windup
        return {
            "pelvis": {"loc": (-0.10, 0.0, -0.20), "rot": (0.0, 14.0, -26.0)},
            "spine_01": {"rot": (0.0, 12.0, -14.0)},
            "chest": {"rot": (0.0, 10.0, -22.0)},
            "head": {"rot": (0.0, -18.0, 32.0)},
            "upper_arm_l": {"rot": (42.0, 18.0, 44.0)},
            "forearm_l": {"rot": (0.0, -64.0, -20.0)},
            "upper_arm_r": {"rot": (-42.0, 38.0, -44.0)},
            "forearm_r": {"rot": (0.0, -76.0, 22.0)},
            "thigh_l": {"rot": (-14.0, -38.0, 0.0)},
            "shin_l": {"rot": (0.0, 48.0, 0.0)},
            "thigh_r": {"rot": (14.0, 26.0, 0.0)},
            "shin_r": {"rot": (0.0, 28.0, 0.0)},
        }
    if archetype == "zoner":
        # Upright clinical calibration draw-back
        return {
            "pelvis": {"loc": (-0.06, 0.0, -0.04), "rot": (0.0, 4.0, -28.0)},
            "spine_01": {"rot": (0.0, 4.0, -10.0)},
            "chest": {"rot": (0.0, 2.0, -18.0)},
            "head": {"rot": (0.0, -4.0, 28.0)},
            "upper_arm_l": {"rot": (14.0, -56.0, 18.0)},
            "forearm_l": {"rot": (0.0, -52.0, -10.0)},
            "upper_arm_r": {"rot": (-12.0, 26.0, -20.0)},
            "forearm_r": {"rot": (0.0, -78.0, 14.0)},
            "thigh_l": {"rot": (0.0, -16.0, 0.0)},
            "shin_l": {"rot": (0.0, 20.0, 0.0)},
            "thigh_r": {"rot": (0.0, 14.0, 0.0)},
            "shin_r": {"rot": (0.0, 16.0, 0.0)},
        }
    return {
        "pelvis": {"loc": (-0.08, 0.0, -0.10), "rot": (0.0, 10.0, -32.0)},
        "spine_01": {"rot": (0.0, 8.0, -16.0)},
        "chest": {"rot": (0.0, 6.0, -26.0)},
        "head": {"rot": (0.0, -12.0, 48.0)},
        "upper_arm_l": {"rot": (24.0, -64.0, 32.0)},
        "forearm_l": {"rot": (0.0, -36.0, -12.0)},
        "upper_arm_r": {"rot": (-22.0, 42.0, -34.0)},
        "forearm_r": {"rot": (0.0, -78.0, 16.0)},
        "thigh_l": {"rot": (0.0, -28.0, 0.0)},
        "shin_l": {"rot": (0.0, 36.0, 0.0)},
        "thigh_r": {"rot": (0.0, 22.0, 0.0)},
        "shin_r": {"rot": (0.0, 24.0, 0.0)},
    }


def pose_5hp_impact(smear_on: bool = True, archetype: str = "shoto") -> dict:
    if archetype == "rushdown":
        # Scissor twin-blade forward lunge
        p = {
            "pelvis": {"loc": (0.28, 0.0, -0.22), "rot": (0.0, 22.0, 24.0)},
            "spine_01": {"rot": (0.0, 14.0, 14.0)},
            "chest": {"rot": (0.0, 16.0, 22.0)},
            "head": {"rot": (0.0, -24.0, -34.0)},
            "upper_arm_l": {"rot": (16.0, -88.0, -18.0)},
            "forearm_l": {"rot": (0.0, -8.0, 0.0)},
            "upper_arm_r": {"rot": (-14.0, -92.0, 18.0)},
            "forearm_r": {"rot": (0.0, -8.0, 0.0)},
            "thigh_l": {"rot": (0.0, -62.0, 0.0)},
            "shin_l": {"rot": (0.0, 68.0, 0.0)},
            "thigh_r": {"rot": (0.0, 42.0, 0.0)},
            "shin_r": {"rot": (0.0, 22.0, 0.0)},
        }
        if smear_on:
            p["smear_5hp_bone"] = {"scale": (1.0, 1.0, 1.0)}
        return p
    if archetype == "grappler":
        # Crushing two-handed double-lariat / anvil slam
        p = {
            "pelvis": {"loc": (0.20, 0.0, -0.16), "rot": (0.0, 18.0, 22.0)},
            "spine_01": {"rot": (0.0, 14.0, 14.0)},
            "chest": {"rot": (0.0, 16.0, 20.0)},
            "head": {"rot": (0.0, -22.0, -28.0)},
            "upper_arm_l": {"rot": (24.0, -84.0, -12.0)},
            "forearm_l": {"rot": (0.0, -24.0, -10.0)},
            "upper_arm_r": {"rot": (-24.0, -88.0, 12.0)},
            "forearm_r": {"rot": (0.0, -24.0, 10.0)},
            "thigh_l": {"rot": (-12.0, -48.0, 0.0)},
            "shin_l": {"rot": (0.0, 54.0, 0.0)},
            "thigh_r": {"rot": (12.0, 32.0, 0.0)},
            "shin_r": {"rot": (0.0, 18.0, 0.0)},
        }
        if smear_on:
            p["smear_5hp_bone"] = {"scale": (1.0, 1.0, 1.0)}
        return p
    if archetype == "zoner":
        # Crisp upright surgical vector-thrust palm/emitter command
        p = {
            "pelvis": {"loc": (0.12, 0.0, -0.03), "rot": (0.0, 6.0, 18.0)},
            "spine_01": {"rot": (0.0, 4.0, 12.0)},
            "chest": {"rot": (0.0, 4.0, 16.0)},
            "head": {"rot": (0.0, -6.0, -24.0)},
            "upper_arm_l": {"rot": (12.0, 16.0, 14.0)},
            "forearm_l": {"rot": (0.0, -68.0, 0.0)},
            "upper_arm_r": {"rot": (-6.0, -90.0, 6.0)},
            "forearm_r": {"rot": (0.0, -4.0, 0.0)},
            "thigh_l": {"rot": (0.0, -22.0, 0.0)},
            "shin_l": {"rot": (0.0, 24.0, 0.0)},
            "thigh_r": {"rot": (0.0, 18.0, 0.0)},
            "shin_r": {"rot": (0.0, 12.0, 0.0)},
        }
        if smear_on:
            p["smear_5hp_bone"] = {"scale": (1.0, 1.0, 1.0)}
        return p
    p = {
        "pelvis": {"loc": (0.22, 0.0, -0.09), "rot": (0.0, 16.0, 28.0)},
        "spine_01": {"rot": (0.0, 10.0, 18.0)},
        "chest": {"rot": (0.0, 12.0, 26.0)},
        "head": {"rot": (0.0, -18.0, -44.0)},
        "upper_arm_l": {"rot": (28.0, 36.0, 18.0)},
        "forearm_l": {"rot": (0.0, -64.0, 0.0)},
        "upper_arm_r": {"rot": (-10.0, -86.0, 14.0)},
        "forearm_r": {"rot": (0.0, -12.0, 6.0)},
        "siege_piston_r": {"loc": (0.08, 0.0, 0.0)},
        "thigh_l": {"rot": (0.0, -44.0, 0.0)},
        "shin_l": {"rot": (0.0, 48.0, 0.0)},
        "thigh_r": {"rot": (0.0, 34.0, 0.0)},
        "shin_r": {"rot": (0.0, 14.0, 0.0)},
    }
    if smear_on:
        p["smear_5hp_bone"] = {"scale": (1.0, 1.0, 1.0)}
    return p


def pose_piston_upper_crouch() -> dict:
    return {
        "pelvis": {"loc": (0.06, 0.0, -0.34), "rot": (0.0, 22.0, -24.0)},
        "spine_01": {"rot": (0.0, 14.0, -12.0)},
        "chest": {"rot": (0.0, 12.0, -16.0)},
        "head": {"rot": (0.0, -28.0, 28.0)},
        "upper_arm_r": {"rot": (-18.0, 28.0, -24.0)},
        "forearm_r": {"rot": (0.0, -86.0, 12.0)},
        "upper_arm_l": {"rot": (22.0, -48.0, 26.0)},
        "forearm_l": {"rot": (0.0, -54.0, 0.0)},
        "thigh_l": {"rot": (0.0, -64.0, 0.0)},
        "shin_l": {"rot": (0.0, 86.0, 0.0)},
        "thigh_r": {"rot": (0.0, -42.0, 0.0)},
        "shin_r": {"rot": (0.0, 74.0, 0.0)},
    }


def pose_piston_upper_apex(lift_z: float = 0.62, smear_on: bool = True) -> dict:
    """Signature soaring Piston Upper pose matching keyframe-deck09-rainfall-v1.jpg!"""
    p = {
        "root_motion": {"loc": (0.28, 0.0, lift_z)},
        "pelvis": {"loc": (0.0, 0.0, 0.04), "rot": (0.0, -10.0, 18.0)},
        "spine_01": {"rot": (0.0, -8.0, 12.0)},
        "chest": {"rot": (0.0, -12.0, 16.0)},
        "head": {"rot": (0.0, -6.0, -22.0)},
        # Oversized right siege arm driven straight skyward!
        "upper_arm_r": {"rot": (-8.0, -148.0, 12.0)},
        "forearm_r": {"rot": (0.0, -22.0, 8.0)},
        "siege_piston_r": {"loc": (0.10, 0.0, 0.0)},
        "upper_arm_l": {"rot": (22.0, 26.0, 18.0)},
        "forearm_l": {"rot": (0.0, -76.0, -12.0)},
        # Driving knee raised high (classic DP silhouette matching keyframe!)
        "thigh_r": {"rot": (0.0, -74.0, 0.0)},
        "shin_r": {"rot": (0.0, 96.0, 0.0)},
        "thigh_l": {"rot": (0.0, 22.0, 0.0)},
        "shin_l": {"rot": (0.0, 28.0, 0.0)},
    }
    if smear_on:
        p["smear_piston_upper_bone"] = {"scale": (1.0, 1.0, 1.0)}
    return p


def build_clip_keyframes(
    action_name: str,
    total_frames: int,
    startup: int,
    active: int,
    category: str,
    hit_height: str,
    archetype: str = "shoto",
) -> list[tuple[int, dict]]:
    """Build archetype-specific stepped 60 FPS keyframe list with exact total_frames span (0..total_frames)."""
    if action_name == "idle":
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (6, pose_neutral_guard(-0.015, 0.4, archetype)),
            (12, pose_neutral_guard(-0.025, 1.0, archetype)),
            (18, pose_neutral_guard(-0.015, 0.6, archetype)),
            (24, pose_neutral_guard(0.005, 0.1, archetype)),
            (30, pose_neutral_guard(0.012, -0.3, archetype)),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    if action_name in ("walk_forward", "walk_back"):
        s = 1.0 if action_name == "walk_forward" else -1.0
        stride_amp = {"shoto": 28.0, "rushdown": 36.0, "grappler": 22.0, "zoner": 18.0}.get(archetype, 28.0)
        bob_amp = {"shoto": -0.05, "rushdown": -0.07, "grappler": -0.06, "zoner": -0.02}.get(archetype, -0.05)
        kfs = []
        for f, ph in ((0, 0.0), (4, 1.0), (8, 2.0), (12, 3.0), (16, 4.0), (20, 5.0), (total_frames, 0.0)):
            ang = ph * (math.pi / 3.0)
            stride = math.sin(ang) * stride_amp * s
            bob = abs(math.cos(ang)) * bob_amp
            p = pose_neutral_guard(bob, 0.0, archetype)
            p["thigh_l"] = {"rot": (0.0, -12.0 + stride, 0.0)}
            p["shin_l"] = {"rot": (0.0, 24.0 + max(0.0, -stride), 0.0)}
            p["thigh_r"] = {"rot": (0.0, -12.0 - stride, 0.0)}
            p["shin_r"] = {"rot": (0.0, 24.0 + max(0.0, stride), 0.0)}
            kfs.append((f, p))
        return kfs

    if action_name == "crouch":
        return [
            (0, pose_crouch(0.0, archetype)),
            (6, pose_crouch(-0.015, archetype)),
            (12, pose_crouch(0.01, archetype)),
            (total_frames, pose_crouch(0.0, archetype)),
        ]

    if action_name == "5_lp":
        jab_antic = pose_neutral_guard(-0.02, 0.0, archetype)
        jab_antic["chest"] = {"rot": (0.0, 6.0, 22.0)}
        jab_hit = pose_neutral_guard(-0.03, 0.0, archetype)
        jab_hit["chest"] = {"rot": (0.0, 10.0, -18.0)}
        jab_hit["upper_arm_l"] = {"rot": (8.0, -86.0, -8.0)}
        jab_hit["forearm_l"] = {"rot": (0.0, -6.0, 0.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (max(1, startup - 2), jab_antic),
            (startup, jab_hit),
            (startup + active, jab_antic),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    if action_name == "2_mk":
        poke = pose_crouch(-0.04, archetype)
        poke["pelvis"] = {"loc": (0.14, 0.0, -0.48), "rot": (0.0, -12.0, 22.0)}
        poke["thigh_l"] = {"rot": (0.0, -84.0, 0.0)}
        poke["shin_l"] = {"rot": (0.0, 12.0, 0.0)}
        poke["foot_l"] = {"rot": (0.0, 24.0, 0.0)}
        poke["upper_arm_r"] = {"rot": (-18.0, 22.0, -24.0)}
        return [
            (0, pose_crouch(0.0, archetype)),
            (max(2, startup // 2), pose_crouch(-0.06, archetype)),
            (startup, poke),
            (startup + active, pose_crouch(-0.04, archetype)),
            (min(total_frames - 2, startup + active + 8), pose_crouch(-0.02, archetype)),
            (total_frames, pose_crouch(0.0, archetype)),
        ]

    if action_name == "5_hp":
        wind = pose_5hp_windup(archetype)
        hit_smear = pose_5hp_impact(smear_on=True, archetype=archetype)
        hit_hold = pose_5hp_impact(smear_on=False, archetype=archetype)
        rec = pose_neutral_guard(-0.04, 0.0, archetype)
        rec["chest"] = {"rot": (0.0, 8.0, 18.0)}
        rec["upper_arm_r"] = {"rot": (-10.0, -48.0, 4.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (3, wind),
            (max(1, startup - 2), wind),
            (startup, hit_smear),
            (startup + max(1, active - 1), hit_hold),
            (startup + active + 4, rec),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    # --- SHOTO (VEX-09) signature specials ---
    if action_name in ("arc_bolt", "arc_bolt_ex"):
        charge = pose_neutral_guard(-0.10, 0.0, archetype)
        charge["chest"] = {"rot": (0.0, 14.0, -26.0)}
        charge["upper_arm_r"] = {"rot": (-12.0, 24.0, -18.0)}
        charge["forearm_r"] = {"rot": (0.0, -96.0, 14.0)}
        charge["upper_arm_l"] = {"rot": (16.0, -14.0, 18.0)}
        charge["forearm_l"] = {"rot": (0.0, -90.0, -10.0)}

        fire = pose_neutral_guard(-0.08, 0.0, archetype)
        fire["pelvis"] = {"loc": (0.14, 0.0, -0.10), "rot": (0.0, 12.0, 16.0)}
        fire["chest"] = {"rot": (0.0, 14.0, 18.0)}
        fire["upper_arm_r"] = {"rot": (-6.0, -88.0, 8.0)}
        fire["forearm_r"] = {"rot": (0.0, -8.0, 0.0)}
        fire["upper_arm_l"] = {"rot": (12.0, -82.0, -8.0)}
        fire["forearm_l"] = {"rot": (0.0, -10.0, 0.0)}
        fire["siege_piston_r"] = {"loc": (0.09, 0.0, 0.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (4, charge),
            (max(1, startup - 2), charge),
            (startup, fire),
            (startup + active + 6, fire),
            (startup + active + 16, pose_neutral_guard(-0.04, 0.0, archetype)),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    if action_name in ("piston_upper", "piston_upper_ex"):
        crouch_pre = pose_piston_upper_crouch()
        rise_smear = pose_piston_upper_apex(0.55, smear_on=True)
        apex_hold = pose_piston_upper_apex(0.88, smear_on=False)
        fall = pose_piston_upper_apex(0.32, smear_on=False)
        land = pose_crouch(-0.06, archetype)
        return [
            (0, crouch_pre),
            (max(1, startup - 2), crouch_pre),
            (startup, rise_smear),
            (startup + 4, apex_hold),
            (startup + active, apex_hold),
            (startup + active + 10, fall),
            (min(total_frames - 4, startup + active + 20), land),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    if action_name in ("rail_slide", "rail_slide_ex"):
        coil = pose_crouch(-0.08, archetype)
        slide = {
            "root_motion": {"loc": (0.55, 0.0, 0.0)},
            "pelvis": {"loc": (0.0, 0.0, -0.58), "rot": (0.0, -38.0, 14.0)},
            "spine_01": {"rot": (0.0, -14.0, 6.0)},
            "chest": {"rot": (0.0, -8.0, 8.0)},
            "head": {"rot": (0.0, 32.0, -10.0)},
            "thigh_l": {"rot": (0.0, -86.0, 0.0)},
            "shin_l": {"rot": (0.0, 8.0, 0.0)},
            "foot_l": {"rot": (0.0, 26.0, 0.0)},
            "thigh_r": {"rot": (0.0, -18.0, 0.0)},
            "shin_r": {"rot": (0.0, 108.0, 0.0)},
            "upper_arm_r": {"rot": (-22.0, 36.0, -24.0)},
            "forearm_r": {"rot": (0.0, -42.0, 0.0)},
            "upper_arm_l": {"rot": (24.0, -56.0, 18.0)},
        }
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (4, coil),
            (startup, slide),
            (startup + active, slide),
            (min(total_frames - 4, startup + active + 10), pose_crouch(-0.04, archetype)),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    # --- RUSHDOWN (NULL-0) signature specials ---
    if action_name.startswith(("vector_rekka", "phase_drift", "synapse_shredder")):
        coil = pose_5hp_windup("rushdown")
        if action_name.startswith("synapse_shredder"):
            slash = pose_piston_upper_apex(0.52, smear_on=True)
            slash["upper_arm_l"] = {"rot": (16.0, -138.0, -14.0)}
            slash["forearm_l"] = {"rot": (0.0, -12.0, 0.0)}
        elif action_name.startswith("phase_drift"):
            slash = pose_neutral_guard(-0.12, 0.0, "rushdown")
            slash["root_motion"] = {"loc": (0.62, 0.0, 0.04)}
            slash["chest"] = {"rot": (0.0, 26.0, 16.0)}
        else:
            slash = pose_5hp_impact(smear_on=True, archetype="rushdown")
            slash["root_motion"] = {"loc": (0.36, 0.0, 0.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (max(1, startup - 2), coil),
            (startup, slash),
            (min(total_frames, startup + active), slash),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    # --- GRAPPLER (KILN-4) signature specials ---
    if action_name.startswith(("smelter_press", "vapor_lariat", "thermal_vent")):
        heave = pose_5hp_windup("grappler")
        if action_name.startswith("thermal_vent"):
            burst = pose_neutral_guard(-0.18, 0.0, "grappler")
            burst["chest"] = {"rot": (0.0, -14.0, 0.0)}
            burst["upper_arm_l"] = {"rot": (52.0, -16.0, 48.0)}
            burst["upper_arm_r"] = {"rot": (-52.0, -16.0, -48.0)}
        else:
            burst = pose_5hp_impact(smear_on=True, archetype="grappler")
            burst["root_motion"] = {"loc": (0.26, 0.0, 0.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (max(1, startup - 2), heave),
            (startup, burst),
            (min(total_frames, startup + active), burst),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    # --- ZONER (OPTIC KANE) signature specials ---
    if action_name.startswith(("scanline_beam", "survey_trap", "vector_drop")):
        aim = pose_5hp_windup("zoner")
        fire = pose_5hp_impact(smear_on=False, archetype="zoner")
        if action_name.startswith("vector_drop"):
            fire["upper_arm_r"] = {"rot": (-10.0, -135.0, 8.0)}
            fire["upper_arm_l"] = {"rot": (12.0, -64.0, 12.0)}
        elif action_name.startswith("scanline_beam"):
            fire["upper_arm_l"] = {"rot": (8.0, -88.0, -6.0)}
            fire["forearm_l"] = {"rot": (0.0, -6.0, 0.0)}
        return [
            (0, pose_neutral_guard(0.0, 0.0, archetype)),
            (max(1, startup - 2), aim),
            (startup, fire),
            (min(total_frames, startup + active + 4), fire),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    if action_name == "override_l3_flatline":
        # Super freeze coil -> dramatic archetype signature charge -> explosive drive -> hold -> recovery
        freeze_charge = pose_5hp_windup(archetype)
        freeze_charge["pelvis"] = {"loc": (-0.12, 0.0, -0.22 if archetype != "zoner" else -0.06), "rot": (0.0, 18.0, -38.0)}
        freeze_charge["siege_piston_r"] = {"loc": (0.12, 0.0, 0.0)}
        flatline_strike = pose_5hp_impact(smear_on=True, archetype=archetype)
        flatline_strike["root_motion"] = {"loc": (0.72 if archetype != "zoner" else 0.25, 0.0, 0.04)}
        flatline_strike["siege_piston_r"] = {"loc": (0.14, 0.0, 0.0)}
        flatline_follow = pose_5hp_impact(smear_on=False, archetype=archetype)
        flatline_follow["root_motion"] = {"loc": (0.84 if archetype != "zoner" else 0.30, 0.0, 0.0)}
        flatline_follow["chest"] = {"rot": (0.0, 16.0, 36.0)}
        return [
            (0, freeze_charge),
            (4, freeze_charge),
            (startup, flatline_strike),
            (startup + active // 2, flatline_strike),
            (startup + active, flatline_follow),
            (startup + active + 16, flatline_follow),
            (total_frames - 8, pose_neutral_guard(-0.06, 0.0, archetype)),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]

    # Generic stepped 60 FPS combat choreographies for all remaining fighter actions
    # so every declared action in asset_manifest.json ships with exact 0-frame drift.
    if action_name.startswith("2_") or hit_height == "LOW":
        hit = pose_crouch(-0.06, archetype)
        hit["chest"] = {"rot": (0.0, 14.0, 18.0)}
        hit["upper_arm_r"] = {"rot": (-10.0, -82.0, 10.0)}
        hit["forearm_r"] = {"rot": (0.0, -14.0, 0.0)}
        return [
            (0, pose_crouch(0.0, archetype)),
            (startup, hit),
            (min(total_frames, startup + active), pose_crouch(-0.03, archetype)),
            (total_frames, pose_crouch(0.0, archetype)),
        ]
    if action_name.startswith("j_") or action_name.startswith("jump_"):
        air = pose_neutral_guard(0.0, 0.0, archetype)
        air["root_motion"] = {"loc": (0.0, 0.0, 0.65)}
        air["thigh_l"] = {"rot": (0.0, -56.0, 0.0)}
        air["shin_l"] = {"rot": (0.0, 74.0, 0.0)}
        air["thigh_r"] = {"rot": (0.0, -34.0, 0.0)}
        air["shin_r"] = {"rot": (0.0, 56.0, 0.0)}
        air["upper_arm_r"] = {"rot": (-16.0, -64.0, 12.0)}
        return [
            (0, pose_crouch(-0.04, archetype)),
            (max(2, total_frames // 4), air),
            (max(4, total_frames // 2), air),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]
    if action_name in ("hitstun", "knockdown", "system_lockout"):
        recoil = pose_neutral_guard(-0.14, 0.0, archetype)
        recoil["pelvis"] = {"loc": (-0.16, 0.0, -0.18 if action_name == "hitstun" else -0.54), "rot": (0.0, -28.0, 0.0)}
        recoil["chest"] = {"rot": (0.0, -24.0, 0.0)}
        recoil["head"] = {"rot": (0.0, -22.0, 0.0)}
        return [
            (0, recoil),
            (max(2, total_frames // 2), recoil),
            (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
        ]
    if action_name in ("block_high", "block_low", "kinetic_guard", "perfect_deflect"):
        grd = pose_crouch(0.0, archetype) if action_name == "block_low" else pose_neutral_guard(-0.06, 0.0, archetype)
        grd["upper_arm_r"] = {"rot": (-22.0, -72.0, 26.0)}
        grd["forearm_r"] = {"rot": (0.0, -82.0, 24.0)}
        grd["upper_arm_l"] = {"rot": (22.0, -70.0, -22.0)}
        grd["forearm_l"] = {"rot": (0.0, -82.0, -20.0)}
        return [
            (0, grd),
            (max(1, total_frames // 2), grd),
            (total_frames, grd),
        ]

    # Default standing strike / special / super
    antic = pose_5hp_windup(archetype)
    strike = pose_5hp_impact(smear_on=False, archetype=archetype)
    if category in ("SUPER_L1", "SUPER_L2", "SUPER_L3", "OVERCLOCK_SPECIAL"):
        strike["siege_piston_r"] = {"loc": (0.11, 0.0, 0.0)}
    return [
        (0, pose_neutral_guard(0.0, 0.0, archetype)),
        (max(1, startup - 2), antic),
        (startup, strike),
        (min(total_frames, startup + active), strike),
        (total_frames, pose_neutral_guard(0.0, 0.0, archetype)),
    ]


def bake_action(
    arm_obj: bpy.types.Object,
    action_name: str,
    total_frames: int,
    keyframes: list[tuple[int, dict]],
) -> bpy.types.Action:
    act = bpy.data.actions.new(name=action_name)
    arm_obj.animation_data_create()
    arm_obj.animation_data.action = act

    # Clamp and deduplicate frame numbers strictly within [0, total_frames]
    by_frame: dict[int, dict] = {}
    for f, pose in keyframes:
        cf = max(0, min(total_frames, int(f)))
        by_frame[cf] = pose
    if 0 not in by_frame:
        by_frame[0] = keyframes[0][1]
    if total_frames not in by_frame:
        by_frame[total_frames] = keyframes[-1][1]

    for f in sorted(by_frame.keys()):
        apply_pose_dict(arm_obj, by_frame[f])
        keyframe_all_bones(arm_obj, f)

    set_action_stepped_constant(act)
    return act


def inject_glb_frame_sync_extras(
    glb_path: Path,
    clip_name: str,
    startup: int,
    active: int,
    recovery: int,
    total_frames: int,
) -> None:
    """Embed exact `extras.exoshell_frame_sync` metadata into a GLB JSON chunk for 0-frame audit."""
    raw = glb_path.read_bytes()
    if len(raw) < 20 or raw[:4] != b"glTF":
        return
    json_len, json_type = struct.unpack_from("<II", raw, 12)
    if json_type != 0x4E4F534A:
        return
    doc = json.loads(raw[20 : 20 + json_len].decode("utf-8"))
    rest = raw[20 + json_len :]

    anims = doc.get("animations", [])
    if anims:
        anims[0].setdefault("extras", {})["exoshell_frame_sync"] = {
            "clip_name": clip_name,
            "fps": FPS,
            "interpolation": "STEP",
            "startup_frames": startup,
            "active_frames": active,
            "recovery_frames": recovery,
            "total_frames": total_frames,
        }

    new_json = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    pad = (4 - (len(new_json) % 4)) % 4
    new_json += b" " * pad
    total_len = 12 + 8 + len(new_json) + len(rest)
    header = struct.pack("<4sII", b"glTF", 2, total_len)
    chunk_hdr = struct.pack("<II", len(new_json), 0x4E4F534A)
    glb_path.write_bytes(header + chunk_hdr + new_json + rest)


def export_glb(filepath: Path, export_animations: bool = True, selected_only: bool = False) -> None:
    filepath.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=str(filepath),
        export_format="GLB",
        export_yup=True,
        use_selection=selected_only,
        export_apply=False,
        export_materials="EXPORT",
        export_texcoords=True,
        export_normals=True,
        export_skins=True,
        export_animations=export_animations,
        export_frame_range=True,
        export_frame_step=1,
        export_force_sampling=False,
        export_nla_strips=True,
        export_optimize_animation_size=False,
    )


def clear_nla_tracks(arm_obj: bpy.types.Object) -> None:
    if arm_obj.animation_data is None:
        return
    tracks = arm_obj.animation_data.nla_tracks
    while len(tracks) > 0:
        tracks.remove(tracks[0])


def main() -> None:
    # Clean scene
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = FPS
    scene.render.fps_base = 1.0

    col = scene.collection
    moves = parse_vex09_move_frames(FIGHTER_YAML)
    manifest = json.loads(MANIFEST_JSON.read_text(encoding="utf-8"))
    all_actions: list[str] = list(manifest.get("actions", {}).keys())

    # 1. Build articulated skeleton & stylized L2.5 hard-surface geometry
    arm_obj = build_vex09_armature(col)
    mesh_parts = build_vex09_geometry(arm_obj, col)

    total_tris = sum(len(o.data.polygons) for o in mesh_parts)
    bone_count = len(arm_obj.data.bones)
    print(f"[build_vex09_l25_rig] Built VEX-09 L2.5 rig: {total_tris} tris, {bone_count} bones, {len(mesh_parts)} sub-assemblies")
    assert total_tris <= 45000, f"Tri budget exceeded: {total_tris} > 45000"
    assert bone_count <= 96, f"Bone budget exceeded: {bone_count} > 96"

    # 2. Export individual 1:1 frame-synced stepped 60 FPS clips for every action in asset_manifest.json
    ANIMS_DIR.mkdir(parents=True, exist_ok=True)
    showcase_baked: dict[str, tuple[bpy.types.Action, int]] = {}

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
            total_f = UNIVERSAL_CLIP_FRAMES.get(act_name, 24)
            startup, active, recovery = 0, total_f, 0
            cat, hh = "UNIVERSAL", "NONE"

        kfs = build_clip_keyframes(act_name, total_f, startup, active, cat, hh)
        act = bake_action(arm_obj, act_name, total_f, kfs)

        # Clear any existing NLA tracks so each individual clip GLB contains only this action
        clear_nla_tracks(arm_obj)
        track = arm_obj.animation_data.nla_tracks.new()
        track.name = act_name
        track.strips.new(act_name, 0, act)
        arm_obj.animation_data.action = None

        scene.frame_start = 0
        scene.frame_end = total_f

        # Select armature only for compact skeleton-animation clips (fast + tiny + Godot AnimationLibrary compatible)
        bpy.ops.object.select_all(action="DESELECT")
        arm_obj.select_set(True)
        bpy.context.view_layer.objects.active = arm_obj

        clip_path = ANIMS_DIR / f"{act_name}.glb"
        export_glb(clip_path, export_animations=True, selected_only=True)
        inject_glb_frame_sync_extras(clip_path, act_name, startup, active, recovery, total_f)

        if act_name in SHOWCASE_CLIPS:
            showcase_baked[act_name] = (act, total_f)
        else:
            # Free non-showcase actions from memory after exporting their individual clip
            bpy.data.actions.remove(act)

    # Also export `walk_f.glb` alias for convenience matching prompt shorthand
    walk_fwd_src = ANIMS_DIR / "walk_forward.glb"
    if walk_fwd_src.exists():
        (ANIMS_DIR / "walk_f.glb").write_bytes(walk_fwd_src.read_bytes())

    # 3. Assemble the master hero rig GLB (`vex_09_l25.glb`) with ALL 10 showcase NLA clips embedded!
    clear_nla_tracks(arm_obj)
    arm_obj.animation_data.action = None
    max_showcase_f = 0
    for clip_name in SHOWCASE_CLIPS:
        act, total_f = showcase_baked[clip_name]
        track = arm_obj.animation_data.nla_tracks.new()
        track.name = clip_name
        strip = track.strips.new(clip_name, 0, act)
        strip.name = clip_name
        max_showcase_f = max(max_showcase_f, total_f)

    # Set idle as default rest pose on frame 0
    apply_pose_dict(arm_obj, pose_neutral_guard())
    scene.frame_start = 0
    scene.frame_end = max_showcase_f

    bpy.ops.object.select_all(action="SELECT")
    bpy.context.view_layer.objects.active = arm_obj
    export_glb(RIG_GLB_PATH, export_animations=True, selected_only=False)

    print(
        f"[build_vex09_l25_rig] DONE: {RIG_GLB_PATH.relative_to(REPO_ROOT)} "
        f"({RIG_GLB_PATH.stat().st_size // 1024} KB, {total_tris} tris, {bone_count} bones, "
        f"{len(SHOWCASE_CLIPS)} embedded showcase clips, {len(all_actions)} individual 1:1 anim GLBs)"
    )


if __name__ == "__main__":
    main()
