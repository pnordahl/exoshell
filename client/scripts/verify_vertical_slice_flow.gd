extends SceneTree

## Stage 2 Controller-Ready Playable Vertical Slice Headless Verification.
## Verifies:
## 1. Title / Mode Select -> Character Select (all 4 EXOSHELL fighters) -> Stage Select (all 3 stages)
## 2. Explicit 4-way gamepad `focus_neighbor_*` wiring on every menu button (zero mouse required)
## 3. Local Versus, Player vs. CPU (deterministic `qa-sim` AI tiers), and Training Mode launches
## 4. Hitbox/Hurtbox/Pushbox toggle, live Frame Meter, hit-stop visual micro-vibration, and SFX triggers.

var _failures: Array[String] = []
var _main: Node = null
var _ran: bool = false

func _assert(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append(msg)
		printerr("[STAGE2 FAIL] %s" % msg)

func _initialize() -> void:
	var packed: PackedScene = load("res://scenes/main_match.tscn")
	_assert(packed != null, "Failed to load res://scenes/main_match.tscn")
	if packed == null:
		quit(1)
		return
	_main = packed.instantiate()
	root.add_child(_main)

func _process(_delta: float) -> bool:
	if _ran:
		return true
	_ran = true
	_run_assertions()
	if _failures.is_empty():
		print("STAGE2_VERTICAL_SLICE_PASS: Title->CharSelect(4)->StageSelect(3) + LocalVersus + VsCPU(qa-sim AI) + TrainingMode + FocusNav + HitstopVibration + Audio verified")
		quit(0)
	else:
		printerr("STAGE2_VERTICAL_SLICE_FAIL (%d errors)" % _failures.size())
		quit(1)
	return true

func _verify_button_focus(btn: Button, ctx: String) -> void:
	_assert(btn != null, "Missing button in %s" % ctx)
	if btn == null:
		return
	_assert(btn.focus_mode == Control.FOCUS_ALL, "%s.%s missing FOCUS_ALL" % [ctx, btn.name])
	for prop in ["focus_neighbor_top", "focus_neighbor_bottom", "focus_neighbor_left", "focus_neighbor_right"]:
		var np: NodePath = btn.get(prop)
		_assert(not np.is_empty(), "%s.%s missing %s" % [ctx, btn.name, prop])
		var target := btn.get_node_or_null(np)
		_assert(target is Button, "%s.%s.%s does not resolve to Button" % [ctx, btn.name, prop])

func _run_assertions() -> void:
	_assert(_main != null and _main.is_node_ready(), "MainMatch did not finish _ready()")
	_assert(_main.menu_shell != null, "VerticalSliceMenu must be mounted")

	# 1. Open Title / Mode Select and verify gamepad focus & explicit 4-way neighbors
	_main.open_title_menu()
	var menu: Control = _main.menu_shell
	_assert(menu.visible, "VerticalSliceMenu must be visible after open_title_menu()")
	_assert(not _main.hud.visible, "MatchHUD must stay hidden while menu is open")
	_assert(menu._mode_buttons.size() == 4, "Expected 4 mode buttons on Title screen")
	for btn in menu._mode_buttons:
		_verify_button_focus(btn, "TitleMode")
	_assert(menu._mode_buttons[0].has_focus(), "First mode button must hold initial gamepad focus")

	# 2. Traverse Player vs. CPU -> Character Select P1 (OPTIC KANE=4) -> Character Select P2 (NULL-0=2, Grandmaster) -> Stage Select (MAGLEV 00)
	menu._mode_buttons[1].pressed.emit() # PLAYER VS. CPU
	_assert(menu.current_screen == menu.Screen.CHAR_SELECT_P1, "Expected CHAR_SELECT_P1 after selecting VS CPU")
	_assert(menu._fighter_buttons.size() == 4, "Expected all 4 EXOSHELL fighters on Character Select")
	for btn in menu._fighter_buttons:
		_verify_button_focus(btn, "CharSelect")
	_verify_button_focus(menu._cpu_tier_button, "CharSelect")
	_verify_button_focus(menu._char_back_button, "CharSelect")

	# Cycle CPU tier twice (veteran -> master -> grandmaster)
	menu._cpu_tier_button.pressed.emit()
	menu._cpu_tier_button.pressed.emit()
	_assert(str(menu.CPU_TIERS[menu.cpu_tier_index]) == "grandmaster", "Expected CPU tier grandmaster")

	# Pick P1 = OPTIC KANE (index 3 -> id 4), P2 = NULL-0 (index 1 -> id 2)
	menu._fighter_buttons[3].pressed.emit()
	_assert(menu.current_screen == menu.Screen.CHAR_SELECT_P2, "Expected CHAR_SELECT_P2 after locking P1")
	menu._fighter_buttons[1].pressed.emit()
	_assert(menu.current_screen == menu.Screen.STAGE_SELECT, "Expected STAGE_SELECT after locking P2")
	_assert(menu._stage_buttons.size() == 3, "Expected all 3 canonical EXOSHELL stages")
	for btn in menu._stage_buttons:
		_verify_button_focus(btn, "StageSelect")
	_verify_button_focus(menu._stage_back_button, "StageSelect")

	# Launch on MAGLEV 00 (index 1)
	menu._stage_buttons[1].pressed.emit()
	_assert(not menu.visible, "Menu must close on stage selection")
	_assert(_main.hud.visible, "MatchHUD must show after match launch")
	_assert(_main.arena.stage_id == "maglev_00", "Expected mounted stage maglev_00, got %s" % str(_main.arena.stage_id))
	_assert(bool(_main.arena.sim_bridge.call("is_cpu_enabled")), "VS_CPU must enable qa-sim CPU opponent on bridge")
	_assert(str(_main.arena.sim_bridge.call("get_cpu_tier")) == "grandmaster", "Expected CPU tier grandmaster on bridge")
	_assert(_main.hud.p1_name.text == "OPTIC-KANE", "Expected P1 OPTIC-KANE on HUD, got %s" % _main.hud.p1_name.text)
	_assert(_main.hud.p2_name.text == "NULL-0", "Expected P2 NULL-0 on HUD, got %s" % _main.hud.p2_name.text)

	# Step 90 ticks vs CPU and confirm deterministic AI acts & moves P2
	var start_p2: Vector2 = _main.arena.sim_bridge.call("get_fighter_position", 1)
	var cpu_moved := false
	for tick in range(90):
		var p1_bits := (1 << 3) if tick < 30 else (1 << 4 if tick == 30 else 0)
		_main.step_deterministic_vs_cpu_tick(p1_bits)
		var cur_p2: Vector2 = _main.arena.sim_bridge.call("get_fighter_position", 1)
		if cur_p2.distance_to(start_p2) > 0.05:
			cpu_moved = true
	_assert(cpu_moved, "Deterministic qa-sim CPU opponent must actively move/fight")

	# 3. Launch LOCAL VERSUS on TEST BAY 04 (KILN-4 vs VEX-09)
	_main.launch_configured_match({
		"mode": _main.MODE_LOCAL_VERSUS,
		"p1_fighter_id": 3,
		"p2_fighter_id": 1,
		"stage_id": "test_bay_04",
	})
	_assert(_main.arena.stage_id == "test_bay_04", "Expected mounted stage test_bay_04")
	_assert(not bool(_main.arena.sim_bridge.call("is_cpu_enabled")), "LOCAL_VERSUS must disable CPU opponent")
	_assert(not _main.hud.training_frame_meter.visible, "LOCAL_VERSUS should hide Training Frame Meter by default")
	_assert(not _main.arena.debug_overlay.overlay_enabled, "LOCAL_VERSUS should hide debug boxes by default")

	# 4. Launch TRAINING MODE on DECK 09 // RAINFALL (VEX-09 vs NULL-0) & verify Hitboxes, Frame Meter, Hit-stop Vibration, SFX
	_main.launch_configured_match({
		"mode": _main.MODE_TRAINING,
		"p1_fighter_id": 1,
		"p2_fighter_id": 2,
		"stage_id": "deck_09_rainfall",
	})
	_assert(_main.arena.stage_id == "deck_09_rainfall", "Expected mounted stage deck_09_rainfall")
	_assert(_main.hud.training_frame_meter.visible, "TRAINING mode must show Frame Meter")
	_assert(_main.arena.debug_overlay.overlay_enabled, "TRAINING mode must enable Hitbox/Hurtbox/Pushbox overlay")

	# Walk together and land a standing LP to verify live hit-stop visual micro-vibration & audio dispatch
	var saw_hitstop_vib := false
	var saw_sfx := false
	for tick in range(95):
		var p1_b := (1 << 3) if tick < 42 else ((1 << 4) if tick == 42 else 0)
		var p2_b := (1 << 2) if tick < 42 else 0
		var snap: Dictionary = _main.step_deterministic_tick(p1_b, p2_b)
		if not snap.get("sfx_events", []).is_empty():
			saw_sfx = true
		var f0: Dictionary = snap["fighters"][0]
		if int(f0.get("hitstop_remaining", 0)) > 0:
			var sim_x := float(f0["position_world"].x)
			var vis_x: float = _main.arena.fighter_p1_root.position.x
			if absf(vis_x - sim_x) > 0.01:
				saw_hitstop_vib = true
	_assert(saw_sfx, "Training combat must emit SfxEvents")
	_assert(saw_hitstop_vib, "Hit-stop must apply decoupled visual micro-vibration without mutating sim position")

	# 5. Confirm Return to Menu via Pause -> Quit works cleanly
	_main._on_quit_match_requested()
	_assert(menu.visible and not _main.hud.visible, "Quit from Pause must return cleanly to EXOSHELL Title Menu")
