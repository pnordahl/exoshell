extends SceneTree

## Milestone M1 Unified End-to-End Headless Integration Verification.
## Run via:
##   Godot --headless --path client --script res://scripts/verify_m1_integration.gd

var _failures: Array[String] = []
var _main: Node = null
var _ran: bool = false

func _assert(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append(msg)
		printerr("[M1 FAIL] %s" % msg)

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
		print("M1_INTEGRATION_PASS: Arena + ExoshellSimBridge(YAML+P2P) + MatchHUD + SfxBusAdapter verified end-to-end")
		quit(0)
	else:
		printerr("M1_INTEGRATION_FAIL (%d errors)" % _failures.size())
		quit(1)
	return true

func _run_assertions() -> void:
	_assert(_main != null and _main.is_node_ready(), "MainMatch did not finish _ready()")
	_assert(_main.arena != null and _main.arena.is_live_sim_active(), "ExoshellSimBridge GDExtension must be live")
	_assert(_main.hud != null and _main.hud.is_node_ready(), "MatchHUD must be mounted and ready")
	_assert(_main.sfx_adapter != null, "ExoshellSfxBusAdapter must be mounted")

	var topo: Dictionary = _main.sfx_adapter.verify_bus_topology()
	_assert(bool(topo.get("ok", false)), "AudioServer bus topology invalid: %s" % str(topo.get("errors", [])))
	_assert(_main.hud.source_badge_label.text == "LIVE 60FPS", "HUD must switch to LIVE 60FPS mode (got '%s')" % _main.hud.source_badge_label.text)

	# Pause automatic physics stepping while driving 120 explicit deterministic ticks.
	_main._on_pause_state_changed(true)
	_main._on_reset_positions_requested()

	# 1. Step 120 live frames exercising movement, normals, Breach Impact, and SFX/HUD sync.
	var saw_sfx := false
	for tick in range(120):
		var p1_bits := 0
		var p2_bits := 0
		if tick < 20:
			p1_bits = 1 << 3 # RIGHT
			p2_bits = 1 << 2 # LEFT
		elif tick == 20:
			p1_bits = 1 << 4 # LP
		elif tick == 45:
			p1_bits = 1 << 12 # MACRO_BREACH
		var snap: Dictionary = _main.step_deterministic_tick(p1_bits, p2_bits)
		var sfx_events: Array = snap.get("sfx_events", [])
		if not sfx_events.is_empty():
			saw_sfx = true

	_assert(int(_main._last_snapshot.get("frame_number", 0)) == 120, "Expected 120 frames stepped (got %d)" % int(_main._last_snapshot.get("frame_number", 0)))
	_assert(saw_sfx, "Expected at least one live SfxEvent emitted across 120 ticks")
	_assert(int(_main.hud.p1_hp_bar.max_value) == 10000, "HUD P1 max HP must reflect Vex-09 (10000)")
	_assert(int(_main.hud.p2_hp_bar.max_value) == 11500, "HUD P2 max HP must reflect Kiln-4 (11500)")

	# 2. Verify HUD <-> Arena & Training Dummy wiring
	_main.hud.hitbox_overlay_toggled.emit(false)
	_assert(not _main.arena.debug_overlay.overlay_enabled, "HUD hitbox toggle must disable DebugBoxOverlay")
	_main.hud.hitbox_overlay_toggled.emit(true)
	_assert(_main.arena.debug_overlay.overlay_enabled, "HUD hitbox toggle must re-enable DebugBoxOverlay")

	_main.hud.dummy_guard_mode_changed.emit("GUARD ALL")
	var guard_bits: int = _main._compute_training_dummy_bits(_main._last_snapshot)
	_assert(guard_bits == (1 << 3) or guard_bits == (1 << 2), "GUARD ALL dummy must output hold-back direction")

	# 3. Verify clean reset
	_main.hud.reset_positions_requested.emit()
	_assert(int(_main._last_snapshot.get("frame_number", -1)) == 0, "Reset positions must reset sim frame to 0")

	# 4. Verify controller InputMap & Pause/Debug menu navigation (no combat focus theft)
	var accept_has_joy_a := false
	for ev in InputMap.action_get_events("ui_accept"):
		if ev is InputEventJoypadButton and ev.button_index == JOY_BUTTON_A:
			accept_has_joy_a = true
	_assert(accept_has_joy_a, "ui_accept must include JOY_BUTTON_A (A / Cross)")

	var cancel_has_joy_b := false
	for ev in InputMap.action_get_events("ui_cancel"):
		if ev is InputEventJoypadButton and ev.button_index == JOY_BUTTON_B:
			cancel_has_joy_b = true
	_assert(cancel_has_joy_b, "ui_cancel must include JOY_BUTTON_B (B / Circle)")

	_assert(_main.hud.get_viewport().gui_get_focus_owner() == null, "HUD must not steal controller focus during live combat")

	# Pressing ui_cancel (B/Circle = MK) during live combat must NOT open pause
	var ev_cancel := InputEventAction.new()
	ev_cancel.action = "ui_cancel"
	ev_cancel.pressed = true
	_main.hud._input(ev_cancel)
	_assert(not _main.hud.pause_menu_overlay.visible, "ui_cancel must not open Pause Menu during live combat")

	# Pressing ui_pause (Start) opens Pause Menu with focus on Resume
	var ev_pause := InputEventAction.new()
	ev_pause.action = "ui_pause"
	ev_pause.pressed = true
	_main.hud._input(ev_pause)
	_assert(_main.hud.pause_menu_overlay.visible, "ui_pause must open Pause Menu")
	_assert(_main.hud.resume_button.has_focus(), "Resume button must grab controller focus on Pause open")

	# Pressing ui_right on Frame Meter row toggles Frame Meter cleanly
	_main.hud.pause_toggle_frame_meter_button.grab_focus()
	var ev_right := InputEventAction.new()
	ev_right.action = "ui_right"
	ev_right.pressed = true
	_main.hud._input(ev_right)
	_assert(not _main.hud.frame_meter_strip.visible, "ui_right on Frame Meter pause button must toggle OFF")
	_main.hud._input(ev_right)
	_assert(_main.hud.frame_meter_strip.visible, "ui_right again must toggle Frame Meter back ON")

	# Pressing ui_cancel (B/Circle) closes Pause Menu and releases focus cleanly
	_main.hud._input(ev_cancel)
	_assert(not _main.hud.pause_menu_overlay.visible, "ui_cancel while paused must close Pause Menu")
	_assert(_main.hud.get_viewport().gui_get_focus_owner() == null, "Closing Pause Menu must release GUI focus back to combat")
	_assert(_main._unpause_grace_frames > 0, "Closing Pause Menu must arm post-unpause input grace frames")

	# Instant live shortcut ui_toggle_frame_meter (R3 / F2) toggles cleanly once
	var ev_fm := InputEventAction.new()
	ev_fm.action = "ui_toggle_frame_meter"
	ev_fm.pressed = true
	_main.hud._input(ev_fm)
	_assert(not _main.hud.frame_meter_strip.visible, "ui_toggle_frame_meter shortcut must hide Frame Meter")
	_main.hud._input(ev_fm)
	_assert(_main.hud.frame_meter_strip.visible, "ui_toggle_frame_meter shortcut must show Frame Meter")
