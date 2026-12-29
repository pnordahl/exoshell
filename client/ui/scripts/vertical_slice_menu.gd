extends Control
class_name ExoshellVerticalSliceMenu

## Stage 2 Controller-Ready Vertical Slice Menu Shell (WS6).
## Implements Title / Mode Select -> Character Select (4 EXOSHELL fighters) ->
## Stage Select (3 Graphic Redline stages) using 100% unified Godot InputMap
## and explicit 4-way `focus_neighbor_*` wiring (zero mouse required).

signal match_launch_requested(config: Dictionary)
signal quit_game_requested()

enum Screen {
	TITLE_MODE = 0,
	CHAR_SELECT_P1 = 1,
	CHAR_SELECT_P2 = 2,
	STAGE_SELECT = 3,
}

const MODE_LOCAL_VERSUS := "LOCAL_VERSUS"
const MODE_VS_CPU := "VS_CPU"
const MODE_TRAINING := "TRAINING"

const CPU_TIERS := ["rookie", "operator", "veteran", "master", "grandmaster"]

const ROSTER := [
	{
		"id": 1,
		"slug": "vex-09",
		"name": "VEX-09",
		"archetype": "BALANCED SHOTO",
		"hp": 10000,
		"accent": Color(1.0, 0.23, 0.04, 1.0),
		"summary": "Arc Bolt (236P)  |  Piston Upper (623P)  |  Rail-Slide (214K)",
	},
	{
		"id": 2,
		"slug": "null-0",
		"name": "NULL-0",
		"archetype": "RUSHDOWN / INFILTRATION",
		"hp": 9000,
		"accent": Color(0.83, 1.0, 0.0, 1.0),
		"summary": "Vector Rekka (236P x3)  |  Phase Drift (214K)  |  Synapse Shredder (Air 214P)",
	},
	{
		"id": 3,
		"slug": "kiln-4",
		"name": "KILN-4",
		"archetype": "HEAVY GRAPPLER",
		"hp": 11500,
		"accent": Color(0.95, 0.78, 0.16, 1.0),
		"summary": "Smelter Press (360P)  |  Vapor Lariat (623P)  |  Thermal Vent (236P)",
	},
	{
		"id": 4,
		"slug": "optic-kane",
		"name": "OPTIC KANE",
		"archetype": "ZONER / SETPLAY",
		"hp": 9500,
		"accent": Color(0.0, 0.94, 1.0, 1.0),
		"summary": "Scanline Beam (236P)  |  Survey Trap (214P)  |  Vector Drop (Air 236K)",
	},
]

const STAGES := [
	{
		"id": "deck_09_rainfall",
		"name": "DECK 09 // RAINFALL",
		"tag": "FLAGSHIP ROOFTOP PROVING DECK",
		"summary": "Rain-slicked steel mesh grating, hovering surveillance drones, Swiss telemetry monoliths.",
	},
	{
		"id": "maglev_00",
		"name": "MAGLEV 00",
		"tag": "HIGH-SPEED TRANSIT FREIGHT ROOF",
		"summary": "Brutalist lower-sector tunnels, rhythmic signal-orange gantry sweeps, redline coupler arcs.",
	},
	{
		"id": "test_bay_04",
		"name": "TEST BAY 04",
		"tag": "CALIBRATION CHAMBER",
		"summary": "Painted Swiss measurement grids, overhead floodlight banks, fiber-optic acoustic panels.",
	},
]

var current_screen: int = Screen.TITLE_MODE
var selected_mode: String = MODE_VS_CPU
var selected_p1_id: int = 1
var selected_p2_id: int = 2
var selected_stage_id: String = "deck_09_rainfall"
var cpu_tier_index: int = 2 # veteran

var _title_panel: PanelContainer
var _char_panel: PanelContainer
var _stage_panel: PanelContainer

var _mode_buttons: Array[Button] = []
var _fighter_buttons: Array[Button] = []
var _stage_buttons: Array[Button] = []
var _cpu_tier_button: Button
var _char_back_button: Button
var _stage_back_button: Button

var _char_title_label: Label
var _char_selection_banner: Label
var _char_detail_label: Label
var _stage_summary_label: Label
var _stage_detail_label: Label

func _ready() -> void:
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP
	_build_ui()
	_show_screen(Screen.TITLE_MODE)

func open_menu(screen: int = Screen.TITLE_MODE) -> void:
	visible = true
	_show_screen(screen)

func close_menu() -> void:
	visible = false
	var vp := get_viewport()
	if vp != null:
		var owner := vp.gui_get_focus_owner()
		if owner != null and is_ancestor_of(owner):
			owner.release_focus()

func _input(event: InputEvent) -> void:
	if not visible:
		return

	if event.is_action_pressed("ui_cancel"):
		_handle_back()
		get_viewport().set_input_as_handled()
		return

	var focused := get_viewport().gui_get_focus_owner()
	if focused == _cpu_tier_button and (event.is_action_pressed("ui_left") or event.is_action_pressed("ui_right")):
		var step := 1 if event.is_action_pressed("ui_right") else -1
		_cycle_cpu_tier(step)
		get_viewport().set_input_as_handled()
		return

	if focused == null or not is_ancestor_of(focused):
		if (
			event.is_action_pressed("ui_up")
			or event.is_action_pressed("ui_down")
			or event.is_action_pressed("ui_left")
			or event.is_action_pressed("ui_right")
		):
			_focus_active_screen_default()
			get_viewport().set_input_as_handled()

func _build_ui() -> void:
	var backdrop := ColorRect.new()
	backdrop.name = "BackdropDim"
	backdrop.set_anchors_preset(Control.PRESET_FULL_RECT)
	backdrop.color = Color(0.03, 0.04, 0.055, 0.78)
	add_child(backdrop)

	var root_margin := MarginContainer.new()
	root_margin.name = "RootMargin"
	root_margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	root_margin.add_theme_constant_override("margin_left", 64)
	root_margin.add_theme_constant_override("margin_right", 64)
	root_margin.add_theme_constant_override("margin_top", 44)
	root_margin.add_theme_constant_override("margin_bottom", 36)
	add_child(root_margin)

	var outer_vbox := VBoxContainer.new()
	outer_vbox.name = "OuterVBox"
	outer_vbox.add_theme_constant_override("separation", 18)
	root_margin.add_child(outer_vbox)

	# Top Graphic Redline Swiss-Grid Header
	var header_box := VBoxContainer.new()
	header_box.add_theme_constant_override("separation", 4)
	outer_vbox.add_child(header_box)

	var title_lbl := Label.new()
	title_lbl.name = "BrandTitle"
	title_lbl.text = "EXOSHELL"
	title_lbl.add_theme_font_size_override("font_size", 54)
	title_lbl.add_theme_color_override("font_color", Color(0.95, 0.95, 0.94, 1.0))
	header_box.add_child(title_lbl)

	var subtitle_lbl := Label.new()
	subtitle_lbl.name = "BrandSubtitle"
	subtitle_lbl.text = "OFF-SPEC PROVING CIRCUIT  //  GRAPHIC REDLINE VERTICAL SLICE  //  60.0 FPS DETERMINISTIC"
	subtitle_lbl.add_theme_font_size_override("font_size", 15)
	subtitle_lbl.add_theme_color_override("font_color", Color(1.0, 0.23, 0.04, 1.0))
	header_box.add_child(subtitle_lbl)

	var accent_rule := ColorRect.new()
	accent_rule.custom_minimum_size = Vector2(0, 3)
	accent_rule.color = Color(1.0, 0.23, 0.04, 1.0)
	header_box.add_child(accent_rule)

	var center_holder := CenterContainer.new()
	center_holder.size_flags_vertical = Control.SIZE_EXPAND_FILL
	outer_vbox.add_child(center_holder)

	_title_panel = _build_title_panel()
	center_holder.add_child(_title_panel)

	_char_panel = _build_char_select_panel()
	center_holder.add_child(_char_panel)

	_stage_panel = _build_stage_select_panel()
	center_holder.add_child(_stage_panel)

	# Bottom Controller & Keyboard Control Legend
	var legend_panel := _make_panel(Color(0.05, 0.06, 0.08, 0.92), Color(0.0, 0.94, 1.0, 0.7))
	outer_vbox.add_child(legend_panel)

	var legend_lbl := Label.new()
	legend_lbl.name = "ControlsLegend"
	legend_lbl.text = "MENU: D-PAD / STICK / ARROWS / WASD + A/ENTER (CONFIRM) + B/ESC (BACK)   |   P1: WASD + U/I/O (P) J/K/L (K)   |   P2: ARROWS + 4/5/6 1/2/3   |   F1/L3: HITBOXES   F2/R3: FRAME METER   START/ESC: PAUSE"
	legend_lbl.add_theme_font_size_override("font_size", 13)
	legend_lbl.add_theme_color_override("font_color", Color(0.84, 0.88, 0.92, 0.95))
	legend_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	legend_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	legend_panel.add_child(legend_lbl)

func _build_title_panel() -> PanelContainer:
	var panel := _make_panel(Color(0.055, 0.065, 0.085, 0.95), Color(0.95, 0.95, 0.94, 0.85))
	panel.name = "TitleModePanel"
	panel.custom_minimum_size = Vector2(560, 0)

	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 12)
	panel.add_child(vbox)

	var heading := Label.new()
	heading.text = "SELECT COMBAT PROTOCOL"
	heading.add_theme_font_size_override("font_size", 22)
	heading.add_theme_color_override("font_color", Color(0.0, 0.94, 1.0, 1.0))
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(heading)

	var defs := [
		["LocalVersusButton", "LOCAL VERSUS  //  1P VS 2P", _on_select_local_versus],
		["PlayerVsCpuButton", "PLAYER VS. CPU  //  DETERMINISTIC AI TIERS", _on_select_vs_cpu],
		["TrainingModeButton", "TRAINING MODE  //  FRAME METER & HITBOXES", _on_select_training],
		["QuitGameButton", "EXIT EXOSHELL", _on_quit_pressed],
	]

	_mode_buttons.clear()
	for entry in defs:
		var btn := _make_menu_button(entry[0], entry[1])
		btn.pressed.connect(entry[2])
		vbox.add_child(btn)
		_mode_buttons.append(btn)

	_wire_vertical_focus_loop(_mode_buttons)
	return panel

func _build_char_select_panel() -> PanelContainer:
	var panel := _make_panel(Color(0.055, 0.065, 0.085, 0.95), Color(1.0, 0.23, 0.04, 0.95))
	panel.name = "CharacterSelectPanel"
	panel.custom_minimum_size = Vector2(920, 0)

	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 14)
	panel.add_child(vbox)

	_char_title_label = Label.new()
	_char_title_label.name = "CharSelectHeading"
	_char_title_label.text = "CHARACTER SELECT — PLAYER 1"
	_char_title_label.add_theme_font_size_override("font_size", 24)
	_char_title_label.add_theme_color_override("font_color", Color(0.95, 0.95, 0.94, 1.0))
	_char_title_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_char_title_label)

	_char_selection_banner = Label.new()
	_char_selection_banner.name = "CharSelectionBanner"
	_char_selection_banner.add_theme_font_size_override("font_size", 15)
	_char_selection_banner.add_theme_color_override("font_color", Color(0.83, 1.0, 0.0, 1.0))
	_char_selection_banner.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_char_selection_banner)

	var grid := HBoxContainer.new()
	grid.name = "RosterGrid"
	grid.add_theme_constant_override("separation", 12)
	vbox.add_child(grid)

	_fighter_buttons.clear()
	for idx in range(ROSTER.size()):
		var f: Dictionary = ROSTER[idx]
		var btn := _make_menu_button(
			"FighterBtn_%s" % str(f["slug"]),
			"%s\n%s\n%d HP" % [str(f["name"]), str(f["archetype"]), int(f["hp"])]
		)
		btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		btn.custom_minimum_size = Vector2(190, 112)
		var fid := int(f["id"])
		btn.pressed.connect(_on_fighter_chosen.bind(fid))
		btn.focus_entered.connect(_on_fighter_focused.bind(idx))
		grid.add_child(btn)
		_fighter_buttons.append(btn)

	_char_detail_label = Label.new()
	_char_detail_label.name = "FighterDetailLabel"
	_char_detail_label.add_theme_font_size_override("font_size", 15)
	_char_detail_label.add_theme_color_override("font_color", Color(0.0, 0.94, 1.0, 1.0))
	_char_detail_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_char_detail_label)

	var bottom_row := HBoxContainer.new()
	bottom_row.name = "CharBottomRow"
	bottom_row.add_theme_constant_override("separation", 12)
	vbox.add_child(bottom_row)

	_cpu_tier_button = _make_menu_button("CpuTierButton", "CPU TIER: VETERAN  [< / >]")
	_cpu_tier_button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_cpu_tier_button.pressed.connect(_cycle_cpu_tier.bind(1))
	bottom_row.add_child(_cpu_tier_button)

	_char_back_button = _make_menu_button("CharBackButton", "BACK")
	_char_back_button.custom_minimum_size = Vector2(180, 44)
	_char_back_button.pressed.connect(_handle_back)
	bottom_row.add_child(_char_back_button)

	_wire_char_select_focus()
	return panel

func _build_stage_select_panel() -> PanelContainer:
	var panel := _make_panel(Color(0.055, 0.065, 0.085, 0.95), Color(0.0, 0.94, 1.0, 0.95))
	panel.name = "StageSelectPanel"
	panel.custom_minimum_size = Vector2(880, 0)

	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 14)
	panel.add_child(vbox)

	var heading := Label.new()
	heading.text = "STAGE SELECT — PROVING CIRCUIT"
	heading.add_theme_font_size_override("font_size", 24)
	heading.add_theme_color_override("font_color", Color(0.95, 0.95, 0.94, 1.0))
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(heading)

	_stage_summary_label = Label.new()
	_stage_summary_label.name = "StageMatchupSummary"
	_stage_summary_label.add_theme_font_size_override("font_size", 15)
	_stage_summary_label.add_theme_color_override("font_color", Color(1.0, 0.23, 0.04, 1.0))
	_stage_summary_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_stage_summary_label)

	var stage_row := HBoxContainer.new()
	stage_row.name = "StageRow"
	stage_row.add_theme_constant_override("separation", 12)
	vbox.add_child(stage_row)

	_stage_buttons.clear()
	for idx in range(STAGES.size()):
		var s: Dictionary = STAGES[idx]
		var btn := _make_menu_button(
			"StageBtn_%s" % str(s["id"]),
			"%s\n%s" % [str(s["name"]), str(s["tag"])]
		)
		btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		btn.custom_minimum_size = Vector2(240, 108)
		var sid := str(s["id"])
		btn.pressed.connect(_on_stage_chosen.bind(sid))
		btn.focus_entered.connect(_on_stage_focused.bind(idx))
		stage_row.add_child(btn)
		_stage_buttons.append(btn)

	_stage_detail_label = Label.new()
	_stage_detail_label.name = "StageDetailLabel"
	_stage_detail_label.add_theme_font_size_override("font_size", 14)
	_stage_detail_label.add_theme_color_override("font_color", Color(0.84, 0.88, 0.92, 0.95))
	_stage_detail_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_stage_detail_label)

	_stage_back_button = _make_menu_button("StageBackButton", "BACK TO CHARACTER SELECT")
	_stage_back_button.pressed.connect(_handle_back)
	vbox.add_child(_stage_back_button)

	_wire_stage_select_focus()
	return panel

func _wire_vertical_focus_loop(buttons: Array[Button]) -> void:
	var n := buttons.size()
	for i in range(n):
		var btn := buttons[i]
		var prev_btn := buttons[(i - 1 + n) % n]
		var next_btn := buttons[(i + 1) % n]
		btn.focus_neighbor_top = btn.get_path_to(prev_btn)
		btn.focus_neighbor_bottom = btn.get_path_to(next_btn)
		btn.focus_neighbor_left = btn.get_path_to(btn)
		btn.focus_neighbor_right = btn.get_path_to(btn)

func _wire_char_select_focus() -> void:
	var n := _fighter_buttons.size()
	var lower_left: Button = _cpu_tier_button if _cpu_tier_button.visible else _char_back_button
	for i in range(n):
		var btn := _fighter_buttons[i]
		var left_btn := _fighter_buttons[(i - 1 + n) % n]
		var right_btn := _fighter_buttons[(i + 1) % n]
		var bottom_target := lower_left if i < n - 1 else _char_back_button
		btn.focus_neighbor_left = btn.get_path_to(left_btn)
		btn.focus_neighbor_right = btn.get_path_to(right_btn)
		btn.focus_neighbor_top = btn.get_path_to(bottom_target)
		btn.focus_neighbor_bottom = btn.get_path_to(bottom_target)

	_cpu_tier_button.focus_neighbor_top = _cpu_tier_button.get_path_to(_fighter_buttons[0])
	_cpu_tier_button.focus_neighbor_bottom = _cpu_tier_button.get_path_to(_fighter_buttons[0])
	_cpu_tier_button.focus_neighbor_left = _cpu_tier_button.get_path_to(_char_back_button)
	_cpu_tier_button.focus_neighbor_right = _cpu_tier_button.get_path_to(_char_back_button)

	_char_back_button.focus_neighbor_top = _char_back_button.get_path_to(_fighter_buttons[n - 1])
	_char_back_button.focus_neighbor_bottom = _char_back_button.get_path_to(_fighter_buttons[n - 1])
	var side_target := _cpu_tier_button if _cpu_tier_button.visible else _char_back_button
	_char_back_button.focus_neighbor_left = _char_back_button.get_path_to(side_target)
	_char_back_button.focus_neighbor_right = _char_back_button.get_path_to(side_target)

func _wire_stage_select_focus() -> void:
	var n := _stage_buttons.size()
	for i in range(n):
		var btn := _stage_buttons[i]
		var left_btn := _stage_buttons[(i - 1 + n) % n]
		var right_btn := _stage_buttons[(i + 1) % n]
		btn.focus_neighbor_left = btn.get_path_to(left_btn)
		btn.focus_neighbor_right = btn.get_path_to(right_btn)
		btn.focus_neighbor_top = btn.get_path_to(_stage_back_button)
		btn.focus_neighbor_bottom = btn.get_path_to(_stage_back_button)

	_stage_back_button.focus_neighbor_top = _stage_back_button.get_path_to(_stage_buttons[0])
	_stage_back_button.focus_neighbor_bottom = _stage_back_button.get_path_to(_stage_buttons[0])
	_stage_back_button.focus_neighbor_left = _stage_back_button.get_path_to(_stage_buttons[0])
	_stage_back_button.focus_neighbor_right = _stage_back_button.get_path_to(_stage_buttons[n - 1])

func _show_screen(screen: int) -> void:
	current_screen = screen
	_title_panel.visible = (screen == Screen.TITLE_MODE)
	_char_panel.visible = (screen == Screen.CHAR_SELECT_P1 or screen == Screen.CHAR_SELECT_P2)
	_stage_panel.visible = (screen == Screen.STAGE_SELECT)

	if screen == Screen.CHAR_SELECT_P1 or screen == Screen.CHAR_SELECT_P2:
		_cpu_tier_button.visible = (selected_mode == MODE_VS_CPU)
		_sync_cpu_tier_label()
		_wire_char_select_focus()
		_refresh_char_select_copy()
		_on_fighter_focused(clampi((selected_p1_id if screen == Screen.CHAR_SELECT_P1 else selected_p2_id) - 1, 0, ROSTER.size() - 1))
	elif screen == Screen.STAGE_SELECT:
		_refresh_stage_select_copy()
		_on_stage_focused(0)

	_focus_active_screen_default()

func _focus_active_screen_default() -> void:
	match current_screen:
		Screen.TITLE_MODE:
			if not _mode_buttons.is_empty():
				_mode_buttons[0].grab_focus()
		Screen.CHAR_SELECT_P1:
			var idx := clampi(selected_p1_id - 1, 0, _fighter_buttons.size() - 1)
			_fighter_buttons[idx].grab_focus()
		Screen.CHAR_SELECT_P2:
			var idx := clampi(selected_p2_id - 1, 0, _fighter_buttons.size() - 1)
			_fighter_buttons[idx].grab_focus()
		Screen.STAGE_SELECT:
			if not _stage_buttons.is_empty():
				_stage_buttons[0].grab_focus()

func _refresh_char_select_copy() -> void:
	var mode_label := _mode_display_name(selected_mode)
	var p1_name := _fighter_name_for_id(selected_p1_id)
	if current_screen == Screen.CHAR_SELECT_P1:
		_char_title_label.text = "%s  //  SELECT PLAYER 1" % mode_label
		_char_selection_banner.text = "P1: [SELECTING]    VS    P2: %s" % _fighter_name_for_id(selected_p2_id)
	else:
		var slot2_role := "CPU (%s)" % str(CPU_TIERS[cpu_tier_index]).to_upper() if selected_mode == MODE_VS_CPU else ("TRAINING DUMMY" if selected_mode == MODE_TRAINING else "PLAYER 2")
		_char_title_label.text = "%s  //  SELECT %s" % [mode_label, slot2_role]
		_char_selection_banner.text = "P1: %s [LOCKED]    VS    %s: [SELECTING]" % [p1_name, slot2_role]

func _refresh_stage_select_copy() -> void:
	var p1_name := _fighter_name_for_id(selected_p1_id)
	var p2_name := _fighter_name_for_id(selected_p2_id)
	var extra := "  |  CPU: %s" % str(CPU_TIERS[cpu_tier_index]).to_upper() if selected_mode == MODE_VS_CPU else ""
	_stage_summary_label.text = "%s  //  %s  VS  %s%s" % [_mode_display_name(selected_mode), p1_name, p2_name, extra]

func _sync_cpu_tier_label() -> void:
	if _cpu_tier_button != null:
		_cpu_tier_button.text = "CPU DIFFICULTY TIER: %s   [< / > OR ACCEPT]" % str(CPU_TIERS[cpu_tier_index]).to_upper()

func _cycle_cpu_tier(step: int) -> void:
	cpu_tier_index = (cpu_tier_index + step + CPU_TIERS.size()) % CPU_TIERS.size()
	_sync_cpu_tier_label()
	_refresh_char_select_copy()

func _on_select_local_versus() -> void:
	selected_mode = MODE_LOCAL_VERSUS
	_show_screen(Screen.CHAR_SELECT_P1)

func _on_select_vs_cpu() -> void:
	selected_mode = MODE_VS_CPU
	_show_screen(Screen.CHAR_SELECT_P1)

func _on_select_training() -> void:
	selected_mode = MODE_TRAINING
	_show_screen(Screen.CHAR_SELECT_P1)

func _on_quit_pressed() -> void:
	quit_game_requested.emit()

func _on_fighter_focused(index: int) -> void:
	if index < 0 or index >= ROSTER.size():
		return
	var f: Dictionary = ROSTER[index]
	_char_detail_label.text = "%s (%s) — %s" % [str(f["name"]), str(f["archetype"]), str(f["summary"])]

func _on_fighter_chosen(fighter_id: int) -> void:
	if current_screen == Screen.CHAR_SELECT_P1:
		selected_p1_id = clampi(fighter_id, 1, 4)
		_show_screen(Screen.CHAR_SELECT_P2)
	elif current_screen == Screen.CHAR_SELECT_P2:
		selected_p2_id = clampi(fighter_id, 1, 4)
		_show_screen(Screen.STAGE_SELECT)

func _on_stage_focused(index: int) -> void:
	if index < 0 or index >= STAGES.size():
		return
	var s: Dictionary = STAGES[index]
	_stage_detail_label.text = "%s — %s" % [str(s["name"]), str(s["summary"])]

func _on_stage_chosen(stage_id: String) -> void:
	selected_stage_id = stage_id
	var cfg := {
		"mode": selected_mode,
		"p1_fighter_id": selected_p1_id,
		"p2_fighter_id": selected_p2_id,
		"stage_id": selected_stage_id,
		"cpu_tier": str(CPU_TIERS[cpu_tier_index]),
	}
	close_menu()
	match_launch_requested.emit(cfg)

func _handle_back() -> void:
	match current_screen:
		Screen.STAGE_SELECT:
			_show_screen(Screen.CHAR_SELECT_P2)
		Screen.CHAR_SELECT_P2:
			_show_screen(Screen.CHAR_SELECT_P1)
		Screen.CHAR_SELECT_P1:
			_show_screen(Screen.TITLE_MODE)
		_:
			pass

static func _mode_display_name(mode: String) -> String:
	match mode:
		MODE_LOCAL_VERSUS:
			return "LOCAL VERSUS"
		MODE_VS_CPU:
			return "PLAYER VS. CPU"
		MODE_TRAINING:
			return "TRAINING MODE"
		_:
			return mode

static func _fighter_name_for_id(fid: int) -> String:
	for f in ROSTER:
		if int(f["id"]) == fid:
			return str(f["name"])
	return "VEX-09"

static func _make_panel(bg: Color, border: Color) -> PanelContainer:
	var panel := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.border_width_left = 2
	sb.border_width_top = 2
	sb.border_width_right = 2
	sb.border_width_bottom = 2
	sb.content_margin_left = 22
	sb.content_margin_right = 22
	sb.content_margin_top = 18
	sb.content_margin_bottom = 18
	panel.add_theme_stylebox_override("panel", sb)
	return panel

static func _make_menu_button(btn_name: String, label_text: String) -> Button:
	var btn := Button.new()
	btn.name = btn_name
	btn.text = label_text
	btn.focus_mode = Control.FOCUS_ALL
	btn.custom_minimum_size = Vector2(0, 46)
	btn.add_theme_font_size_override("font_size", 16)
	btn.add_theme_color_override("font_color", Color(0.94, 0.95, 0.96, 1.0))
	btn.add_theme_color_override("font_focus_color", Color(0.05, 0.06, 0.08, 1.0))

	var normal := StyleBoxFlat.new()
	normal.bg_color = Color(0.09, 0.11, 0.14, 0.95)
	normal.border_color = Color(0.35, 0.40, 0.48, 0.9)
	normal.border_width_left = 2
	normal.border_width_top = 2
	normal.border_width_right = 2
	normal.border_width_bottom = 2
	normal.content_margin_left = 14
	normal.content_margin_right = 14
	normal.content_margin_top = 8
	normal.content_margin_bottom = 8

	var focus := StyleBoxFlat.new()
	focus.bg_color = Color(1.0, 0.23, 0.04, 1.0)
	focus.border_color = Color(0.96, 0.96, 0.94, 1.0)
	focus.border_width_left = 3
	focus.border_width_top = 3
	focus.border_width_right = 3
	focus.border_width_bottom = 3
	focus.content_margin_left = 14
	focus.content_margin_right = 14
	focus.content_margin_top = 8
	focus.content_margin_bottom = 8

	var pressed := StyleBoxFlat.new()
	pressed.bg_color = Color(0.83, 1.0, 0.0, 1.0)
	pressed.border_color = Color(0.96, 0.96, 0.94, 1.0)
	pressed.border_width_left = 3
	pressed.border_width_top = 3
	pressed.border_width_right = 3
	pressed.border_width_bottom = 3
	pressed.content_margin_left = 14
	pressed.content_margin_right = 14
	pressed.content_margin_top = 8
	pressed.content_margin_bottom = 8

	btn.add_theme_stylebox_override("normal", normal)
	btn.add_theme_stylebox_override("hover", focus)
	btn.add_theme_stylebox_override("focus", focus)
	btn.add_theme_stylebox_override("pressed", pressed)
	return btn
