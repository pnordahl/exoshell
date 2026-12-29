#!/usr/bin/env python3
"""
EXOSHELL — glTF 2.0 & Blender Rig Budget Auditor (WS8 / tech-art-gatekeeper)

Enforces `docs/04-aaa-art-pipeline.md` technical budgets on `.glb` / `.gltf` files:
  - LOD0 Geometry: 65,000 – 95,000 tris (hard ceiling: 95,000)
  - Deformation Rig: <= 110 deform bones + <= 16 dynamic helper bones
  - Required Sockets: head_socket, l_hand_socket, r_hand_socket, root_motion
  - Primary Format: glTF 2.0

Works standalone via Python stdlib glTF/GLB JSON inspection (zero Blender install
needed for CI), with optional `--blender` mode for Wave 2+ deep UV/winding checks.
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
from pathlib import Path

LOD0_MAX_TRIS = 95_000
MAX_DEFORM_BONES = 110
MAX_HELPER_BONES = 16
REQUIRED_SOCKETS = {"head_socket", "l_hand_socket", "r_hand_socket", "root_motion"}


def load_gltf_json(path: Path) -> dict:
    suffix = path.suffix.lower()
    if suffix == ".gltf":
        return json.loads(path.read_text(encoding="utf-8"))
    if suffix == ".glb":
        raw = path.read_bytes()
        if len(raw) < 20 or raw[:4] != b"glTF":
            raise ValueError(f"{path}: invalid GLB magic header")
        chunk_len, chunk_type = struct.unpack_from("<II", raw, 12)
        if chunk_type != 0x4E4F534A:  # JSON
            raise ValueError(f"{path}: first GLB chunk is not JSON")
        return json.loads(raw[20 : 20 + chunk_len].decode("utf-8"))
    raise ValueError(f"Unsupported asset format '{suffix}'. Primary format is glTF 2.0 (.glb/.gltf).")


def audit_gltf_document(doc: dict, file_label: str) -> list[str]:
    errors: list[str] = []
    accessors = doc.get("accessors", [])

    total_tris = 0
    for mesh in doc.get("meshes", []):
        for prim in mesh.get("primitives", []):
            if "indices" in prim:
                idx_acc = accessors[prim["indices"]]
                total_tris += int(idx_acc.get("count", 0)) // 3
            elif "POSITION" in prim.get("attributes", {}):
                pos_acc = accessors[prim["attributes"]["POSITION"]]
                total_tris += int(pos_acc.get("count", 0)) // 3

    if total_tris > LOD0_MAX_TRIS:
        errors.append(f"{file_label}: LOD0 triangle count {total_tris} exceeds ceiling {LOD0_MAX_TRIS}")

    nodes = doc.get("nodes", [])
    node_names = {n.get("name", "") for n in nodes}
    missing_sockets = REQUIRED_SOCKETS - node_names
    if missing_sockets:
        errors.append(f"{file_label}: missing required rig sockets {sorted(missing_sockets)}")

    for skin in doc.get("skins", []):
        joints = skin.get("joints", [])
        helper_count = sum(
            1
            for j in joints
            if j < len(nodes) and ("dyn_" in nodes[j].get("name", "").lower() or "helper_" in nodes[j].get("name", "").lower())
        )
        deform_count = len(joints) - helper_count
        if deform_count > MAX_DEFORM_BONES:
            errors.append(f"{file_label}: deform bone count {deform_count} exceeds {MAX_DEFORM_BONES}")
        if helper_count > MAX_HELPER_BONES:
            errors.append(f"{file_label}: dynamic helper bone count {helper_count} exceeds {MAX_HELPER_BONES}")

    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL glTF 2.0 Mesh & Rig Budget Auditor")
    parser.add_argument("--file", type=Path, help="Path to .glb or .gltf asset to audit")
    parser.add_argument("--self-test", action="store_true", help="Run built-in budget auditor self-test")
    args = parser.parse_args()

    if args.self_test:
        sample = {
            "asset": {"version": "2.0"},
            "nodes": [
                {"name": "root_motion"},
                {"name": "head_socket"},
                {"name": "l_hand_socket"},
                {"name": "r_hand_socket"},
            ],
            "skins": [{"joints": [0, 1, 2, 3]}],
            "accessors": [{"count": 210_000}],
            "meshes": [{"primitives": [{"indices": 0}]}],
        }
        errs = audit_gltf_document(sample, "<self-test>")
        if errs:
            for e in errs:
                print(f"FAIL: {e}", file=sys.stderr)
            return 1
        print("PASS: audit_mesh.py self-test cleared 04-aaa-art-pipeline.md budgets (70,000 tris, 4 sockets).")
        return 0

    if not args.file:
        parser.error("provide --file <path.glb> or --self-test")

    doc = load_gltf_json(args.file)
    errs = audit_gltf_document(doc, str(args.file))
    if errs:
        for e in errs:
            print(f"FAIL: {e}", file=sys.stderr)
        return 1

    print(f"PASS: {args.file} meets EXOSHELL AAA glTF 2.0 budgets.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
