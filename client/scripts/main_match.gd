extends Node
class_name ExoshellMainMatch

## Unified Playable Match & Vertical Slice Flow Controller (EXOSHELL).
## Composes:
## - WS6 Title / Mode Select -> Character Select (4 EXOSHELL fighters) -> Stage Select (3 stages)
## - WS4 Dynamic Stage Mounting via `ExoshellAssetManifest` (`deck_09_rainfall`, `maglev_00`,
##   `test_bay_04`, with `L0_GREYBOX` fallback) + `ExoshellSimBridge`
## - WS7 Deterministic CPU AI Tiers (`rookie`, `operator`, `veteran`, `master`, `grandmaster`)
## - WS5 `ExoshellSfxBusAdapter` audio event dispatch
## - WS6 `MatchHUD` + Training Frame Meter + Debug Hitbox/Hurtbox/Pushbox toggles
## - WS2 `exoshell-netcode` live UDP P2P rollback session
##
## Strictly honors AGENTS.md guardrails:
## - Never mutates simulation state directly; pushes only InputMap-derived bitmasks.
## - Consumes immutable `FrameSnapshot` dictionaries across Arena, HUD, and Audio.
## - Zero raw mouse/keyboard polling (100% unified InputMap & gamepad focus).

const AssetManifestScript := preload("res://rendering/scripts/asset_manifest_resolver.gd")

const INPUT_UP := 1 << 0
const INPUT_DOWN := 1 << 1
const INPUT_LEFT := 1 << 2
const INPUT_RIGHT := 1 << 3
const INPUT_MACRO_PARRY := 1 << 11

const ACTION_HITSTUN := 9
const ACTION_BLOCK_HIGH := 7
const ACTION_BLOCK_LOW := 8

const MODE_LOCAL_VERSUS := "LOCAL_VERSUS"
const MODE_VS_CPU := "VS_CPU"
const MODE_TRAINING := "TRAINING"

const FIGHTER_SLUGS := {
	1: "vex-09",
	2: "null-0",
	3: "kiln-4",
	4: "optic-kane",
}

@export var p1_fighter_id: int = 1
@export var p2_fighter_id: int = 3
@export var stage_id: String = "deck_09_rainfall"
@export var active_mode: String = MODE_TRAINING
@export var cpu_tier: String = "veteran"
@export var cpu_seed: int = 20260401
@export var start_in_menu: bool = true

@onready var stage_root: Node3D = $StageRoot
@onready var arena: Node3D = $StageRoot/GreyboxArena
@onready var sfx_adapter: Node = $SfxBusAdapter
@onready var hud: Control = $HudLayer/MatchHUD
@onready var menu_shell: Control = get_node_or_null("MenuLayer/VerticalSliceMenu")

var _asset_manifest: ExoshellAssetManifest
var _is_paused: bool = false
var _in_menu: bool = false
var _unpause_grace_frames: int = 0
var _dummy_guard_mode: String = "NONE"
var _guard_after_first_timer: int = 0
var _p2p_active: bool = false
var _p2p_local_player: int = 0
var _p2p_bind_addr: String = ""
var _p2p_remote_addr: String = ""
var _p2p_input_delay: int = 1
var _quick_start_requested: bool = false
var _force_menu_requested: bool = false
var _last_snapshot: Dictionary = {}

func _ready() -> void:
	_asset_manifest = AssetManifestScript.new()

	# Connect WS6 HUD signals to WS4 Arena, WS5 Audio, and Training Dummy state.
	hud.pause_state_changed.connect(_on_pause_state_changed)
	hud.hitbox_overlay_toggled.connect(_on_hitbox_overlay_toggled)
	hud.dummy_guard_mode_changed.connect(_on_dummy_guard_mode_changed)
	hud.reset_positions_requested.connect(_on_reset_positions_requested)
	hud.quit_match_requested.connect(_on_quit_match_requested)

	if menu_shell != null:
		menu_shell.match_launch_requested.connect(_on_menu_launch_requested)
		menu_shell.quit_game_requested.connect(_on_menu_quit_requested)

	_parse_cli_args()
	_configure_mounted_arena(arena)
	_initialize_simulation()

	# In headless CI integration tests (`verify_m1_integration.gd`) or CLI quick-start / P2P,
	# enter live combat immediately unless `--menu` was explicitly passed.
	var is_headless := DisplayServer.get_name().to_lower() == "headless"
	var should_open_menu := (
		menu_shell != null
		and start_in_menu
		and not _p2p_active
		and not _quick_start_requested
		and (not is_headless or _force_menu_requested)
	)
	if should_open_menu:
		open_title_menu()
	else:
		_enter_live_match_ui(active_mode)

func _parse_cli_args() -> void:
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
		elif arg.begins_with("--stage="):
			stage_id = arg.trim_prefix("--stage=").strip_edges().to_lower()
		elif arg.begins_with("--mode="):
			active_mode = arg.trim_prefix("--mode=").strip_edges().to_upper()
		elif arg.begins_with("--cpu-tier="):
			cpu_tier = arg.trim_prefix("--cpu-tier=").strip_edges().to_lower()
		elif arg == "--quick-start":
			_quick_start_requested = true
		elif arg == "--menu":
			_force_menu_requested = true

func open_title_menu() -> void:
	_in_menu = true
	_is_paused = false
	hud.visible = false
	if hud.pause_menu_overlay.visible:
		hud.close_pause_menu()
	if sfx_adapter != null and sfx_adapter.has_method("stop_all"):
		sfx_adapter.call("stop_all")
	if menu_shell != null:
		menu_shell.open_menu(0)

## Mount a stage scene via `ExoshellAssetManifest` indirection (with `L0_GREYBOX` fallback)
## and start a configured match cleanly.
func launch_configured_match(config: Dictionary) -> void:
	active_mode = str(config.get("mode", MODE_TRAINING))
	p1_fighter_id = clampi(int(config.get("p1_fighter_id", p1_fighter_id)), 1, 4)
	p2_fighter_id = clampi(int(config.get("p2_fighter_id", p2_fighter_id)), 1, 4)
	stage_id = str(config.get("stage_id", stage_id)).strip_edges().to_lower()
	cpu_tier = str(config.get("cpu_tier", cpu_tier)).strip_edges().to_lower()

	_mount_stage_by_id(stage_id)
	_initialize_simulation()
	_enter_live_match_ui(active_mode)

func _mount_stage_by_id(target_stage_id: String) -> void:
	var resolved: Dictionary = _asset_manifest.resolve("stage:%s" % target_stage_id)
	var scene_path := str(resolved.get("resolved_scene_path", "res://rendering/scenes/greybox_arena.tscn"))
	var packed: PackedScene = load(scene_path)
	if packed == null:
		packed = load("res://rendering/scenes/greybox_arena.tscn")
	if packed == null:
		return

	if arena != null and is_instance_valid(arena):
		stage_root.remove_child(arena)
		arena.queue_free()
		arena = null

	var inst := packed.instantiate()
	inst.name = "ActiveStageArena"
	if inst is Node3D:
		arena = inst
		arena.p1_fighter_id = p1_fighter_id
		arena.p2_fighter_id = p2_fighter_id
		arena.auto_step_simulation = false
		arena.poll_debug_actions = false
		stage_root.add_child(arena)
		_configure_mounted_arena(arena)

func _configure_mounted_arena(target_arena: Node3D) -> void:
	if target_arena == null:
		return
	target_arena.auto_step_simulation = false
	target_arena.poll_debug_actions = false

func _enter_live_match_ui(mode: String) -> void:
	_in_menu = false
	_is_paused = false
	_unpause_grace_frames = 4
	if menu_shell != null and menu_shell.visible:
		menu_shell.close_menu()

	hud.visible = true
	hud.set_combat_focus_isolation(true)

	var is_training := (mode == MODE_TRAINING)
	hud.training_mode_enabled = is_training
	hud.training_frame_meter.visible = is_training
	if arena != null and arena.debug_overlay != null:
		arena.debug_overlay.set_overlay_enabled(is_training)
	if mode == MODE_VS_CPU:
		hud.source_badge_label.text = "CPU [%s]" % cpu_tier.to_upper()
	elif mode == MODE_LOCAL_VERSUS:
		hud.source_badge_label.text = "LOCAL 2P"
	elif not _p2p_active and arena != null and arena.is_live_sim_active():
		hud.source_badge_label.text = "LIVE 60FPS"

func _initialize_simulation() -> void:
	if arena == null or not arena.is_live_sim_active():
		push_warning("ExoshellSimBridge GDExtension unavailable; running mock preview fallback.")
		if arena != null:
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
		if bridge.has_method("configure_cpu_opponent"):
			var use_cpu := (active_mode == MODE_VS_CPU)
			bridge.call("configure_cpu_opponent", use_cpu, cpu_tier, cpu_seed)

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
	if arena == null or not arena.is_live_sim_active():
		return

	# Menu & Pause freeze local/CPU/training simulation, never remote P2P rollback sync.
	if (_is_paused or _in_menu) and not _p2p_active:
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
		if active_mode == MODE_VS_CPU and bridge.has_method("step_tick_vs_cpu"):
			bridge.call("step_tick_vs_cpu", p1_bits)
			var cpu_snap: Dictionary = bridge.call("get_frame_snapshot")
			_apply_unified_snapshot(cpu_snap)
			return
		p2_bits = int(arena.call("poll_player_input_bitmask", "p2"))
		if p2_bits == 0 and active_mode == MODE_TRAINING and _dummy_guard_mode != "NONE":
			p2_bits = _compute_training_dummy_bits(_last_snapshot)

	bridge.call("step_tick", p1_bits, p2_bits)
	var snap: Dictionary = bridge.call("get_frame_snapshot")
	_apply_unified_snapshot(snap)

## Deterministic single-tick entry point for automated headless verification.
func step_deterministic_tick(p1_bits: int, p2_bits: int) -> Dictionary:
	if arena == null or not arena.is_live_sim_active():
		return {}
	var bridge: Node = arena.sim_bridge
	bridge.call("step_tick", p1_bits, p2_bits)
	var snap: Dictionary = bridge.call("get_frame_snapshot")
	_apply_unified_snapshot(snap)
	return snap

## Deterministic single-tick entry point for Player vs. CPU verification.
func step_deterministic_vs_cpu_tick(p1_bits: int) -> Dictionary:
	if arena == null or not arena.is_live_sim_active():
		return {}
	var bridge: Node = arena.sim_bridge
	if bridge.has_method("step_tick_vs_cpu"):
		bridge.call("step_tick_vs_cpu", p1_bits)
	else:
		bridge.call("step_tick", p1_bits, 0)
	var snap: Dictionary = bridge.call("get_frame_snapshot")
	_apply_unified_snapshot(snap)
	return snap

func _apply_unified_snapshot(snapshot: Dictionary) -> void:
	_last_snapshot = snapshot
	arena.apply_snapshot(snapshot)
	hud.push_live_snapshot(snapshot)
	if active_mode == MODE_VS_CPU and not _p2p_active:
		hud.source_badge_label.text = "CPU [%s]" % cpu_tier.to_upper()
	elif active_mode == MODE_LOCAL_VERSUS and not _p2p_active:
		hud.source_badge_label.text = "LOCAL 2P"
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

func _on_menu_launch_requested(config: Dictionary) -> void:
	launch_configured_match(config)

func _on_menu_quit_requested() -> void:
	get_tree().quit()

func _on_pause_state_changed(is_paused: bool) -> void:
	if _is_paused and not is_paused:
		# Swallow any held A/B face-button press for 4 frames after resuming combat.
		_unpause_grace_frames = 4
	_is_paused = is_paused

func _on_hitbox_overlay_toggled(enabled: bool) -> void:
	if arena != null and arena.debug_overlay != null:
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
	if arena != null and arena.is_live_sim_active():
		var bridge: Node = arena.sim_bridge
		bridge.call("reset_match", p1_fighter_id, p2_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 0, p1_fighter_id)
		_load_fighter_yaml_into_bridge(bridge, 1, p2_fighter_id)
		if bridge.has_method("configure_cpu_opponent"):
			bridge.call("configure_cpu_opponent", active_mode == MODE_VS_CPU, cpu_tier, cpu_seed)
		var snap: Dictionary = bridge.call("get_frame_snapshot")
		_apply_unified_snapshot(snap)
		if arena.combat_camera != null:
			arena.combat_camera.snap_to_targets()

func _on_quit_match_requested() -> void:
	if menu_shell != null and not _p2p_active:
		open_title_menu()
	else:
		get_tree().quit()
