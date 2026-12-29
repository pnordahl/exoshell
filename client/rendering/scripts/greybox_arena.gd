extends Node3D

## WS4 Phase 0 Greybox Arena Driver.
## Consumes immutable `FrameSnapshot` mocks (or live `PenanceSimBridge` when compiled)
## and translates Q16.16 fixed-point positions strictly at the visual boundary.

const FIXED_ONE := 65536.0
const MOCK_REL_PATH := "../../contracts/mocks/sample_frame_snapshot.json"

@onready var fighter_p1: MeshInstance3D = $FighterP1_L0
@onready var fighter_p2: MeshInstance3D = $FighterP2_L0
@onready var combat_camera: Camera3D = $CombatCamera

var latest_snapshot: Dictionary = {}

func _ready() -> void:
	load_mock_snapshot()

func _resolve_mock_path() -> String:
	return ProjectSettings.globalize_path("res://").path_join(MOCK_REL_PATH).simplify_path()

func load_mock_snapshot() -> void:
	var mock_path := _resolve_mock_path()
	if not FileAccess.file_exists(mock_path):
		push_warning("Mock FrameSnapshot not found: %s" % mock_path)
		return
	var raw := FileAccess.get_file_as_string(mock_path)
	var parsed: Variant = JSON.parse_string(raw)
	if parsed is Dictionary:
		latest_snapshot = parsed
		apply_snapshot(latest_snapshot)

func apply_snapshot(snapshot: Dictionary) -> void:
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	var p1_pos: Dictionary = fighters[0].get("position", {"x": 0, "y": 0})
	var p2_pos: Dictionary = fighters[1].get("position", {"x": 0, "y": 0})

	var x1 := float(p1_pos.get("x", 0)) / FIXED_ONE
	var y1 := float(p1_pos.get("y", 0)) / FIXED_ONE
	var x2 := float(p2_pos.get("x", 0)) / FIXED_ONE
	var y2 := float(p2_pos.get("y", 0)) / FIXED_ONE

	fighter_p1.position = Vector3(x1, y1 + 0.9, 0.0)
	fighter_p2.position = Vector3(x2, y2 + 1.0, 0.0)

	# Center 2.5D camera horizontally on fighter midpoint within arena bounds.
	var mid_x := clampf((x1 + x2) * 0.5, -4.5, 4.5)
	combat_camera.position.x = mid_x

func poll_p1_input_bitmask() -> int:
	# Unified InputMap polling only (Day-1 Console Readiness Rule).
	var bits := 0
	if Input.is_action_pressed("p1_up"): bits |= (1 << 0)
	if Input.is_action_pressed("p1_down"): bits |= (1 << 1)
	if Input.is_action_pressed("p1_left"): bits |= (1 << 2)
	if Input.is_action_pressed("p1_right"): bits |= (1 << 3)
	if Input.is_action_pressed("p1_lp"): bits |= (1 << 4)
	if Input.is_action_pressed("p1_mp"): bits |= (1 << 5)
	if Input.is_action_pressed("p1_hp"): bits |= (1 << 6)
	if Input.is_action_pressed("p1_lk"): bits |= (1 << 7)
	if Input.is_action_pressed("p1_mk"): bits |= (1 << 8)
	if Input.is_action_pressed("p1_hk"): bits |= (1 << 9)
	if Input.is_action_pressed("p1_macro_throw"): bits |= (1 << 10)
	if Input.is_action_pressed("p1_macro_parry"): bits |= (1 << 11)
	if Input.is_action_pressed("p1_macro_breach"): bits |= (1 << 12)
	return bits
