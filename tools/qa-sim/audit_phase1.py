#!/usr/bin/env python3
"""
EXOSHELL — Phase 1 Rules & Determinism Auditor (WS7)

Audits repository invariants from `/.agents/rules.md`:
1. Zero float leakage and zero banned non-deterministic APIs in
   `contracts/exoshell-contracts/` and `packages/sim-core/` (+ no HashMap/HashSet in `packages/netcode/`).
2. Zero Node.js/npm tooling introduced in the monorepo.
3. Day-1 Console Readiness in `client/rendering/` and `client/ui/`:
   - No raw mouse polling or hardcoded keyboard scancodes in GDScript.
   - Explicit gamepad focus neighbors (`focus_neighbor_*`) and `grab_focus()` in `client/ui/`.
4. 100% `SfxCueId` coverage in `client/audio/` (Rust + GDScript).
5. `AssetManifest` indirection (no hardcoded media file paths in combat/gameplay scripts).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]


def strip_rust_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def strip_gd_comments(text: str) -> str:
    return re.sub(r"#[^\n]*", "", text)


def extract_sfx_cues() -> list[str]:
    contracts_lib = (REPO_ROOT / "contracts" / "exoshell-contracts" / "src" / "lib.rs").read_text(
        encoding="utf-8"
    )
    m = re.search(r"pub enum SfxCueId\s*\{(.*?)\}", contracts_lib, flags=re.S)
    if not m:
        raise RuntimeError("Could not locate `pub enum SfxCueId` in exoshell-contracts")
    body = strip_rust_comments(m.group(1))
    return re.findall(r"\b([A-Z][A-Za-z0-9_]*)\s*=\s*\d+", body)


def audit_determinism_crates(errors: list[str]) -> None:
    zero_float_crates = [
        REPO_ROOT / "contracts" / "exoshell-contracts",
        REPO_ROOT / "packages" / "sim-core",
    ]
    banned_tokens = [
        (r"\bf32\b", "f32 float type"),
        (r"\bf64\b", "f64 float type"),
        (r"\bHashMap\b", "non-deterministic HashMap"),
        (r"\bHashSet\b", "non-deterministic HashSet"),
        (r"\bSystemTime\b", "wall-clock SystemTime"),
        (r"\bInstant\b", "wall-clock Instant"),
        (r"\bthread_rng\b", "OS thread_rng"),
        (r"\bgetrandom\b", "OS getrandom"),
    ]
    for crate_dir in zero_float_crates:
        lib_rs = crate_dir / "src" / "lib.rs"
        lib_text = lib_rs.read_text(encoding="utf-8")
        for attr in ("#![deny(clippy::float_arithmetic)]", "#![deny(clippy::float_cmp)]"):
            if attr not in lib_text:
                errors.append(f"{lib_rs.relative_to(REPO_ROOT)}: missing required `{attr}`")
        for rs in sorted((crate_dir / "src").rglob("*.rs")):
            code = strip_rust_comments(rs.read_text(encoding="utf-8"))
            # Ignore #[cfg(test)] blocks only for Instant timing? Actually rules ban floats everywhere in sim-core/contracts.
            for pat, label in banned_tokens:
                if re.search(pat, code):
                    errors.append(f"{rs.relative_to(REPO_ROOT)}: forbidden `{label}` found")

    # Netcode state paths: no HashMap/HashSet in src/
    netcode_src = REPO_ROOT / "packages" / "netcode" / "src"
    for rs in sorted(netcode_src.rglob("*.rs")):
        code = strip_rust_comments(rs.read_text(encoding="utf-8"))
        for pat, label in ((r"\bHashMap\b", "HashMap"), (r"\bHashSet\b", "HashSet")):
            if re.search(pat, code):
                errors.append(f"{rs.relative_to(REPO_ROOT)}: forbidden `{label}` in netcode")


def audit_no_node_tooling(errors: list[str]) -> None:
    for bad in ("package.json", "package-lock.json", "yarn.lock", "pnpm-lock.yaml"):
        for hit in REPO_ROOT.rglob(bad):
            if ".git" not in hit.parts:
                errors.append(f"Forbidden Node/npm file found: {hit.relative_to(REPO_ROOT)}")


def audit_client_input_and_focus(errors: list[str]) -> None:
    forbidden_gd = [
        (r"\bInput\.is_key_pressed\b", "Input.is_key_pressed"),
        (r"\bInput\.is_physical_key_pressed\b", "Input.is_physical_key_pressed"),
        (r"\bInput\.is_mouse_button_pressed\b", "Input.is_mouse_button_pressed"),
        (r"\bget_mouse_position\b", "get_mouse_position"),
        (r"\bget_global_mouse_position\b", "get_global_mouse_position"),
        (r"\bInputEventMouseButton\b", "InputEventMouseButton"),
        (r"\bInputEventMouseMotion\b", "InputEventMouseMotion"),
        (r"\bInputEventKey\b", "InputEventKey"),
        (r"\bKEY_[A-Z0-9_]+\b", "hardcoded KEY_* scancode"),
        (r"\bphysical_keycode\b", "physical_keycode"),
        (r"\bscancode\b", "scancode"),
    ]
    for sub in ("rendering", "ui", "audio"):
        base = REPO_ROOT / "client" / sub
        if not base.exists():
            continue
        for gd in sorted(base.rglob("*.gd")):
            code = strip_gd_comments(gd.read_text(encoding="utf-8"))
            for pat, label in forbidden_gd:
                if re.search(pat, code):
                    errors.append(f"{gd.relative_to(REPO_ROOT)}: forbidden raw input `{label}`")

    # Verify UI focus neighbors & grab_focus()
    ui_dir = REPO_ROOT / "client" / "ui"
    tscn_files = sorted(ui_dir.rglob("*.tscn"))
    gd_files = sorted(ui_dir.rglob("*.gd"))
    combined_ui = "\n".join(f.read_text(encoding="utf-8") for f in tscn_files + gd_files)
    for req in (
        "focus_neighbor_top",
        "focus_neighbor_bottom",
        "focus_neighbor_left",
        "focus_neighbor_right",
        "grab_focus",
    ):
        if req not in combined_ui:
            errors.append(f"client/ui: missing gamepad navigation primitive `{req}`")

    # Check every interactive Control node in .tscn files defines explicit focus neighbors
    # (either in .tscn or assigned programmatically in .gd).
    interactive_types = ("Button", "CheckButton", "CheckBox", "OptionButton", "HSlider", "VSlider")
    for tscn in tscn_files:
        text = tscn.read_text(encoding="utf-8")
        blocks = re.split(r"(?=\[node )", text)
        for blk in blocks:
            m = re.match(r'\[node name="([^"]+)" type="([^"]+)"', blk)
            if not m:
                continue
            node_name, node_type = m.group(1), m.group(2)
            if node_type in interactive_types:
                has_neighbors_in_tscn = all(
                    prop in blk
                    for prop in (
                        "focus_neighbor_top",
                        "focus_neighbor_bottom",
                        "focus_neighbor_left",
                        "focus_neighbor_right",
                    )
                )
                has_neighbors_in_gd = any(
                    node_name in g.read_text(encoding="utf-8")
                    and "focus_neighbor_" in g.read_text(encoding="utf-8")
                    for g in gd_files
                )
                if not (has_neighbors_in_tscn or has_neighbors_in_gd):
                    errors.append(
                        f"{tscn.relative_to(REPO_ROOT)}: interactive {node_type} '{node_name}' lacks explicit focus_neighbor_* definitions"
                    )


def audit_audio_sfx_coverage(errors: list[str]) -> None:
    cues = extract_sfx_cues()
    audio_dir = REPO_ROOT / "client" / "audio"
    rs_text = "\n".join(
        strip_rust_comments(p.read_text(encoding="utf-8"))
        for p in sorted((audio_dir / "src").rglob("*.rs"))
    )
    gd_files = sorted(audio_dir.rglob("*.gd"))
    gd_text = "\n".join(strip_gd_comments(p.read_text(encoding="utf-8")) for p in gd_files)

    missing_rs = [c for c in cues if not re.search(rf"\bSfxCueId::{c}\b", rs_text)]
    if missing_rs:
        errors.append(f"client/audio Rust missing SfxCueId mappings: {missing_rs}")

    # Check GDScript covers all non-None cues by name or numeric ID
    non_none = [c for c in cues if c != "None"]
    missing_gd = [c for c in non_none if c not in gd_text]
    if missing_gd and gd_files:
        errors.append(f"client/audio GDScript missing SfxCueId profiles: {missing_gd}")


def audit_asset_manifest_indirection(errors: list[str]) -> None:
    hardcoded_media = re.compile(r'res://[^"\']+\.(glb|gltf|wav|ogg|mp3|png|jpg|jpeg|fbx|obj)', re.I)
    for sub in ("rendering", "audio"):
        base = REPO_ROOT / "client" / sub
        if not base.exists():
            continue
        for p in list(base.rglob("*.gd")) + list(base.rglob("*.rs")):
            text = p.read_text(encoding="utf-8")
            code = strip_gd_comments(text) if p.suffix == ".gd" else strip_rust_comments(text)
            hits = hardcoded_media.findall(code)
            if hits:
                errors.append(
                    f"{p.relative_to(REPO_ROOT)}: hardcoded media asset path(s) bypassing AssetManifest ({hits})"
                )


def main() -> int:
    errors: list[str] = []
    audit_determinism_crates(errors)
    audit_no_node_tooling(errors)
    audit_client_input_and_focus(errors)
    audit_audio_sfx_coverage(errors)
    audit_asset_manifest_indirection(errors)

    if errors:
        for err in errors:
            print(f"AUDIT FAIL: {err}", file=sys.stderr)
        print(f"Total audit failures: {len(errors)}", file=sys.stderr)
        return 1

    cues = extract_sfx_cues()
    print(
        f"AUDIT PASS: zero-float & determinism clean | no Node/npm | "
        f"InputMap & gamepad focus clean | {len(cues)}/{len(cues)} SfxCueId coverage | "
        f"AssetManifest indirection clean"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
