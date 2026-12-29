extends Control

## WS6 Phase 1 Diegetic Match HUD & Training Mode Frame Meter.
## Consumes live immutable `FrameSnapshot` telemetry from `ExoshellSimBridge` (or host arena),
## with automatic standalone fallback/preview against `contracts/mocks/sample_frame_snapshot.json`.
## Enforces 100% Day-1 Console Readiness: unified InputMap routing + explicit gamepad focus navigation.

signal pause_state_changed(is_paused: bool)
signal hitbox_overlay_toggled(enabled: bool)
signal frame_meter_toggled(enabled: bool)
signal dummy_guard_mode_changed(mode: String)
signal reset_positions_requested()
signal quit_match_requested()

const MOCK_REL_PATH := "../contracts/mocks/sample_frame_snapshot.json"
const FrameMeterStripScript = preload("res://ui/scripts/frame_meter_strip.gd")
const SwissChevronTrimScript = preload("res://ui/scripts/swiss_chevron_trim.gd")

# Frozen Phase 0 contract constants (/contracts/exoshell-contracts/src/lib.rs)
const CONTRACT_VERSION := 1
const TICK_RATE_HZ := 60
const OVERCLOCK_MAX_MILLICELLS := 6000
const OVERCLOCK_CELL_MILLI := 1000
const OVERCLOCK_CELL_COUNT := 6
const OVERRIDE_MAX_MILLISTOCKS := 3000
const OVERRIDE_STOCK_MILLI := 1000
const OVERRIDE_STOCK_COUNT := 3
const MELTDOWN_DURATION_FRAMES := 600
const SYSTEM_LOCKOUT_DURATION_FRAMES := 82
const ROUNDS_TO_WIN := 2

# Universal Action IDs (/contracts/exoshell-contracts/src/lib.rs::universal_action)
const ACTION_IDLE := 0
const ACTION_BLOCK_HIGH := 7
const ACTION_BLOCK_LOW := 8
const ACTION_HITSTUN := 9
const ACTION_KNOCKDOWN := 10
const ACTION_SURGE_DASH := 11
const ACTION_KINETIC_GUARD := 12
const ACTION_PERFECT_DEFLECT := 13
const ACTION_BREACH_IMPACT := 14
const ACTION_THROW_STARTUP := 15
const ACTION_SYSTEM_LOCKOUT := 16

# Contract VfxEffectId / SfxCueId numeric values
const VFX_HIT_LIGHT := 1
const VFX_HIT_MEDIUM := 2
const VFX_HIT_HEAVY := 3
const VFX_PERFECT_DEFLECT := 7
const VFX_BREACH_IMPACT := 8
const VFX_SUPER_FREEZE := 10

const SFX_HIT_LIGHT := 4
const SFX_HIT_MEDIUM := 5
const SFX_HIT_HEAVY := 6
const SFX_COUNTER_HIT := 7
const SFX_THROW_TECH := 11
const SFX_PERFECT_DEFLECT := 13
const SFX_BREACH_CONNECT := 16
const SFX_SUPER_L1 := 19
const SFX_SUPER_L2 := 20
const SFX_SUPER_L3 := 21

const FIGHTER_NAMES := {
	1: "VEX-09",
	2: "NULL-0",
	3: "KILN-4",
	4: "OPTIC KANE",
}

const UNIVERSAL_ACTION_NAMES := {
	0: "IDLE",
	1: "WALK_FWD",
	2: "WALK_BACK",
	3: "CROUCH",
	4: "JUMP_N",
	5: "JUMP_FWD",
	6: "JUMP_BACK",
	7: "BLOCK_HIGH",
	8: "BLOCK_LOW",
	9: "HITSTUN",
	10: "KNOCKDOWN",
	11: "SURGE_DASH",
	12: "KINETIC_GUARD",
	13: "PERFECT_DEFLECT",
	14: "BREACH_IMPACT",
	15: "THROW",
	16: "SYSTEM_LOCKOUT",
	17: "DASH_FORWARD",
	18: "DASH_BACK",
	19: "LANDING",
	20: "THROW_HOLD",
	21: "THROWN",
	22: "THROW_TECH",
	23: "KO",
}

const DUMMY_GUARD_MODES := [
	"NONE",
	"GUARD ALL",
	"GUARD AFTER FIRST",
	"PERFECT DEFLECT",
]

const FIGHTER_ACCENT_COLORS := {
	1: Color(1.0, 0.231, 0.0, 1.0),   # VEX-09: Signal Orange (#FF3B00)
	2: Color(0.831, 1.0, 0.0, 1.0),   # NULL-0: Acid Volt (#D4FF00)
	3: Color(1.0, 0.72, 0.0, 1.0),    # KILN-4: Safety Yellow
	4: Color(0.0, 0.941, 1.0, 1.0),   # OPTIC KANE: Hyper Cyan (#00F0FF)
}

const COLOR_BONE_WHITE := Color(0.949, 0.949, 0.941, 1.0)
const COLOR_PIP_OFF := Color(0.18, 0.20, 0.24, 1.0)
const COLOR_PIP_P1_WON := Color(1.0, 0.231, 0.0, 1.0)
const COLOR_PIP_P2_WON := Color(0.831, 1.0, 0.0, 1.0)
const COLOR_ADV_PLUS := Color(0.831, 1.0, 0.0, 1.0)
const COLOR_ADV_MINUS := Color(1.0, 0.231, 0.0, 1.0)
const COLOR_ADV_EVEN := Color(0.949, 0.949, 0.941, 1.0)
const COLOR_READY_OFF := Color(0.45, 0.49, 0.55, 0.88)
const COLOR_READY_LV1 := Color(0.0, 0.941, 1.0, 1.0)
const COLOR_READY_LV2 := Color(0.831, 1.0, 0.0, 1.0)
const COLOR_READY_LV3 := Color(1.0, 0.231, 0.0, 1.0)
const COLOR_CRITICAL_FLATLINE := Color(1.0, 0.231, 0.0, 1.0)
const COLOR_OC_NORMAL := Color(1.0, 0.231, 0.0, 1.0)
const COLOR_OC_MELTDOWN := Color(1.0, 0.09, 0.14, 1.0)
const COLOR_OC_LOCKOUT := Color(1.0, 0.231, 0.0, 1.0)

const TRAIL_HOLD_SECONDS := 0.42
const TRAIL_DRAIN_PER_SEC := 2800.0
const CALLOUT_DURATION_SECONDS := 1.6

@export var sim_bridge_path: NodePath = NodePath("")
@export var auto_discover_sim_bridge: bool = true
@export var training_mode_enabled: bool = true
@export var release_focus_during_combat: bool = false

# Top bar: P1
@onready var p1_accent_bar: ColorRect = $TopBar/P1Panel/P1HeaderRow/P1AccentBar
@onready var p1_name: Label = $TopBar/P1Panel/P1HeaderRow/P1Name
@onready var p1_hp_value: Label = $TopBar/P1Panel/P1HeaderRow/P1HPValue
@onready var p1_round_pip_1: ColorRect = $TopBar/P1Panel/P1HeaderRow/P1RoundPips/P1RoundPip1
@onready var p1_round_pip_2: ColorRect = $TopBar/P1Panel/P1HeaderRow/P1RoundPips/P1RoundPip2
@onready var p1_trail_bar: ProgressBar = $TopBar/P1Panel/P1HealthStack/P1DamageTrailBar
@onready var p1_hp_bar: ProgressBar = $TopBar/P1Panel/P1HealthStack/P1HealthBar
@onready var p1_oc_state_label: Label = $TopBar/P1Panel/P1OverclockSection/P1OverclockHeader/P1OverclockStateLabel
@onready var p1_oc_cells_box: HBoxContainer = $TopBar/P1Panel/P1OverclockSection/P1OverclockCells
@onready var p1_hazard_chevron: Control = $TopBar/P1Panel/P1OverclockSection/P1HazardChevronTrim
@onready var p1_meltdown_bar: ProgressBar = $TopBar/P1Panel/P1OverclockSection/P1MeltdownBar

# Top bar: Center clock
@onready var round_number_label: Label = $TopBar/CenterClockPanel/ClockVBox/RoundNumberLabel
@onready var timer_label: Label = $TopBar/CenterClockPanel/ClockVBox/RoundTimerLabel
@onready var source_badge_label: Label = $TopBar/CenterClockPanel/ClockVBox/SourceBadgeLabel

# Top bar: P2
@onready var p2_accent_bar: ColorRect = $TopBar/P2Panel/P2HeaderRow/P2AccentBar
@onready var p2_name: Label = $TopBar/P2Panel/P2HeaderRow/P2Name
@onready var p2_hp_value: Label = $TopBar/P2Panel/P2HeaderRow/P2HPValue
@onready var p2_round_pip_1: ColorRect = $TopBar/P2Panel/P2HeaderRow/P2RoundPips/P2RoundPip1
@onready var p2_round_pip_2: ColorRect = $TopBar/P2Panel/P2HeaderRow/P2RoundPips/P2RoundPip2
@onready var p2_trail_bar: ProgressBar = $TopBar/P2Panel/P2HealthStack/P2DamageTrailBar
@onready var p2_hp_bar: ProgressBar = $TopBar/P2Panel/P2HealthStack/P2HealthBar
@onready var p2_oc_state_label: Label = $TopBar/P2Panel/P2OverclockSection/P2OverclockHeader/P2OverclockStateLabel
@onready var p2_oc_cells_box: HBoxContainer = $TopBar/P2Panel/P2OverclockSection/P2OverclockCells
@onready var p2_hazard_chevron: Control = $TopBar/P2Panel/P2OverclockSection/P2HazardChevronTrim
@onready var p2_meltdown_bar: ProgressBar = $TopBar/P2Panel/P2OverclockSection/P2MeltdownBar

# Combat telemetry & callouts
@onready var p1_combo_label: Label = $CalloutsLayer/P1CombatTelemetry/P1ComboLabel
@onready var p1_combo_damage_label: Label = $CalloutsLayer/P1CombatTelemetry/P1ComboDamageLabel
@onready var p1_callout_label: Label = $CalloutsLayer/P1CombatTelemetry/P1CalloutLabel
@onready var p2_combo_label: Label = $CalloutsLayer/P2CombatTelemetry/P2ComboLabel
@onready var p2_combo_damage_label: Label = $CalloutsLayer/P2CombatTelemetry/P2ComboDamageLabel
@onready var p2_callout_label: Label = $CalloutsLayer/P2CombatTelemetry/P2CalloutLabel
@onready var match_status_banner: PanelContainer = $CalloutsLayer/MatchStatusBanner
@onready var match_status_title: Label = $CalloutsLayer/MatchStatusBanner/StatusVBox/MatchStatusTitle
@onready var match_status_subtitle: Label = $CalloutsLayer/MatchStatusBanner/StatusVBox/MatchStatusSubtitle

# Bottom Override 3-stock gauges
@onready var p1_override_stock_num: Label = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideHeader/P1OverrideStockNum
@onready var p1_override_value_label: Label = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideHeader/P1OverrideValueLabel
@onready var p1_override_stocks_box: HBoxContainer = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideStocks
@onready var p1_override_partial_bar: ProgressBar = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverridePartialBar
@onready var p1_lv1_label: Label = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideLevelRow/Lv1ReadyLabel
@onready var p1_lv2_label: Label = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideLevelRow/Lv2ReadyLabel
@onready var p1_lv3_label: Label = $BottomOverrideRow/P1OverridePanel/P1OverrideVBox/P1OverrideLevelRow/Lv3ReadyLabel

@onready var p2_override_stock_num: Label = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideHeader/P2OverrideStockNum
@onready var p2_override_value_label: Label = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideHeader/P2OverrideValueLabel
@onready var p2_override_stocks_box: HBoxContainer = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideStocks
@onready var p2_override_partial_bar: ProgressBar = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverridePartialBar
@onready var p2_lv1_label: Label = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideLevelRow/Lv1ReadyLabel
@onready var p2_lv2_label: Label = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideLevelRow/Lv2ReadyLabel
@onready var p2_lv3_label: Label = $BottomOverrideRow/P2OverridePanel/P2OverrideVBox/P2OverrideLevelRow/Lv3ReadyLabel

# Training Frame Meter & Quick Bar
@onready var training_frame_meter: PanelContainer = $TrainingFrameMeter
@onready var p1_adv_badge: Label = $TrainingFrameMeter/MeterVBox/MeterHeaderRow/P1AdvantageBadge
@onready var frame_adv_label: Label = $TrainingFrameMeter/MeterVBox/MeterHeaderRow/FrameAdvantageLabel
@onready var p2_adv_badge: Label = $TrainingFrameMeter/MeterVBox/MeterHeaderRow/P2AdvantageBadge
@onready var frame_meter_legend: Label = $TrainingFrameMeter/MeterVBox/FrameMeterLegend
@onready var frame_meter_strip: FrameMeterStripScript = $TrainingFrameMeter/MeterVBox/FrameMeterStrip
@onready var pause_menu_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/PauseMenuButton
@onready var toggle_hitboxes_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/ToggleHitboxesButton
@onready var toggle_frame_meter_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/ToggleFrameMeterButton
@onready var dummy_guard_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/DummyGuardButton
@onready var reset_training_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/ResetTrainingButton

# Pause & Training Options Modal
@onready var pause_menu_overlay: ColorRect = $PauseMenuOverlay
@onready var resume_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/ResumeButton
@onready var pause_toggle_hitboxes_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseToggleHitboxesButton
@onready var pause_toggle_frame_meter_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseToggleFrameMeterButton
@onready var pause_dummy_guard_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseDummyGuardButton
@onready var pause_reset_positions_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseResetPositionsButton
@onready var pause_quit_button: Button = $PauseMenuOverlay/PauseMenuCenter/PauseMenuPanel/PauseVBox/PauseQuitButton

# Runtime state (presentation-only)
var _sim_bridge: Node = null
var _using_live_bridge: bool = false
var _latest_snapshot: Dictionary = {}
var _is_paused: bool = false
var _hitboxes_enabled: bool = true
var _frame_meter_visible: bool = true
var _dummy_guard_index: int = 0
var _pulse_clock: float = 0.0

var _p1_oc_cells: Array[ProgressBar] = []
var _p2_oc_cells: Array[ProgressBar] = []
var _p1_override_stocks: Array[ProgressBar] = []
var _p2_override_stocks: Array[ProgressBar] = []

var _hp_prev: Array[int] = [-1, -1]
var _trail_hp: Array[float] = [10000.0, 11500.0]
var _trail_hold_timer: Array[float] = [0.0, 0.0]
var _combo_damage: Array[int] = [0, 0]
var _callout_timer: Array[float] = [0.0, 0.0]
var _rounds_won: Array[int] = [0, 0]
var _round_ko_recorded: bool = false
var _last_round_number: int = 1
var _prev_action_id: Array[int] = [ACTION_IDLE, ACTION_IDLE]
var _in_meltdown: Array[bool] = [false, false]
var _in_lockout: Array[bool] = [false, false]

func _ready() -> void:
	_cache_segmented_bars()
	_connect_button_signals()
	_sync_training_option_labels()
	training_frame_meter.visible = training_mode_enabled
	pause_menu_overlay.visible = false

	# Mandatory Day-1 console gamepad initial focus (no pointer simulation).
	# In live combat (MainMatch), release focus while unpaused so D-Pad/A/B control
	# the fighter cleanly; Start opens PauseMenuOverlay which immediately grabs focus.
	if not release_focus_during_combat:
		pause_menu_button.grab_focus()
	else:
		_release_gui_focus()

	_try_bind_sim_bridge()
	if _using_live_bridge:
		source_badge_label.text = "LIVE 60FPS"
		_poll_sim_bridge_snapshot()
	else:
		source_badge_label.text = "MOCK PREVIEW"
		load_mock_snapshot()

func _cache_segmented_bars() -> void:
	_p1_oc_cells.clear()
	_p2_oc_cells.clear()
	for child in p1_oc_cells_box.get_children():
		if child is ProgressBar:
			_p1_oc_cells.append(child)
	for child in p2_oc_cells_box.get_children():
		if child is ProgressBar:
			_p2_oc_cells.append(child)

	_p1_override_stocks.clear()
	_p2_override_stocks.clear()
	for child in p1_override_stocks_box.get_children():
		if child is ProgressBar:
			_p1_override_stocks.append(child)
	for child in p2_override_stocks_box.get_children():
		if child is ProgressBar:
			_p2_override_stocks.append(child)

func _connect_button_signals() -> void:
	pause_menu_button.pressed.connect(open_pause_menu)
	toggle_hitboxes_button.pressed.connect(_on_toggle_hitboxes_pressed)
	toggle_frame_meter_button.pressed.connect(_on_toggle_frame_meter_pressed)
	dummy_guard_button.pressed.connect(_on_cycle_dummy_guard_pressed)
	reset_training_button.pressed.connect(_on_reset_positions_pressed)

	resume_button.pressed.connect(close_pause_menu)
	pause_toggle_hitboxes_button.pressed.connect(_on_toggle_hitboxes_pressed)
	pause_toggle_frame_meter_button.pressed.connect(_on_toggle_frame_meter_pressed)
	pause_dummy_guard_button.pressed.connect(_on_cycle_dummy_guard_pressed)
	pause_reset_positions_button.pressed.connect(_on_reset_positions_pressed)
	pause_quit_button.pressed.connect(_on_quit_match_pressed)

func _physics_process(_delta: float) -> void:
	if _using_live_bridge and not _is_paused:
		_poll_sim_bridge_snapshot()

func _process(delta: float) -> void:
	_pulse_clock += delta
	_update_damage_trails(delta)
	_update_callout_timers(delta)
	_update_warning_pulses()

func _input(event: InputEvent) -> void:
	if not visible:
		return
	# 100% Unified InputMap routing (Day-1 Console Readiness Rule).
	# Handled in _input so focused Control nodes do not swallow pause/toggle/L-R actions.
	if event.is_action_pressed("ui_pause"):
		if _is_paused:
			close_pause_menu()
		else:
			open_pause_menu()
		get_viewport().set_input_as_handled()
		return

	if _is_paused:
		if event.is_action_pressed("ui_cancel"):
			close_pause_menu()
			get_viewport().set_input_as_handled()
			return

		var focused := get_viewport().gui_get_focus_owner()
		if focused == null or not pause_menu_overlay.is_ancestor_of(focused):
			if event.is_action_pressed("ui_up") or event.is_action_pressed("ui_down") or event.is_action_pressed("ui_left") or event.is_action_pressed("ui_right"):
				resume_button.grab_focus()
				get_viewport().set_input_as_handled()
				return

		if event.is_action_pressed("ui_left") or event.is_action_pressed("ui_right"):
			var step_dir := 1 if event.is_action_pressed("ui_right") else -1
			if focused == pause_dummy_guard_button:
				_cycle_dummy_guard(step_dir)
				get_viewport().set_input_as_handled()
				return
			if focused == pause_toggle_hitboxes_button:
				_on_toggle_hitboxes_pressed()
				get_viewport().set_input_as_handled()
				return
			if focused == pause_toggle_frame_meter_button:
				_on_toggle_frame_meter_pressed()
				get_viewport().set_input_as_handled()
				return
		return

	# Live combat non-colliding Training shortcuts (Select/L3/R3 & Backspace/F1/F2).
	# Note: ui_cancel (B/Circle = MK) intentionally does NOT open pause during live play.
	if event.is_action_pressed("ui_reset_training"):
		_on_reset_positions_pressed()
		get_viewport().set_input_as_handled()
		return

	if event.is_action_pressed("ui_toggle_hitboxes"):
		_on_toggle_hitboxes_pressed()
		get_viewport().set_input_as_handled()
		return

	if event.is_action_pressed("ui_toggle_frame_meter"):
		_on_toggle_frame_meter_pressed()
		get_viewport().set_input_as_handled()
		return

func set_combat_focus_isolation(enabled: bool) -> void:
	release_focus_during_combat = enabled
	if enabled and not _is_paused:
		_release_gui_focus()

func _release_gui_focus() -> void:
	var vp := get_viewport()
	if vp == null:
		return
	var owner := vp.gui_get_focus_owner()
	if owner != null:
		owner.release_focus()

func bind_sim_bridge(bridge: Node) -> void:
	## Bind an active `ExoshellSimBridge` node for live 60 FPS telemetry reads.
	_sim_bridge = bridge
	_using_live_bridge = bridge != null
	if is_node_ready():
		source_badge_label.text = "LIVE 60FPS" if _using_live_bridge else "MOCK PREVIEW"
		if _using_live_bridge:
			_poll_sim_bridge_snapshot()

func push_live_snapshot(snapshot: Dictionary) -> void:
	## Direct push entry point for host arena scenes feeding immutable FrameSnapshots.
	_using_live_bridge = true
	if is_node_ready():
		source_badge_label.text = "LIVE 60FPS"
	apply_snapshot(snapshot)

func _try_bind_sim_bridge() -> void:
	if not sim_bridge_path.is_empty():
		var explicit_node := get_node_or_null(sim_bridge_path)
		if explicit_node != null:
			_sim_bridge = explicit_node
			_using_live_bridge = true
			return

	if not auto_discover_sim_bridge:
		return

	var root_scene := get_tree().current_scene
	if root_scene != null:
		var candidate := root_scene.find_child("ExoshellSimBridge", true, false)
		if candidate != null:
			_sim_bridge = candidate
			_using_live_bridge = true

func _poll_sim_bridge_snapshot() -> void:
	if _sim_bridge == null or not is_instance_valid(_sim_bridge):
		_using_live_bridge = false
		source_badge_label.text = "MOCK PREVIEW"
		return

	var snap: Dictionary = {}
	if _sim_bridge.has_method("get_frame_snapshot"):
		var res: Variant = _sim_bridge.call("get_frame_snapshot")
		if res is Dictionary:
			snap = res
	elif _sim_bridge.has_method("get_snapshot_dict"):
		var res: Variant = _sim_bridge.call("get_snapshot_dict")
		if res is Dictionary:
			snap = res
	elif _sim_bridge.has_method("get_frame_number"):
		snap = _build_snapshot_from_bridge_getters(_sim_bridge)

	if not snap.is_empty():
		apply_snapshot(snap)

func _build_snapshot_from_bridge_getters(bridge: Node) -> Dictionary:
	var fighters: Array = []
	for idx in range(2):
		var default_id := 1 if idx == 0 else 3
		var default_max_hp := 10000 if idx == 0 else 11500
		var fighter_id := int(bridge.call("get_fighter_id", idx)) if bridge.has_method("get_fighter_id") else default_id
		var max_hp := int(bridge.call("get_fighter_max_hp", idx)) if bridge.has_method("get_fighter_max_hp") else default_max_hp
		var hp := int(bridge.call("get_fighter_hp", idx)) if bridge.has_method("get_fighter_hp") else max_hp
		var oc := int(bridge.call("get_fighter_overclock_millicells", idx)) if bridge.has_method("get_fighter_overclock_millicells") else OVERCLOCK_MAX_MILLICELLS
		var pen := int(bridge.call("get_fighter_override_millistocks", idx)) if bridge.has_method("get_fighter_override_millistocks") else 0
		var meltdown_timer := int(bridge.call("get_fighter_meltdown_timer", idx)) if bridge.has_method("get_fighter_meltdown_timer") else 0
		var in_meltdown := int(bridge.call("get_fighter_in_meltdown", idx)) if bridge.has_method("get_fighter_in_meltdown") else (1 if meltdown_timer > 0 else 0)
		var action_id := int(bridge.call("get_fighter_action_id", idx)) if bridge.has_method("get_fighter_action_id") else ACTION_IDLE
		var action_frame := int(bridge.call("get_fighter_action_frame", idx)) if bridge.has_method("get_fighter_action_frame") else 0
		var hitstop := int(bridge.call("get_fighter_hitstop_remaining", idx)) if bridge.has_method("get_fighter_hitstop_remaining") else 0
		var adv := int(bridge.call("get_fighter_frame_advantage", idx)) if bridge.has_method("get_fighter_frame_advantage") else 0
		var combo := int(bridge.call("get_fighter_combo_count", idx)) if bridge.has_method("get_fighter_combo_count") else 0
		var active_hitboxes: Array = []
		if bridge.has_method("get_fighter_active_hitboxes"):
			var boxes: Variant = bridge.call("get_fighter_active_hitboxes", idx)
			if boxes is Array:
				active_hitboxes = boxes

		fighters.append({
			"fighter_id": fighter_id,
			"fighter_slug": str(FIGHTER_NAMES.get(fighter_id, "P%d" % (idx + 1))),
			"in_meltdown": in_meltdown,
			"action_id": action_id,
			"action_frame": action_frame,
			"hitstop_remaining": hitstop,
			"overclock_millicells": oc,
			"override_millistocks": pen,
			"meltdown_timer": meltdown_timer,
			"hp": hp,
			"max_hp": max_hp,
			"frame_advantage": adv,
			"combo_count": combo,
			"active_hitboxes": active_hitboxes,
		})

	var round_num := int(bridge.call("get_round_number")) if bridge.has_method("get_round_number") else 1
	var round_timer := int(bridge.call("get_round_timer_frames")) if bridge.has_method("get_round_timer_frames") else (99 * TICK_RATE_HZ)
	var vfx_events: Array = bridge.call("get_vfx_events") if bridge.has_method("get_vfx_events") else []
	var sfx_events: Array = bridge.call("get_sfx_events") if bridge.has_method("get_sfx_events") else []

	return {
		"contract_version": CONTRACT_VERSION,
		"frame_number": int(bridge.call("get_frame_number")),
		"round_number": round_num,
		"round_timer_frames": round_timer,
		"fighters": fighters,
		"vfx_events": vfx_events,
		"sfx_events": sfx_events,
	}

func _resolve_mock_path() -> String:
	return ProjectSettings.globalize_path("res://").path_join(MOCK_REL_PATH).simplify_path()

func load_mock_snapshot() -> void:
	var parsed: Dictionary = {}
	var mock_path := _resolve_mock_path()
	if FileAccess.file_exists(mock_path):
		var raw := FileAccess.get_file_as_string(mock_path)
		var decoded: Variant = JSON.parse_string(raw)
		if decoded is Dictionary:
			parsed = decoded
	else:
		push_warning("Mock FrameSnapshot not found at %s; using embedded Phase 0 mock." % mock_path)

	if parsed.is_empty():
		parsed = _embedded_fallback_snapshot()

	# Pre-seed trailing health slightly higher than current mock HP so the red damage
	# trail is visible on standalone preview, and populate the Frame Meter timeline.
	var fighters: Array = parsed.get("fighters", [])
	if fighters.size() >= 2:
		_trail_hp[0] = float(fighters[0].get("max_hp", 10000))
		_trail_hp[1] = float(fighters[1].get("max_hp", 11500))
		_trail_hold_timer[0] = TRAIL_HOLD_SECONDS
		_trail_hold_timer[1] = TRAIL_HOLD_SECONDS

	frame_meter_strip.seed_preview_from_snapshot(parsed)
	apply_snapshot(parsed, true)

func _embedded_fallback_snapshot() -> Dictionary:
	return {
		"contract_version": CONTRACT_VERSION,
		"frame_number": 240,
		"round_number": 1,
		"round_timer_frames": 5700,
		"fighters": [
			{
				"fighter_id": 1,
				"fighter_slug": "vex-09",
				"in_meltdown": 0,
				"action_id": 1002,
				"action_name": "5_mp",
				"action_frame": 6,
				"hitstop_remaining": 10,
				"overclock_millicells": 4000,
				"override_millistocks": 1250,
				"meltdown_timer": 0,
				"hp": 9400,
				"max_hp": 10000,
				"frame_advantage": 4,
				"combo_count": 2,
				"active_hitboxes": [{"left": -98304, "top": 98304, "right": -13107, "bottom": 58982}],
			},
			{
				"fighter_id": 3,
				"fighter_slug": "kiln-4",
				"in_meltdown": 0,
				"action_id": 9,
				"action_name": "hitstun",
				"action_frame": 1,
				"hitstop_remaining": 10,
				"overclock_millicells": 5000,
				"override_millistocks": 2000,
				"meltdown_timer": 0,
				"hp": 10350,
				"max_hp": 11500,
				"frame_advantage": -4,
				"combo_count": 0,
				"active_hitboxes": [],
			},
		],
		"vfx_events": [{"effect_id": "HitSparkMedium", "severity": 7500}],
		"sfx_events": [{"sound_cue_id": "HitMedium", "intensity_bps": 8000}],
	}

func apply_snapshot(snapshot: Dictionary, skip_meter_record: bool = false) -> void:
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	_latest_snapshot = snapshot
	var f1: Dictionary = fighters[0]
	var f2: Dictionary = fighters[1]

	var round_number := maxi(1, int(snapshot.get("round_number", 1)))
	if round_number != _last_round_number:
		_last_round_number = round_number
		_round_ko_recorded = false
	round_number_label.text = "ROUND %02d" % round_number

	var timer_frames := maxi(0, int(snapshot.get("round_timer_frames", 99 * TICK_RATE_HZ)))
	var timer_sec := clampi(timer_frames / TICK_RATE_HZ, 0, 99)
	timer_label.text = "%02d" % timer_sec
	if timer_sec <= 10:
		timer_label.add_theme_color_override("font_color", COLOR_OC_MELTDOWN)
	elif timer_sec <= 15:
		timer_label.add_theme_color_override("font_color", COLOR_OC_NORMAL)
	else:
		timer_label.add_theme_color_override("font_color", COLOR_BONE_WHITE)

	_apply_fighter_theme_accent(0, f1)
	_apply_fighter_theme_accent(1, f2)

	_apply_fighter_vitals(0, f1, p1_name, p1_hp_value, p1_hp_bar, p1_trail_bar)
	_apply_fighter_vitals(1, f2, p2_name, p2_hp_value, p2_hp_bar, p2_trail_bar)

	_apply_overclock_gauge(0, f1, _p1_oc_cells, p1_oc_state_label, p1_meltdown_bar)
	_apply_overclock_gauge(1, f2, _p2_oc_cells, p2_oc_state_label, p2_meltdown_bar)

	_apply_override_gauge(0, f1, _p1_override_stocks, p1_override_partial_bar, p1_override_value_label, p1_lv1_label, p1_lv2_label, p1_lv3_label)
	_apply_override_gauge(1, f2, _p2_override_stocks, p2_override_partial_bar, p2_override_value_label, p2_lv1_label, p2_lv2_label, p2_lv3_label)

	_update_rounds_and_ko(snapshot, f1, f2, timer_frames)
	_update_combos_and_callouts(snapshot, f1, f2)

	if not skip_meter_record:
		frame_meter_strip.record_snapshot(snapshot)
	_update_frame_meter_readout(snapshot, f1, f2)

	_prev_action_id[0] = int(f1.get("action_id", ACTION_IDLE))
	_prev_action_id[1] = int(f2.get("action_id", ACTION_IDLE))

func _resolve_fighter_display_name(fighter: Dictionary, fallback_label: String) -> String:
	var slug := str(fighter.get("fighter_slug", ""))
	if not slug.is_empty():
		return slug.to_upper()
	var fid := int(fighter.get("fighter_id", 0))
	return str(FIGHTER_NAMES.get(fid, fallback_label))

func _resolve_action_display_name(fighter: Dictionary) -> String:
	var explicit := str(fighter.get("action_name", ""))
	if not explicit.is_empty():
		return explicit.to_upper()
	var aid := int(fighter.get("action_id", 0))
	if UNIVERSAL_ACTION_NAMES.has(aid):
		return str(UNIVERSAL_ACTION_NAMES[aid])
	return "MOVE_%d" % aid

func _apply_fighter_vitals(
	idx: int,
	fighter: Dictionary,
	name_label: Label,
	hp_text_label: Label,
	hp_bar: ProgressBar,
	trail_bar: ProgressBar
) -> void:
	name_label.text = _resolve_fighter_display_name(fighter, "P%d" % (idx + 1))

	var max_hp := maxi(1, int(fighter.get("max_hp", 10000)))
	var hp := clampi(int(fighter.get("hp", max_hp)), 0, max_hp)

	hp_bar.max_value = float(max_hp)
	hp_bar.value = float(hp)
	trail_bar.max_value = float(max_hp)

	if _hp_prev[idx] < 0 or hp > _hp_prev[idx]:
		_trail_hp[idx] = maxf(float(hp), _trail_hp[idx]) if hp < max_hp else float(hp)
	elif hp < _hp_prev[idx]:
		var delta_dmg := _hp_prev[idx] - hp
		_trail_hp[idx] = maxf(_trail_hp[idx], float(_hp_prev[idx]))
		_trail_hold_timer[idx] = TRAIL_HOLD_SECONDS
		var attacker_idx := 1 - idx
		_combo_damage[attacker_idx] += delta_dmg
		var action_id := int(fighter.get("action_id", ACTION_IDLE))
		var chip_hit := (action_id == ACTION_BLOCK_HIGH or action_id == ACTION_BLOCK_LOW)
		if chip_hit:
			_trigger_callout(attacker_idx, "MELTDOWN CHIP!", COLOR_OC_MELTDOWN)

	if int(fighter.get("hitstop_remaining", 0)) > 0 or int(fighter.get("action_id", 0)) == ACTION_HITSTUN:
		_trail_hold_timer[idx] = maxf(_trail_hold_timer[idx], 0.18)

	_hp_prev[idx] = hp
	trail_bar.value = clampf(_trail_hp[idx], float(hp), float(max_hp))

	var critical_flatline := hp > 0 and (hp * 4 < max_hp)
	hp_text_label.text = "%d / %d%s" % [hp, max_hp, "  [CRITICAL]" if critical_flatline else ""]
	hp_text_label.add_theme_color_override(
		"font_color",
		COLOR_CRITICAL_FLATLINE if critical_flatline else Color(0.86, 0.88, 0.92, 0.92)
	)

func _fighter_accent_for(fighter: Dictionary, slot_idx: int) -> Color:
	var fid := int(fighter.get("fighter_id", 1 if slot_idx == 0 else 2))
	return FIGHTER_ACCENT_COLORS.get(fid, Color(1.0, 0.231, 0.0, 1.0) if slot_idx == 0 else Color(0.831, 1.0, 0.0, 1.0))

func _apply_fighter_theme_accent(idx: int, fighter: Dictionary) -> void:
	var accent := _fighter_accent_for(fighter, idx)
	var accent_bar := p1_accent_bar if idx == 0 else p2_accent_bar
	if accent_bar != null:
		accent_bar.color = accent
	var chevron := p1_hazard_chevron if idx == 0 else p2_hazard_chevron
	if chevron != null and chevron.has_method("set_accent_color"):
		chevron.call("set_accent_color", accent)
	var cells := _p1_oc_cells if idx == 0 else _p2_oc_cells
	for cell in cells:
		var fill_style := cell.get_theme_stylebox("fill")
		if fill_style is StyleBoxFlat:
			(fill_style as StyleBoxFlat).bg_color = accent

func _apply_overclock_gauge(
	idx: int,
	fighter: Dictionary,
	cells: Array[ProgressBar],
	state_label: Label,
	meltdown_bar: ProgressBar
) -> void:
	var millicells := clampi(int(fighter.get("overclock_millicells", OVERCLOCK_MAX_MILLICELLS)), 0, OVERCLOCK_MAX_MILLICELLS)
	var meltdown_timer := clampi(int(fighter.get("meltdown_timer", 0)), 0, MELTDOWN_DURATION_FRAMES)
	var in_meltdown := int(fighter.get("in_meltdown", 0)) != 0 or meltdown_timer > 0
	var action_id := int(fighter.get("action_id", ACTION_IDLE))
	var action_frame := int(fighter.get("action_frame", 0))
	var in_lockout := action_id == ACTION_SYSTEM_LOCKOUT

	_in_meltdown[idx] = in_meltdown
	_in_lockout[idx] = in_lockout

	# Compute live diegetic Thermal Core °C readout (38°C idle -> 118°C near depletion -> 142-148°C Thermal Lock)
	var heat_ratio := 1.0 - (float(millicells) / float(OVERCLOCK_MAX_MILLICELLS))
	var temp_c := int(round(38.0 + heat_ratio * 80.0))
	if in_lockout:
		temp_c = 148
	elif in_meltdown:
		temp_c = 136 + int(round(8.0 * (float(meltdown_timer) / float(MELTDOWN_DURATION_FRAMES))))

	var cell_count := cells.size()
	for cell_idx in range(cell_count):
		var cell_bar := cells[cell_idx]
		cell_bar.max_value = float(OVERCLOCK_CELL_MILLI)
		if in_meltdown:
			cell_bar.value = 0.0
		else:
			# P1 depletes inward toward center clock; P2 mirrors outward from center.
			var logical_idx := (cell_count - 1 - cell_idx) if idx == 0 else cell_idx
			var cell_fill := clampi(millicells - logical_idx * OVERCLOCK_CELL_MILLI, 0, OVERCLOCK_CELL_MILLI)
			cell_bar.value = float(cell_fill)

	var chevron := p1_hazard_chevron if idx == 0 else p2_hazard_chevron
	if chevron != null and chevron.has_method("set_alert_flashing"):
		chevron.call("set_alert_flashing", in_meltdown or in_lockout, _pulse_clock)

	if in_lockout:
		var remaining_lockout := maxi(0, SYSTEM_LOCKOUT_DURATION_FRAMES - action_frame)
		state_label.text = "SYSTEM LOCKOUT! %d°C | %df UNTECHABLE" % [temp_c, remaining_lockout]
		state_label.add_theme_color_override("font_color", COLOR_OC_LOCKOUT)
		meltdown_bar.visible = true
		meltdown_bar.max_value = float(SYSTEM_LOCKOUT_DURATION_FRAMES)
		meltdown_bar.value = float(remaining_lockout)
	elif in_meltdown:
		var secs := float(meltdown_timer) / float(TICK_RATE_HZ)
		state_label.text = "THERMAL LOCK %d°C | %.1fs (%df) | +4f BLK" % [temp_c, secs, meltdown_timer]
		state_label.add_theme_color_override("font_color", COLOR_OC_MELTDOWN)
		meltdown_bar.visible = true
		meltdown_bar.max_value = float(MELTDOWN_DURATION_FRAMES)
		meltdown_bar.value = float(MELTDOWN_DURATION_FRAMES - meltdown_timer)
	else:
		var whole_cells := float(millicells) / float(OVERCLOCK_CELL_MILLI)
		state_label.text = "%.2f / %d CELLS | %d°C" % [whole_cells, OVERCLOCK_CELL_COUNT, temp_c]
		state_label.add_theme_color_override("font_color", _fighter_accent_for(fighter, idx))
		meltdown_bar.visible = false

func _apply_override_gauge(
	idx: int,
	fighter: Dictionary,
	stock_bars: Array[ProgressBar],
	partial_bar: ProgressBar,
	value_label: Label,
	lv1_label: Label,
	lv2_label: Label,
	lv3_label: Label
) -> void:
	var millistocks := clampi(int(fighter.get("override_millistocks", 0)), 0, OVERRIDE_MAX_MILLISTOCKS)
	var full_stocks := millistocks / OVERRIDE_STOCK_MILLI
	var partial_milli := millistocks % OVERRIDE_STOCK_MILLI
	if full_stocks >= OVERRIDE_STOCK_COUNT:
		partial_milli = OVERRIDE_STOCK_MILLI

	var stock_count := stock_bars.size()
	for stock_idx in range(stock_count):
		var bar := stock_bars[stock_idx]
		bar.max_value = float(OVERRIDE_STOCK_MILLI)
		var logical_idx := stock_idx if idx == 0 else (stock_count - 1 - stock_idx)
		var fill := clampi(millistocks - logical_idx * OVERRIDE_STOCK_MILLI, 0, OVERRIDE_STOCK_MILLI)
		bar.value = float(fill)

	partial_bar.max_value = float(OVERRIDE_STOCK_MILLI)
	partial_bar.value = float(partial_milli)

	var stocks_float := float(millistocks) / float(OVERRIDE_STOCK_MILLI)
	value_label.text = "%.2f / %d.00  [LV.%d]" % [stocks_float, OVERRIDE_STOCK_COUNT, full_stocks]
	var stock_num_label := p1_override_stock_num if idx == 0 else p2_override_stock_num
	if stock_num_label != null:
		stock_num_label.text = "%d" % full_stocks
		stock_num_label.add_theme_color_override(
			"font_color",
			COLOR_READY_LV3 if full_stocks >= 3 else (COLOR_READY_LV1 if full_stocks >= 1 else COLOR_BONE_WHITE)
		)

	var max_hp := maxi(1, int(fighter.get("max_hp", 10000)))
	var hp := clampi(int(fighter.get("hp", max_hp)), 0, max_hp)
	var is_critical := hp > 0 and (hp * 4 < max_hp)

	lv1_label.text = "LV1 FLASHPOINT [RDY]" if full_stocks >= 1 else "LV1 FLASHPOINT"
	lv1_label.add_theme_color_override("font_color", COLOR_READY_LV1 if full_stocks >= 1 else COLOR_READY_OFF)

	lv2_label.text = "LV2 ROOT OVERRIDE [RDY]" if full_stocks >= 2 else "LV2 ROOT OVERRIDE"
	lv2_label.add_theme_color_override("font_color", COLOR_READY_LV2 if full_stocks >= 2 else COLOR_READY_OFF)

	if full_stocks >= 3 and is_critical:
		lv3_label.text = "CRITICAL FLATLINE [RDY]"
		lv3_label.add_theme_color_override("font_color", COLOR_CRITICAL_FLATLINE)
	elif full_stocks >= 3:
		lv3_label.text = "LV3 FLATLINE [RDY]"
		lv3_label.add_theme_color_override("font_color", COLOR_READY_LV3)
	else:
		lv3_label.text = "LV3 FLATLINE"
		lv3_label.add_theme_color_override("font_color", COLOR_READY_OFF)

func _update_rounds_and_ko(snapshot: Dictionary, f1: Dictionary, f2: Dictionary, timer_frames: int) -> void:
	if snapshot.has("p1_rounds_won"):
		_rounds_won[0] = clampi(int(snapshot.get("p1_rounds_won", 0)), 0, ROUNDS_TO_WIN)
	if snapshot.has("p2_rounds_won"):
		_rounds_won[1] = clampi(int(snapshot.get("p2_rounds_won", 0)), 0, ROUNDS_TO_WIN)

	var hp1 := int(f1.get("hp", 1))
	var hp2 := int(f2.get("hp", 1))
	var p1_lockout := int(f1.get("action_id", 0)) == ACTION_SYSTEM_LOCKOUT
	var p2_lockout := int(f2.get("action_id", 0)) == ACTION_SYSTEM_LOCKOUT

	if hp1 <= 0 and hp2 <= 0:
		match_status_banner.visible = true
		match_status_title.text = "DOUBLE K.O."
		match_status_subtitle.text = "DOUBLE SYSTEM FLATLINE"
		_round_ko_recorded = true
	elif hp1 <= 0 or hp2 <= 0:
		var winner_idx := 1 if hp1 <= 0 else 0
		if not _round_ko_recorded:
			_rounds_won[winner_idx] = mini(_rounds_won[winner_idx] + 1, ROUNDS_TO_WIN)
			_round_ko_recorded = true
		var winner_name := _resolve_fighter_display_name(f1 if winner_idx == 0 else f2, "P%d" % (winner_idx + 1))
		match_status_banner.visible = true
		match_status_title.text = "K.O."
		match_status_subtitle.text = "%s CLAIMS ROUND %d" % [winner_name, _last_round_number]
	elif timer_frames <= 0:
		match_status_banner.visible = true
		match_status_title.text = "TIME OVER"
		if hp1 == hp2:
			match_status_subtitle.text = "DRAW GAME"
		else:
			var leader := _resolve_fighter_display_name(f1 if hp1 > hp2 else f2, "P1" if hp1 > hp2 else "P2")
			match_status_subtitle.text = "%s WINS BY VITALITY" % leader
	elif p1_lockout or p2_lockout:
		var locked_fighter: Dictionary = f1 if p1_lockout else f2
		var victim := _resolve_fighter_display_name(locked_fighter, "P1" if p1_lockout else "P2")
		var rem := maxi(0, SYSTEM_LOCKOUT_DURATION_FRAMES - int(locked_fighter.get("action_frame", 0)))
		match_status_banner.visible = true
		match_status_title.text = "SYSTEM LOCKOUT"
		match_status_subtitle.text = "%s — %df UNTECHABLE CRUMPLE" % [victim, rem]
	else:
		match_status_banner.visible = false

	p1_round_pip_1.color = COLOR_PIP_P1_WON if _rounds_won[0] >= 1 else COLOR_PIP_OFF
	p1_round_pip_2.color = COLOR_PIP_P1_WON if _rounds_won[0] >= 2 else COLOR_PIP_OFF
	p2_round_pip_1.color = COLOR_PIP_P2_WON if _rounds_won[1] >= 1 else COLOR_PIP_OFF
	p2_round_pip_2.color = COLOR_PIP_P2_WON if _rounds_won[1] >= 2 else COLOR_PIP_OFF

func _update_combos_and_callouts(snapshot: Dictionary, f1: Dictionary, f2: Dictionary) -> void:
	var c1 := int(f1.get("combo_count", 0))
	var c2 := int(f2.get("combo_count", 0))

	if c1 == 0:
		_combo_damage[0] = 0
	if c2 == 0:
		_combo_damage[1] = 0

	# If mock preview starts mid-combo with no prior frame delta, estimate from opponent missing HP.
	if c1 >= 2 and _combo_damage[0] == 0:
		_combo_damage[0] = maxi(0, int(f2.get("max_hp", 0)) - int(f2.get("hp", 0)))
	if c2 >= 2 and _combo_damage[1] == 0:
		_combo_damage[1] = maxi(0, int(f1.get("max_hp", 0)) - int(f1.get("hp", 0)))

	p1_combo_label.visible = c1 >= 2
	p1_combo_damage_label.visible = c1 >= 2 and _combo_damage[0] > 0
	if c1 >= 2:
		p1_combo_label.text = "%d HITS" % c1
		p1_combo_damage_label.text = "DAMAGE: %d" % _combo_damage[0]

	p2_combo_label.visible = c2 >= 2
	p2_combo_damage_label.visible = c2 >= 2 and _combo_damage[1] > 0
	if c2 >= 2:
		p2_combo_label.text = "%d HITS" % c2
		p2_combo_damage_label.text = "DAMAGE: %d" % _combo_damage[1]

	var sfx_events: Array = snapshot.get("sfx_events", [])
	var vfx_events: Array = snapshot.get("vfx_events", [])

	var has_counter := _has_sfx(sfx_events, SFX_COUNTER_HIT, "CounterHit")
	var has_perfect_deflect := _has_sfx(sfx_events, SFX_PERFECT_DEFLECT, "PerfectDeflectClang") or _has_vfx(vfx_events, VFX_PERFECT_DEFLECT, "PerfectDeflectBurst")
	var has_breach := _has_sfx(sfx_events, SFX_BREACH_CONNECT, "BreachImpactConnect") or _has_vfx(vfx_events, VFX_BREACH_IMPACT, "BreachImpactArc")
	var has_throw_tech := _has_sfx(sfx_events, SFX_THROW_TECH, "ThrowTech")
	var has_super := _has_sfx(sfx_events, SFX_SUPER_L1, "SuperActivateL1") or _has_sfx(sfx_events, SFX_SUPER_L2, "SuperActivateL2") or _has_sfx(sfx_events, SFX_SUPER_L3, "SuperActivateL3") or _has_vfx(vfx_events, VFX_SUPER_FREEZE, "SuperFreezeFlare")
	var has_hit := _has_sfx(sfx_events, SFX_HIT_LIGHT, "HitLight") or _has_sfx(sfx_events, SFX_HIT_MEDIUM, "HitMedium") or _has_sfx(sfx_events, SFX_HIT_HEAVY, "HitHeavy") or _has_vfx(vfx_events, VFX_HIT_LIGHT, "HitSparkLight") or _has_vfx(vfx_events, VFX_HIT_MEDIUM, "HitSparkMedium") or _has_vfx(vfx_events, VFX_HIT_HEAVY, "HitSparkHeavy")

	var p1_action := int(f1.get("action_id", 0))
	var p2_action := int(f2.get("action_id", 0))

	if p1_action == ACTION_PERFECT_DEFLECT or (has_perfect_deflect and p2_action != ACTION_PERFECT_DEFLECT):
		_trigger_callout(0, "PERFECT DEFLECT!", COLOR_READY_LV1)
	if p2_action == ACTION_PERFECT_DEFLECT:
		_trigger_callout(1, "PERFECT DEFLECT!", COLOR_READY_LV1)

	if has_throw_tech:
		_trigger_callout(0, "THROW TECH!", COLOR_ADV_EVEN)
		_trigger_callout(1, "THROW TECH!", COLOR_ADV_EVEN)

	if p2_action == ACTION_SYSTEM_LOCKOUT:
		_trigger_callout(0, "SYSTEM LOCKOUT!", COLOR_OC_LOCKOUT)
	elif p1_action == ACTION_SYSTEM_LOCKOUT:
		_trigger_callout(1, "SYSTEM LOCKOUT!", COLOR_OC_LOCKOUT)
	elif has_breach:
		var attacker := 0 if p1_action == ACTION_BREACH_IMPACT or p2_action == ACTION_HITSTUN else 1
		_trigger_callout(attacker, "BREACH IMPACT!", COLOR_OC_LOCKOUT)
	elif has_super:
		var super_user := 0
		if p2_action >= 1000 and p1_action < 1000:
			super_user = 1
		_trigger_callout(super_user, "OVERRIDE!", COLOR_READY_LV3)
	elif has_counter:
		var counter_attacker := 0 if p2_action == ACTION_HITSTUN or int(f1.get("frame_advantage", 0)) >= 0 else 1
		_trigger_callout(counter_attacker, "COUNTER HIT!", COLOR_READY_LV2)
	elif has_hit:
		var hit_attacker := 0 if p2_action == ACTION_HITSTUN or c1 > 0 else 1
		var defender_prev := _prev_action_id[1 - hit_attacker]
		if defender_prev >= 1000 or defender_prev == ACTION_THROW_STARTUP:
			_trigger_callout(hit_attacker, "PUNISH COUNTER!", COLOR_READY_LV3)
		else:
			_trigger_callout(hit_attacker, "HIT!", COLOR_READY_LV1)

func _trigger_callout(player_index: int, message: String, tint: Color) -> void:
	var label := p1_callout_label if player_index == 0 else p2_callout_label
	label.text = message
	label.add_theme_color_override("font_color", tint)
	label.visible = true
	_callout_timer[player_index] = CALLOUT_DURATION_SECONDS

func _has_sfx(events: Array, numeric_id: int, enum_name: String) -> bool:
	for ev in events:
		if ev is Dictionary:
			var raw: Variant = ev.get("sound_cue_id", 0)
			if raw is int and raw == numeric_id:
				return true
			if raw is float and int(raw) == numeric_id:
				return true
			if raw is String and raw == enum_name:
				return true
	return false

func _has_vfx(events: Array, numeric_id: int, enum_name: String) -> bool:
	for ev in events:
		if ev is Dictionary:
			var raw: Variant = ev.get("effect_id", 0)
			if raw is int and raw == numeric_id:
				return true
			if raw is float and int(raw) == numeric_id:
				return true
			if raw is String and raw == enum_name:
				return true
	return false

func _update_frame_meter_readout(snapshot: Dictionary, f1: Dictionary, f2: Dictionary) -> void:
	var adv1 := int(f1.get("frame_advantage", 0))
	var adv2 := int(f2.get("frame_advantage", 0))
	var tick := int(snapshot.get("frame_number", 0))
	var hitstop := maxi(int(f1.get("hitstop_remaining", 0)), int(f2.get("hitstop_remaining", 0)))

	p1_adv_badge.text = "P1 ADV: %+df" % adv1
	p1_adv_badge.add_theme_color_override("font_color", _advantage_color(adv1))

	p2_adv_badge.text = "P2 ADV: %+df" % adv2
	p2_adv_badge.add_theme_color_override("font_color", _advantage_color(adv2))

	var p1_act := _resolve_action_display_name(f1)
	var p2_act := _resolve_action_display_name(f2)
	var p1_f := int(f1.get("action_frame", 0))
	var p2_f := int(f2.get("action_frame", 0))
	var p1_phase: String = frame_meter_strip.get_latest_phase_name(0)
	var p2_phase: String = frame_meter_strip.get_latest_phase_name(1)

	frame_adv_label.text = "FRAME METER | P1 %s(F%d:%s) vs P2 %s(F%d:%s) | HITSTOP: %df | TICK: %d" % [
		p1_act, p1_f, p1_phase, p2_act, p2_f, p2_phase, hitstop, tick
	]

func _advantage_color(adv: int) -> Color:
	if adv > 0:
		return COLOR_ADV_PLUS
	if adv < 0:
		return COLOR_ADV_MINUS
	return COLOR_ADV_EVEN

func _update_damage_trails(delta: float) -> void:
	var bars: Array[ProgressBar] = [p1_trail_bar, p2_trail_bar]
	var hp_bars: Array[ProgressBar] = [p1_hp_bar, p2_hp_bar]
	for idx in range(2):
		var target_hp: float = hp_bars[idx].value
		if _trail_hp[idx] <= target_hp:
			_trail_hp[idx] = target_hp
			bars[idx].value = target_hp
			continue
		if _trail_hold_timer[idx] > 0.0:
			_trail_hold_timer[idx] = maxf(0.0, _trail_hold_timer[idx] - delta)
		else:
			_trail_hp[idx] = maxf(target_hp, _trail_hp[idx] - TRAIL_DRAIN_PER_SEC * delta)
		bars[idx].value = _trail_hp[idx]

func _update_callout_timers(delta: float) -> void:
	var labels: Array[Label] = [p1_callout_label, p2_callout_label]
	for idx in range(2):
		if _callout_timer[idx] > 0.0:
			_callout_timer[idx] -= delta
			if _callout_timer[idx] <= 0.0:
				labels[idx].visible = false

func _update_warning_pulses() -> void:
	var pulse := 0.55 + 0.45 * absf(sin(_pulse_clock * 7.5))
	var state_labels: Array[Label] = [p1_oc_state_label, p2_oc_state_label]
	var chevrons: Array[Control] = [p1_hazard_chevron, p2_hazard_chevron]
	for idx in range(2):
		if _in_meltdown[idx] or _in_lockout[idx]:
			state_labels[idx].modulate.a = pulse
			if chevrons[idx] != null and chevrons[idx].has_method("set_alert_flashing"):
				chevrons[idx].call("set_alert_flashing", true, _pulse_clock)
		else:
			state_labels[idx].modulate.a = 1.0
			if chevrons[idx] != null and chevrons[idx].has_method("set_alert_flashing"):
				chevrons[idx].call("set_alert_flashing", false, 0.0)

func open_pause_menu() -> void:
	if _is_paused:
		return
	_is_paused = true
	pause_menu_overlay.visible = true
	_sync_training_option_labels()
	# Mandatory Day-1 console gamepad focus on menu open.
	resume_button.grab_focus()
	pause_state_changed.emit(true)

func close_pause_menu() -> void:
	if not _is_paused:
		return
	_is_paused = false
	pause_menu_overlay.visible = false
	if release_focus_during_combat:
		_release_gui_focus()
	elif training_frame_meter.visible:
		pause_menu_button.grab_focus()
	pause_state_changed.emit(false)

func _on_toggle_hitboxes_pressed() -> void:
	_hitboxes_enabled = not _hitboxes_enabled
	_sync_training_option_labels()
	hitbox_overlay_toggled.emit(_hitboxes_enabled)

func _on_toggle_frame_meter_pressed() -> void:
	_frame_meter_visible = not _frame_meter_visible
	frame_meter_strip.visible = _frame_meter_visible
	frame_meter_legend.visible = _frame_meter_visible
	p1_adv_badge.visible = _frame_meter_visible
	frame_adv_label.visible = _frame_meter_visible
	p2_adv_badge.visible = _frame_meter_visible
	_sync_training_option_labels()
	frame_meter_toggled.emit(_frame_meter_visible)

func _on_cycle_dummy_guard_pressed() -> void:
	_cycle_dummy_guard(1)

func _cycle_dummy_guard(step_dir: int) -> void:
	var count := DUMMY_GUARD_MODES.size()
	_dummy_guard_index = (_dummy_guard_index + step_dir + count) % count
	_sync_training_option_labels()
	dummy_guard_mode_changed.emit(DUMMY_GUARD_MODES[_dummy_guard_index])

func _on_reset_positions_pressed() -> void:
	frame_meter_strip.clear_history()
	_hp_prev = [-1, -1]
	_combo_damage = [0, 0]
	_round_ko_recorded = false
	match_status_banner.visible = false
	p1_callout_label.visible = false
	p2_callout_label.visible = false
	if _is_paused:
		close_pause_menu()
	if not _using_live_bridge:
		load_mock_snapshot()
	reset_positions_requested.emit()

func _on_quit_match_pressed() -> void:
	quit_match_requested.emit()

func _sync_training_option_labels() -> void:
	var hb_state := "ON" if _hitboxes_enabled else "OFF"
	var fm_state := "ON" if _frame_meter_visible else "OFF"
	var guard_mode: String = DUMMY_GUARD_MODES[_dummy_guard_index]

	toggle_hitboxes_button.text = "Hitboxes: %s" % hb_state
	toggle_frame_meter_button.text = "Frame Meter: %s" % fm_state
	dummy_guard_button.text = "Dummy Guard: %s" % guard_mode

	pause_toggle_hitboxes_button.text = "Hitbox Overlay: %s" % hb_state
	pause_toggle_frame_meter_button.text = "Frame Meter: %s" % fm_state
	pause_dummy_guard_button.text = "Dummy Guard: %s" % guard_mode

func get_hud_state() -> Dictionary:
	return {
		"using_live_bridge": _using_live_bridge,
		"is_paused": _is_paused,
		"hitboxes_enabled": _hitboxes_enabled,
		"frame_meter_visible": _frame_meter_visible,
		"dummy_guard_mode": DUMMY_GUARD_MODES[_dummy_guard_index],
		"rounds_won": _rounds_won.duplicate(),
	}
