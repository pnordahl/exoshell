extends SceneTree

## Headless Godot 4.8 runtime verification suite for WS6 `match_hud.tscn`.
## Run via:
##   Godot --headless --path client --script res://ui/scripts/verify_hud_runtime.gd

var _failures: Array[String] = []
var _hud: Control = null
var _ran: bool = false

func _assert(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append(msg)
		push_error("[FAIL] " + msg)

func _initialize() -> void:
	var packed: PackedScene = load("res://ui/scenes/match_hud.tscn")
	_assert(packed != null, "Failed to load res://ui/scenes/match_hud.tscn")
	if packed == null:
		quit(1)
		return

	_hud = packed.instantiate()
	root.add_child(_hud)

func _process(_delta: float) -> bool:
	if _ran:
		return true
	_ran = true
	_run_assertions()
	if _failures.is_empty():
		print("GODOT_HUD_RUNTIME_VERIFICATION_PASS: 11/11 buttons focus-verified, mock+live snapshots+Meltdown+SystemLockout+CriticalFlatline+FrameMeter OK")
		quit(0)
	else:
		print("GODOT_HUD_RUNTIME_VERIFICATION_FAIL (%d errors)" % _failures.size())
		quit(1)
	return true

func _run_assertions() -> void:
	var hud: Control = _hud
	_assert(hud != null and hud.is_node_ready(), "MatchHUD did not complete _ready()")
	if hud == null:
		return

	# 1. Verify standalone mock snapshot hydration (contracts/mocks/sample_frame_snapshot.json)
	_assert(hud.p1_name.text == "VEX-09", "Expected P1 name VEX-09, got %s" % hud.p1_name.text)
	_assert(hud.p2_name.text == "KILN-4", "Expected P2 name KILN-4, got %s" % hud.p2_name.text)
	_assert(int(hud.p1_hp_bar.value) == 9400, "Expected P1 HP 9400, got %d" % int(hud.p1_hp_bar.value))
	_assert(int(hud.p2_hp_bar.value) == 10350, "Expected P2 HP 10350, got %d" % int(hud.p2_hp_bar.value))
	_assert(hud.timer_label.text == "95", "Expected timer 95, got %s" % hud.timer_label.text)
	_assert(hud.p1_combo_label.visible and hud.p1_combo_label.text == "2 HITS", "Expected P1 2 HITS combo")
	_assert(hud.p1_adv_badge.text == "P1 ADV: +4f", "Expected P1 ADV: +4f, got %s" % hud.p1_adv_badge.text)
	_assert(hud.p2_adv_badge.text == "P2 ADV: -4f", "Expected P2 ADV: -4f, got %s" % hud.p2_adv_badge.text)
	_assert(hud.p1_lv1_label.text.contains("RDY"), "Expected P1 LV1 RDY at 1250 mS")
	_assert(hud.p2_lv2_label.text.contains("RDY"), "Expected P2 LV2 RDY at 2000 mS")

	# 2. Verify initial gamepad focus & Pause menu focus transition
	_assert(hud.pause_menu_button.has_focus(), "Expected pause_menu_button to hold initial gamepad focus")
	hud.open_pause_menu()
	_assert(hud.pause_menu_overlay.visible, "Expected PauseMenuOverlay visible when paused")
	_assert(hud.resume_button.has_focus(), "Expected resume_button to grab focus on pause open")

	# Toggle options through pause buttons
	hud.pause_toggle_hitboxes_button.pressed.emit()
	_assert(hud.toggle_hitboxes_button.text == "Hitboxes: OFF", "Hitboxes toggle did not sync")
	hud.pause_toggle_frame_meter_button.pressed.emit()
	_assert(not hud.frame_meter_strip.visible, "FrameMeterStrip should hide when toggled OFF")
	hud.pause_toggle_frame_meter_button.pressed.emit()
	_assert(hud.frame_meter_strip.visible, "FrameMeterStrip should reappear when toggled ON")
	hud.pause_dummy_guard_button.pressed.emit()
	_assert(hud.dummy_guard_button.text == "Dummy Guard: GUARD ALL", "Dummy guard did not cycle")

	hud.close_pause_menu()
	_assert(not hud.pause_menu_overlay.visible, "Expected PauseMenuOverlay hidden after resume")
	_assert(hud.pause_menu_button.has_focus(), "Expected focus restored to pause_menu_button")

	# 3. Verify Thermal Meltdown, 82f System Lockout, Critical Rite, and Frame Meter states
	hud.push_live_snapshot({
		"contract_version": 1,
		"frame_number": 300,
		"round_number": 2,
		"round_timer_frames": 3600,
		"fighters": [
			{
				"fighter_id": 1,
				"fighter_slug": "vex-09",
				"in_meltdown": 1,
				"meltdown_timer": 420,
				"overclock_millicells": 0,
				"override_millistocks": 3000,
				"hp": 2000,
				"max_hp": 10000,
				"action_id": 16,
				"action_frame": 12,
				"hitstop_remaining": 0,
				"frame_advantage": -70,
				"combo_count": 0,
				"active_hitboxes": [],
			},
			{
				"fighter_id": 3,
				"fighter_slug": "kiln-4",
				"in_meltdown": 0,
				"meltdown_timer": 0,
				"overclock_millicells": 3000,
				"override_millistocks": 1500,
				"hp": 8000,
				"max_hp": 11500,
				"action_id": 13,
				"action_frame": 2,
				"hitstop_remaining": 11,
				"frame_advantage": 70,
				"combo_count": 3,
				"active_hitboxes": [],
			},
		],
		"vfx_events": [{"effect_id": 7, "severity": 10000}],
		"sfx_events": [{"sound_cue_id": 13, "intensity_bps": 10000}],
	})
	_assert(hud.p1_oc_state_label.text.contains("SYSTEM LOCKOUT"), "Expected SYSTEM LOCKOUT readout on P1")
	_assert(hud.match_status_banner.visible and hud.match_status_title.text == "SYSTEM LOCKOUT", "Expected SYSTEM LOCKOUT banner")
	_assert(hud.p1_lv3_label.text.contains("CRITICAL FLATLINE"), "Expected CRITICAL FLATLINE at <25% HP + 3 stocks")
	_assert(hud.frame_meter_strip.get_latest_phase_name(0) == "LOCKOUT", "Expected LOCKOUT phase on FrameMeterStrip P1")
	_assert(hud.frame_meter_strip.get_latest_phase_name(1) == "INVULN", "Expected INVULN phase on FrameMeterStrip P2")

	# 4. Verify live scene-tree focus_neighbor_* integrity on every Button
	var buttons: Array[Button] = []
	_collect_buttons(hud, buttons)
	_assert(buttons.size() == 11, "Expected 11 interactive Buttons, found %d" % buttons.size())
	for btn in buttons:
		_assert(btn.focus_mode == Control.FOCUS_ALL, "%s missing FOCUS_ALL" % btn.name)
		for prop in ["focus_neighbor_top", "focus_neighbor_bottom", "focus_neighbor_left", "focus_neighbor_right"]:
			var np: NodePath = btn.get(prop)
			_assert(not np.is_empty(), "%s missing %s" % [btn.name, prop])
			var target: Node = btn.get_node_or_null(np)
			_assert(target is Button, "%s.%s does not resolve to a Button" % [btn.name, prop])

func _collect_buttons(node: Node, out: Array[Button]) -> void:
	if node is Button:
		out.append(node)
	for child in node.get_children():
		_collect_buttons(child, out)
