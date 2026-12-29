extends Node
class_name PenanceMainMatch

## Milestone M1 Unified Playable Match Controller.
## Composes WS4 (`GreyboxArena` + `PenanceSimBridge`), WS5 (`PenanceSfxBusAdapter`),
## WS6 (`MatchHUD` + Training Frame Meter), WS3 (`data/fighters/*/fighter.yaml`),
## and WS2 (`penance-netcode` live UDP P2P rollback session) into a single 60 FPS loop.
##
## Strictly honors `/.agents/rules.md`:
## - Never mutates simulation state directly; pushes only InputMap-derived bitmasks.
## - Consumes immutable `FrameSnapshot` dictionaries across Arena, HUD, and Audio.
## - Zero raw mouse/keyboard polling (100% unified InputMap & gamepad focus).

const INPUT_UP := 1 << 0
const INPUT_DOWN := 1 << 1
const INPUT_LEFT := 1 << 2
const INPUT_RIGHT := 1 << 3
const INPUT_MACRO_PARRY := 1 << 11

const ACTION_HITSTUN := 9
const ACTION_BLOCK_HIGH := 7
const ACTION_BLOCK_LOW := 8

const FIGHTER_SLUGS := {
	1: "vex-09",
	2: "sister-null",
	3: "kiln-4",
	4: "archivist-kane",
}

@export var p1_fighter_id: int = 1
@export var p2_fighter_id: int = 3

@onready var arena: Node3D = $GreyboxArena
@onready var sfx_adapter: Node = $SfxBusAdapter
@onready var hud: Control = $HudLayer/MatchHUD

var _is_paused: bool = false
var _unpause_grace_frames: int = 0
var _dummy_guard_mode: String = "NONE"
var _guard_after_first_timer: int = 0
var _p2p_active: bool = false
var _p2p_local_player: int = 0
var _p2p_bind_addr: String = ""
var _p2p_remote_addr: String = ""
var _p2p_input_delay: int = 1
var _last_snapshot: Dictionary = {}

func _ready() -> void:
	# MainMatch owns the single authoritative 60 FPS tick loop & HUD owns debug toggles.
	arena.auto_step_simulation = false
	arena.poll_debug_actions = false
	hud.set_combat_focus_isolation(true)

	# Connect WS6 HUD signals to WS4 Arena, WS5 Audio, and Training Dummy state.
	hud.pause_state_changed.connect(_on_pause_state_changed)
	hud.hitbox_overlay_toggled.connect(_on_hitbox_overlay_toggled)
	hud.dummy_guard_mode_changed.connect(_on_dummy_guard_mode_changed)
	hud.reset_positions_requested.connect(_on_reset_positions_requested)
	hud.quit_match_requested.connect(_on_quit_match_requested)

	_parse_p2p_cli_args()
	_initialize_simulation()

func _parse_p2p_cli_args() -> void:
	var args := OS.get_cmdline_user_args()
	for arg in args:
		if arg.begins_with("--p2p-player="):
			_p2p_local_player = clampi(arg.trim_prefix("--p2p-player=").to_int(), 0, 1)
			_p2p_active = true
		elif arg.begins_with("--bind="):
			_p2p_bind_addr = arg.trim_prefix("--bind=")
		elif arg.begins_with("--remote="):
			_p2p_remote_addr = arg.trim_prefix("--remote=")
		elif arg.begins_with("--delay="):
			_p2p_input_delay = clampi(arg.trim_prefix("--delay=").to_int(), 0, 16)
		elif arg.begins_with("--p1="):
			p1_fighter_id = clampi(arg.trim_prefix("--p1=").to_int(), 1, 4)
		elif arg.begins_with("--p2="):
			p2_fighter_id = clampi(arg.trim_prefix("--p2=").to_int(), 1, 4)

func _initialize_simulation() -> void:
	if not arena.is_live_sim_active():
		push_warning("PenanceSimBridge GDExtension unavailable; running mock preview fallback.")
		arena.load_mock_snapshot()
		_last_snapshot = arena.latest_snapshot
		if not _last_snapshot.is_empty():
			hud.push_live_snapshot(_last_snapshot)
		return

	var bridge: Node = arena.sim_bridge
	if _p2p_active and not _p2p_bind_addr.is_empty() and not _p2p_remote_addr.is_empty():
		var started: bool = bool(bridge.call(
			"start_p2p_udp",
			_p2p_local_player,
			_p2p_bind_addr,
			_p2p_remote_addr,
			p1_fighter_id,
			p2_fighter_id,
			_p2p_input_delay
		))
		if started:
			hud.source_badge_label.text = "P2P SYNC..."
		else:
			_p2p_active = false
			bridge.call("reset_match", p1_fighter_id, p2_fighter_id)
	else:
		_p2p_active = false
		bridge.call("reset_match", p1_fighter_id, p2_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 0, p1_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 1, p2_fighter_id)

	var initial_snap: Dictionary = bridge.call("get_frame_snapshot")
	hud.bind_sim_bridge(bridge)
	arena.call("_rebuild_fighter_rigs_from_snapshot", initial_snap)
	_apply_unified_snapshot(initial_snap)
	if arena.combat_camera != null:
		arena.combat_camera.snap_to_targets()

func _load_fighter_yaml_into_bridge(bridge: Node, slot_index: int, fighter_id: int) -> void:
	if not bridge.has_method("load_fighter_yaml"):
		return
	var slug := str(FIGHTER_SLUGS.get(fighter_id, "vex-09"))
	var yaml_path := ProjectSettings.globalize_path("res://").path_join(
		"../data/fighters/%s/fighter.yaml" % slug
	).simplify_path()
	if not FileAccess.file_exists(yaml_path):
		return
	var raw := FileAccess.get_file_as_string(yaml_path)
	if not raw.is_empty():
		bridge.call("load_fighter_yaml", slot_index, raw)

func _physics_process(_delta: float) -> void:
	if not arena.is_live_sim_active():
		return

	# Pause freezes local/training simulation, never remote P2P rollback sync.
	if _is_paused and not _p2p_active:
		return

	var bridge: Node = arena.sim_bridge
	if _p2p_active and bool(bridge.call("is_p2p_active")):
		var local_bits := int(arena.call("poll_player_input_bitmask", "p1"))
		bridge.call("step_p2p_tick", local_bits)
		var snap: Dictionary = bridge.call("get_frame_snapshot")
		_apply_unified_snapshot(snap)
		_update_p2p_badge(bridge)
		return

	var p1_bits := 0
	var p2_bits := 0
	if _unpause_grace_frames > 0:
		_unpause_grace_frames -= 1
	else:
		p1_bits = int(arena.call("poll_player_input_bitmask", "p1"))
		p2_bits = int(arena.call("poll_player_input_bitmask", "p2"))
		if p2_bits == 0 and _dummy_guard_mode != "NONE":
			p2_bits = _compute_training_dummy_bits(_last_snapshot)

	bridge.call("step_tick", p1_bits, p2_bits)
	var snap: Dictionary = bridge.call("get_frame_snapshot")
	_apply_unified_snapshot(snap)

## Deterministic single-tick entry point for automated headless verification.
func step_deterministic_tick(p1_bits: int, p2_bits: int) -> Dictionary:
	if not arena.is_live_sim_active():
		return {}
	var bridge: Node = arena.sim_bridge
	bridge.call("step_tick", p1_bits, p2_bits)
	var snap: Dictionary = bridge.call("get_frame_snapshot")
	_apply_unified_snapshot(snap)
	return snap

func _apply_unified_snapshot(snapshot: Dictionary) -> void:
	_last_snapshot = snapshot
	arena.apply_snapshot(snapshot)
	hud.push_live_snapshot(snapshot)
	if sfx_adapter != null and sfx_adapter.has_method("dispatch_snapshot_sfx"):
		sfx_adapter.call("dispatch_snapshot_sfx", snapshot)

func _update_p2p_badge(bridge: Node) -> void:
	var state_str := str(bridge.call("get_p2p_state"))
	if state_str == "RUNNING":
		var stats: Dictionary = bridge.call("get_p2p_stats")
		var rbs := int(stats.get("total_rollbacks", 0))
		var desyncs := int(stats.get("desyncs_detected", 0))
		if desyncs > 0:
			hud.source_badge_label.text = "P2P DESYNC!"
		else:
			hud.source_badge_label.text = "P2P LIVE | RB:%d" % rbs
	else:
		hud.source_badge_label.text = "P2P %s" % state_str

func _compute_training_dummy_bits(snapshot: Dictionary) -> int:
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return 0
	var f1: Dictionary = fighters[0]
	var f2: Dictionary = fighters[1]

	# Hold-back direction relative to P2 facing ("FacingLeft" -> back is RIGHT).
	var p2_facing_right := str(f2.get("facing", "FacingLeft")) == "FacingRight"
	var hold_back_bit := INPUT_LEFT if p2_facing_right else INPUT_RIGHT

	if _dummy_guard_mode == "GUARD ALL":
		return hold_back_bit

	if _dummy_guard_mode == "GUARD AFTER FIRST":
		var p2_act := int(f2.get("action_id", 0))
		if p2_act == ACTION_HITSTUN or p2_act == ACTION_BLOCK_HIGH or p2_act == ACTION_BLOCK_LOW:
			_guard_after_first_timer = 45
		if _guard_after_first_timer > 0:
			_guard_after_first_timer -= 1
			return hold_back_bit
		return 0

	if _dummy_guard_mode == "PERFECT DEFLECT":
		var p1_hitboxes: Array = f1.get("active_hitboxes", [])
		if not p1_hitboxes.is_empty():
			return INPUT_MACRO_PARRY
		return 0

	return 0

func _on_pause_state_changed(is_paused: bool) -> void:
	if _is_paused and not is_paused:
		# Swallow any held A/B face-button press for 4 frames after resuming combat.
		_unpause_grace_frames = 4
	_is_paused = is_paused

func _on_hitbox_overlay_toggled(enabled: bool) -> void:
	if arena.debug_overlay != null:
		arena.debug_overlay.set_overlay_enabled(enabled)

func _on_dummy_guard_mode_changed(mode: String) -> void:
	_dummy_guard_mode = mode
	_guard_after_first_timer = 0

func _on_reset_positions_requested() -> void:
	if _p2p_active:
		return
	_guard_after_first_timer = 0
	if sfx_adapter != null and sfx_adapter.has_method("stop_all"):
		sfx_adapter.call("stop_all")
	if arena.is_live_sim_active():
		var bridge: Node = arena.sim_bridge
		bridge.call("reset_match", p1_fighter_id, p2_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 0, p1_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 1, p2_fighter_id)
		var snap: Dictionary = bridge.call("get_frame_snapshot")
		_apply_unified_snapshot(snap)
		if arena.combat_camera != null:
			arena.combat_camera.snap_to_targets()

func _on_quit_match_requested() -> void:
	get_tree().quit()
