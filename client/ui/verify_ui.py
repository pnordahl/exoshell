#!/usr/bin/env python3
"""EXOSHELL WS6 UI Verification & Day-1 Console-Readiness Auditor.

Validates `/client/ui/` without requiring a live Godot editor binary:
1. Parses `scenes/match_hud.tscn` and validates header load_steps, ext_resources,
   sub_resources, node parent hierarchy, and every `@onready` node path in `match_hud.gd`.
2. Verifies 100% Gamepad Focus Navigation: every interactive Control in `match_hud.tscn`
   defines explicit `focus_neighbor_top`, `focus_neighbor_bottom`, `focus_neighbor_left`,
   and `focus_neighbor_right` pointing to valid focusable Controls, with full reachability
   inside each menu group and `grab_focus()` invoked on init and pause menu open.
3. Enforces Unified InputMap Abstraction across all `/client/ui/scripts/*.gd`:
   ZERO raw mouse position/button polling and ZERO hardcoded keyboard scancode polling.
4. Validates `project.godot` main scene & InputMap definitions, plus mock telemetry parity
   against `/contracts/mocks/sample_frame_snapshot.json`.
"""

from __future__ import annotations

import json
import posixpath
import re
import sys
from pathlib import Path
from typing import Dict, List, Set, Tuple

UI_ROOT = Path(__file__).resolve().parent
REPO_ROOT = UI_ROOT.parent.parent
SCENE_PATH = UI_ROOT / "scenes" / "match_hud.tscn"
HUD_SCRIPT_PATH = UI_ROOT / "scripts" / "match_hud.gd"
CLIENT_ROOT = UI_ROOT.parent
PROJECT_PATH = CLIENT_ROOT / "project.godot"
MOCK_SNAPSHOT_PATH = REPO_ROOT / "contracts" / "mocks" / "sample_frame_snapshot.json"

INTERACTIVE_CONTROL_TYPES = {
    "Button",
    "CheckButton",
    "CheckBox",
    "OptionButton",
    "TextureButton",
    "MenuButton",
    "LinkButton",
    "HSlider",
    "VSlider",
    "SpinBox",
    "LineEdit",
    "TextEdit",
    "CodeEdit",
    "TabBar",
    "ItemList",
    "Tree",
}

FOCUS_NEIGHBOR_PROPS = (
    "focus_neighbor_top",
    "focus_neighbor_bottom",
    "focus_neighbor_left",
    "focus_neighbor_right",
)

FORBIDDEN_INPUT_PATTERNS: List[Tuple[str, str]] = [
    (r"\bget_mouse_position\s*\(", "raw mouse position polling"),
    (r"\bget_global_mouse_position\s*\(", "raw global mouse position polling"),
    (r"\bget_local_mouse_position\s*\(", "raw local mouse position polling"),
    (r"\bis_mouse_button_pressed\s*\(", "raw mouse button polling"),
    (r"\bInputEventMouse\w*", "raw mouse input event handling"),
    (r"\bMOUSE_BUTTON_\w+", "hardcoded mouse button constant"),
    (r"\bwarp_mouse\s*\(", "pointer mouse warping"),
    (r"\bis_key_pressed\s*\(", "hardcoded keyboard key polling"),
    (r"\bis_physical_key_pressed\s*\(", "hardcoded physical key polling"),
    (r"\bis_key_label_pressed\s*\(", "hardcoded key label polling"),
    (r"\bInputEventKey\b", "raw keyboard event handling"),
    (r"\bKEY_[A-Z0-9_]+\b", "hardcoded KEY_* scancode constant"),
    (r"\bphysical_keycode\b", "hardcoded physical_keycode check"),
    (r"\bkeycode\b", "hardcoded keycode check"),
    (r"\bscancode\b", "hardcoded scancode check"),
]


class SceneNode:
    def __init__(self, name: str, node_type: str, parent: str | None, full_path: str) -> None:
        self.name = name
        self.node_type = node_type
        self.parent = parent
        self.full_path = full_path
        self.props: Dict[str, str] = {}


def parse_tscn(path: Path) -> Tuple[int, Dict[str, Dict[str, str]], Set[str], Dict[str, SceneNode], List[str]]:
    errors: List[str] = []
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()

    load_steps = 0
    ext_resources: Dict[str, Dict[str, str]] = {}
    sub_resources: Set[str] = set()
    nodes: Dict[str, SceneNode] = {}
    current_node: SceneNode | None = None

    header_re = re.compile(r'^\[gd_scene\s+load_steps=(\d+)\s+format=3\]$')
    ext_re = re.compile(r'^\[ext_resource\s+type="([^"]+)"\s+path="([^"]+)"\s+id="([^"]+)"\]$')
    sub_re = re.compile(r'^\[sub_resource\s+type="([^"]+)"\s+id="([^"]+)"\]$')
    node_re = re.compile(r'^\[node\s+name="([^"]+)"\s+type="([^"]+)"(?:\s+parent="([^"]+)")?\]$')
    prop_re = re.compile(r'^([A-Za-z0-9_/]+)\s*=\s*(.+)$')

    if not lines:
        return 0, ext_resources, sub_resources, nodes, [f"{path}: empty scene file"]

    m_head = header_re.match(lines[0].strip())
    if not m_head:
        errors.append(f"{path}:1: invalid [gd_scene] header: {lines[0]!r}")
    else:
        load_steps = int(m_head.group(1))

    for lineno, raw_line in enumerate(lines[1:], start=2):
        line = raw_line.strip()
        if not line or line.startswith(";"):
            continue
        if line.startswith("["):
            current_node = None
            m_ext = ext_re.match(line)
            if m_ext:
                ext_type, ext_path, ext_id = m_ext.groups()
                ext_resources[ext_id] = {"type": ext_type, "path": ext_path}
                continue
            m_sub = sub_re.match(line)
            if m_sub:
                _sub_type, sub_id = m_sub.groups()
                sub_resources.add(sub_id)
                continue
            m_node = node_re.match(line)
            if m_node:
                name, node_type, parent = m_node.groups()
                if parent is None:
                    full_path = "."
                elif parent == ".":
                    full_path = name
                else:
                    if parent not in nodes:
                        errors.append(f"{path}:{lineno}: node {name!r} references missing parent {parent!r}")
                    full_path = f"{parent}/{name}"
                if full_path in nodes:
                    errors.append(f"{path}:{lineno}: duplicate node path {full_path!r}")
                current_node = SceneNode(name, node_type, parent, full_path)
                nodes[full_path] = current_node
                continue
            errors.append(f"{path}:{lineno}: unrecognized section header: {line}")
        elif current_node is not None:
            m_prop = prop_re.match(line)
            if m_prop:
                key, val = m_prop.groups()
                current_node.props[key] = val
                for ref in re.findall(r'ExtResource\("([^"]+)"\)', val):
                    if ref not in ext_resources:
                        errors.append(f"{path}:{lineno}: unknown ExtResource({ref!r})")
                for ref in re.findall(r'SubResource\("([^"]+)"\)', val):
                    if ref not in sub_resources:
                        errors.append(f"{path}:{lineno}: unknown SubResource({ref!r})")

    expected_steps = len(ext_resources) + len(sub_resources) + 1
    if load_steps != expected_steps:
        errors.append(
            f"{path}: load_steps={load_steps} does not match expected {expected_steps} "
            f"({len(ext_resources)} ext + {len(sub_resources)} sub + 1)"
        )

    for ext_id, meta in ext_resources.items():
        res_path = meta["path"]
        if res_path.startswith("res://"):
            disk_path = CLIENT_ROOT / res_path.removeprefix("res://")
            if not disk_path.is_file():
                errors.append(f"{path}: ext_resource {ext_id!r} missing on disk: {disk_path}")

    return load_steps, ext_resources, sub_resources, nodes, errors


def resolve_node_path(base_path: str, raw_node_path: str) -> str:
    m = re.match(r'^NodePath\("([^"]+)"\)$', raw_node_path.strip())
    if not m:
        return ""
    rel = m.group(1)
    if rel == ".":
        return base_path
    if rel.startswith("/"):
        return rel.lstrip("/")
    joined = posixpath.normpath(posixpath.join(base_path, rel))
    return joined


def verify_focus_navigation(nodes: Dict[str, SceneNode]) -> Tuple[int, List[str]]:
    errors: List[str] = []
    interactive_nodes: List[SceneNode] = [
        node for node in nodes.values() if node.node_type in INTERACTIVE_CONTROL_TYPES
    ]
    if not interactive_nodes:
        return 0, ["No interactive Controls found in match_hud.tscn"]

    # Group interactive controls by parent container to verify focus connectivity.
    groups: Dict[str, List[SceneNode]] = {}
    for node in interactive_nodes:
        groups.setdefault(node.parent or ".", []).append(node)
        if node.props.get("focus_mode") != "2":
            errors.append(f"{node.full_path}: missing explicit focus_mode = 2 (FOCUS_ALL)")
        for prop in FOCUS_NEIGHBOR_PROPS:
            if prop not in node.props:
                errors.append(f"{node.full_path}: missing required {prop}")
                continue
            target_path = resolve_node_path(node.full_path, node.props[prop])
            if not target_path or target_path not in nodes:
                errors.append(
                    f"{node.full_path}: {prop} = {node.props[prop]} resolves to missing node {target_path!r}"
                )
                continue
            target_node = nodes[target_path]
            if target_node.node_type not in INTERACTIVE_CONTROL_TYPES:
                errors.append(
                    f"{node.full_path}: {prop} targets non-interactive node {target_path!r} ({target_node.node_type})"
                )

    for parent_path, members in groups.items():
        if len(members) <= 1:
            continue
        member_paths = {m.full_path for m in members}
        start = members[0].full_path
        visited: Set[str] = set()
        stack = [start]
        while stack:
            cur = stack.pop()
            if cur in visited:
                continue
            visited.add(cur)
            cur_node = nodes[cur]
            for prop in FOCUS_NEIGHBOR_PROPS:
                if prop in cur_node.props:
                    nxt = resolve_node_path(cur, cur_node.props[prop])
                    if nxt in member_paths and nxt not in visited:
                        stack.append(nxt)
        unreachable = sorted(member_paths - visited)
        if unreachable:
            errors.append(
                f"Focus group under {parent_path!r} has unreachable controls from {start!r}: {unreachable}"
            )

    return len(interactive_nodes), errors


def verify_gdscripts(nodes: Dict[str, SceneNode]) -> List[str]:
    errors: List[str] = []
    scripts = sorted((UI_ROOT / "scripts").glob("*.gd"))
    if not scripts:
        return ["No .gd scripts found in client/ui/scripts/"]

    onready_re = re.compile(r'@onready\s+var\s+\w+\s*:\s*([A-Za-z0-9_]+)\s*=\s*\$([^\s]+)')
    godot3_connect_re = re.compile(r'\.connect\s*\(\s*"[^"]+"\s*,')

    for script_path in scripts:
        content = script_path.read_text(encoding="utf-8")
        for lineno, line in enumerate(content.splitlines(), start=1):
            code = line.split("#", 1)[0]
            if not code.strip():
                continue
            for pattern, desc in FORBIDDEN_INPUT_PATTERNS:
                if re.search(pattern, code):
                    errors.append(f"{script_path.name}:{lineno}: forbidden {desc}: {code.strip()}")
            if godot3_connect_re.search(code):
                errors.append(f"{script_path.name}:{lineno}: Godot 3 signal syntax detected: {code.strip()}")

        # Verify consistent tab-based indentation (Godot 4 rejects mixed tabs/spaces)
        for lineno, raw_line in enumerate(content.splitlines(), start=1):
            if not raw_line.strip():
                continue
            lead = raw_line[: len(raw_line) - len(raw_line.lstrip(" \t"))]
            if " " in lead and "\t" in lead:
                errors.append(f"{script_path.name}:{lineno}: mixed tabs and spaces in indentation")

        # Bracket/paren balance sanity check (ignoring string literals and comments)
        stripped = re.sub(r'"(?:\\.|[^"\\])*"', '""', content)
        stripped = "\n".join(l.split("#", 1)[0] for l in stripped.splitlines())
        for open_c, close_c in (("(", ")"), ("[", "]"), ("{", "}")):
            if stripped.count(open_c) != stripped.count(close_c):
                errors.append(
                    f"{script_path.name}: unbalanced {open_c}{close_c} "
                    f"({stripped.count(open_c)} vs {stripped.count(close_c)})"
                )

    hud_src = HUD_SCRIPT_PATH.read_text(encoding="utf-8")
    grab_focus_count = len(re.findall(r'\.grab_focus\s*\(\s*\)', hud_src))
    if grab_focus_count < 2:
        errors.append(
            f"match_hud.gd: expected grab_focus() on both initial load and menu open/close (found {grab_focus_count})"
        )

    for lineno, line in enumerate(hud_src.splitlines(), start=1):
        m = onready_re.search(line)
        if m:
            declared_type, node_path = m.groups()
            if node_path not in nodes:
                errors.append(f"match_hud.gd:{lineno}: @onready ${node_path} missing in match_hud.tscn")
            else:
                scene_type = nodes[node_path].node_type
                if declared_type != scene_type and not (
                    declared_type in ("FrameMeterStrip", "FrameMeterStripScript") and scene_type == "Control"
                ):
                    errors.append(
                        f"match_hud.gd:{lineno}: @onready ${node_path} type mismatch "
                        f"(script={declared_type}, scene={scene_type})"
                    )

    return errors


def verify_phase1_hud_structure(nodes: Dict[str, SceneNode]) -> List[str]:
    errors: List[str] = []
    required_nodes = [
        "TopBar/P1Panel/P1HealthStack/P1HealthBar",
        "TopBar/P1Panel/P1HealthStack/P1DamageTrailBar",
        "TopBar/P2Panel/P2HealthStack/P2HealthBar",
        "TopBar/P2Panel/P2HealthStack/P2DamageTrailBar",
        "TopBar/P1Panel/P1HeaderRow/P1RoundPips/P1RoundPip1",
        "TopBar/P1Panel/P1HeaderRow/P1RoundPips/P1RoundPip2",
        "TopBar/P2Panel/P2HeaderRow/P2RoundPips/P2RoundPip1",
        "TopBar/P2Panel/P2HeaderRow/P2RoundPips/P2RoundPip2",
        "TopBar/P1Panel/P1OverclockSection/P1MeltdownBar",
        "TopBar/P2Panel/P2OverclockSection/P2MeltdownBar",
        "TopBar/CenterClockPanel/ClockVBox/RoundTimerLabel",
        "CalloutsLayer/P1CombatTelemetry/P1ComboLabel",
        "CalloutsLayer/P1CombatTelemetry/P1CalloutLabel",
        "CalloutsLayer/P2CombatTelemetry/P2ComboLabel",
        "CalloutsLayer/P2CombatTelemetry/P2CalloutLabel",
        "CalloutsLayer/MatchStatusBanner",
        "BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverridePartialBar",
        "BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverridePartialBar",
        "TrainingFrameMeter/MeterVBox/FrameMeterStrip",
        "PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/ResumeButton",
        "PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseQuitButton",
    ]
    for p in ("P1", "P2"):
        for c in range(6):
            required_nodes.append(f"TopBar/{p}Panel/{p}OverclockSection/{p}OverclockCells/Cell{c}")
        for s in range(3):
            required_nodes.append(f"BottomOverrideRow/{p}OverridePanel/{p}OverrideVBox/{p}OverrideStocks/Stock{s}")
        for lv in ("Lv1ReadyLabel", "Lv2ReadyLabel", "Lv3ReadyLabel"):
            required_nodes.append(f"BottomOverrideRow/{p}OverridePanel/{p}OverrideVBox/{p}OverrideLevelRow/{lv}")

    for path in required_nodes:
        if path not in nodes:
            errors.append(f"match_hud.tscn: missing required Phase 1 HUD node {path!r}")
    return errors


def verify_project_and_mock() -> List[str]:
    errors: List[str] = []
    project_text = PROJECT_PATH.read_text(encoding="utf-8")
    if 'run/main_scene="res://scenes/main_match.tscn"' not in project_text:
        errors.append("project.godot: run/main_scene must point to res://scenes/main_match.tscn")

    for action in ("ui_pause", "ui_reset_training", "ui_toggle_hitboxes", "ui_toggle_frame_meter"):
        if f"{action}={{" not in project_text:
            errors.append(f"project.godot: missing InputMap action {action!r}")

    if not MOCK_SNAPSHOT_PATH.is_file():
        errors.append(f"Missing mock snapshot: {MOCK_SNAPSHOT_PATH}")
        return errors

    mock = json.loads(MOCK_SNAPSHOT_PATH.read_text(encoding="utf-8"))
    fighters = mock.get("fighters", [])
    if len(fighters) != 2:
        errors.append(f"sample_frame_snapshot.json: expected 2 fighters, got {len(fighters)}")
    else:
        for i, f in enumerate(fighters):
            oc = int(f["overclock_millicells"])
            pen = int(f["override_millistocks"])
            if not (0 <= oc <= 6000):
                errors.append(f"mock fighter[{i}] overclock_millicells out of range: {oc}")
            if not (0 <= pen <= 3000):
                errors.append(f"mock fighter[{i}] override_millistocks out of range: {pen}")
        # Check derived HUD metrics on the frozen Phase 0 mock fixture
        timer_sec = int(mock["round_timer_frames"]) // 60
        if timer_sec != 95:
            errors.append(f"sample_frame_snapshot.json: expected 95s timer, got {timer_sec}")
        if int(fighters[0]["overclock_millicells"]) // 1000 != 4:
            errors.append("sample_frame_snapshot.json: expected P1 4 full Overclock cells")
        if int(fighters[0]["override_millistocks"]) // 1000 != 1:
            errors.append("sample_frame_snapshot.json: expected P1 1 full Override stock (LV1 ready)")
        if int(fighters[1]["override_millistocks"]) // 1000 != 2:
            errors.append("sample_frame_snapshot.json: expected P2 2 full Override stocks (LV2 ready)")

    return errors


def main() -> int:
    all_errors: List[str] = []

    load_steps, ext_res, sub_res, nodes, scene_errors = parse_tscn(SCENE_PATH)
    all_errors.extend(scene_errors)
    all_errors.extend(verify_phase1_hud_structure(nodes))

    interactive_count, focus_errors = verify_focus_navigation(nodes)
    all_errors.extend(focus_errors)

    script_errors = verify_gdscripts(nodes)
    all_errors.extend(script_errors)

    project_errors = verify_project_and_mock()
    all_errors.extend(project_errors)

    if all_errors:
        print("EXOSHELL WS6 UI Verification FAILED:")
        for err in all_errors:
            print(f"  [ERROR] {err}")
        return 1

    print("EXOSHELL WS6 UI Verification PASSED:")
    print(f"  - Scene: {SCENE_PATH.relative_to(REPO_ROOT)} (load_steps={load_steps}, ext={len(ext_res)}, sub={len(sub_res)}, nodes={len(nodes)})")
    print(f"  - Gamepad Focus Navigation: {interactive_count}/{interactive_count} interactive Controls define all 4 explicit focus_neighbor_* paths & are reachable")
    print("  - Unified InputMap Audit: 0 raw mouse polling calls, 0 hardcoded keyboard scancodes")
    print("  - @onready bindings & mock FrameSnapshot telemetry parity: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
