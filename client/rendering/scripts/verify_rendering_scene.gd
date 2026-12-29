extends SceneTree

const CombatCameraScript := preload("res://rendering/scripts/combat_camera.gd")
const DebugBoxOverlayScript := preload("res://rendering/scripts/debug_box_overlay.gd")

## Headless verification harness for WS4 (`/client/rendering/`).
## Run with:
##   Godot --headless --path client --script res://rendering/scripts/verify_rendering_scene.gd

var _failures: PackedStringArray = PackedStringArray()
var _arena: Node = null
var _ran: bool = false

func _assert_true(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append("FAIL: " + msg)
		printerr("FAIL: ", msg)

func _initialize() -> void:
	print("[WS4 Verify] Starting Godot 4.8 rendering & GDExtension verification...")
	var packed: PackedScene = load("res://rendering/scenes/greybox_arena.tscn")
	_assert_true(packed != null, "greybox_arena.tscn must load cleanly")
	if packed == null:
		quit(1)
		return
	_arena = packed.instantiate()
	root.add_child(_arena)

func _process(_delta: float) -> bool:
	if _ran:
		return true
	_ran = true
	_run_assertions()
	return true

func _run_assertions() -> void:
	# 1. Verify ExoshellSimBridge GDExtension registration
	var bridge_exists := ClassDB.class_exists(&"ExoshellSimBridge")
	_assert_true(bridge_exists, "ExoshellSimBridge GDExtension class must be loaded")

	_arena.auto_step_simulation = false

	# 2. Verify AssetManifest indirection
	_assert_true(_arena.resolved_rigs.size() == 2, "Expected 2 resolved fighter rigs")
	var rig1: Dictionary = _arena.resolved_rigs[0]
	var rig2: Dictionary = _arena.resolved_rigs[1]
	_assert_true(rig1.get("fighter_slug", "") == "vex-09", "P1 resolved slug must be vex-09")
	_assert_true(rig2.get("fighter_slug", "") == "kiln-4", "P2 resolved slug must be kiln-4")
	_assert_true(rig1.get("resolved_tier", "") in ["L2_3D_BLOCKOUT", "L3_AAA_RIG"], "P1 (VEX-09) must resolve to L2_3D_BLOCKOUT or L3_AAA_RIG benchmark rig")
	_assert_true(rig2.get("resolved_tier", "") in ["L2_3D_BLOCKOUT", "L3_AAA_RIG"], "P2 (KILN-4) must resolve to L2_3D_BLOCKOUT or L3_AAA_RIG rig")
	_assert_true(bool(rig1.get("manifest_loaded", false)), "P1 asset_manifest.json must be loaded")
	_assert_true(bool(rig2.get("manifest_loaded", false)), "P2 asset_manifest.json must be loaded")
	var action_res: Dictionary = _arena.asset_manifest.resolve("fighter:vex-09/action:5_hp")
	_assert_true(action_res.get("resolved_tier", "") in ["L2_3D_BLOCKOUT", "L3_AAA_RIG"], "VEX-09 5_hp clip must resolve to L2_3D_BLOCKOUT or L3_AAA_RIG")
	var kiln_action_res: Dictionary = _arena.asset_manifest.resolve("fighter:kiln-4/action:5_mp")
	_assert_true(kiln_action_res.get("resolved_tier", "") in ["L2_3D_BLOCKOUT", "L3_AAA_RIG"], "KILN-4 5_mp clip must resolve to L2_3D_BLOCKOUT or L3_AAA_RIG")
	var fallback_action_res: Dictionary = _arena.asset_manifest.resolve("fighter:kiln-4/action:nonexistent_action_xyz")
	_assert_true(fallback_action_res.get("resolved_tier", "") == "L0_GREYBOX", "Missing fighter action resolution must fall back cleanly to L0_GREYBOX")

	# 3. Verify live ExoshellSimBridge stepping & full FrameSnapshot telemetry
	_assert_true(_arena.is_live_sim_active(), "GreyboxArena must bind live ExoshellSimBridge")
	if _arena.is_live_sim_active():
		_arena.reset_match(1, 3)
		var bridge: Node = _arena.sim_bridge
		var start_p1: Vector2 = bridge.call("get_fighter_position", 0)
		var start_p2: Vector2 = bridge.call("get_fighter_position", 1)
		_assert_true(start_p1.x < start_p2.x, "P1 must start left of P2")

		# Walk forward + jump + trigger Breach Impact -> Meltdown to verify SFX & trauma
		var saw_sfx := false
		var saw_trauma := false
		var saw_meltdown := false
		for tick in range(30):
			var p1_bits := 0
			if tick < 10:
				p1_bits = (1 << 3) # RIGHT
			elif tick == 10:
				p1_bits = (1 << 0) | (1 << 3) # UP + RIGHT
			elif (tick % 2) == 0:
				p1_bits = (1 << 12) # MACRO_BREACH
			var p2_bits := (1 << 2) if tick < 10 else 0 # LEFT
			bridge.call("step_tick", p1_bits, p2_bits)
			var snap: Dictionary = bridge.call("get_frame_snapshot")
			_arena.apply_snapshot(snap)
			if int(bridge.call("get_sfx_event_count")) > 0:
				saw_sfx = true
			if float(bridge.call("get_camera_trauma")) > 0.0:
				saw_trauma = true
			if bool(bridge.call("is_fighter_in_meltdown", 0)):
				saw_meltdown = true

		_assert_true(int(bridge.call("get_frame_number")) == 30, "Frame number must advance to 30")
		var final_snap: Dictionary = bridge.call("get_frame_snapshot")
		_assert_true(final_snap.has("fighters"), "Snapshot dictionary must include fighters")
		_assert_true(final_snap.has("sfx_events"), "Snapshot dictionary must include sfx_events")
		_assert_true(final_snap.has("vfx_events"), "Snapshot dictionary must include vfx_events")
		_assert_true(final_snap.has("camera_impulses"), "Snapshot dictionary must include camera_impulses")
		var f0: Dictionary = final_snap["fighters"][0]
		for key in [
			"position", "velocity", "facing", "action_id", "action_frame",
			"hitstop_remaining", "hp", "max_hp", "overclock_millicells",
			"override_millistocks", "in_meltdown", "meltdown_timer",
			"in_system_lockout", "pushbox", "active_hitboxes", "active_hurtboxes"
		]:
			_assert_true(f0.has(key), "Fighter snapshot missing key: " + key)

		# Land after jump and drain overclock via Breach Impact whenever idle
		# to confirm Meltdown + SFX + camera trauma across Phase 0 & Phase 1 sim-core.
		for _step_i in range(400):
			var b := (1 << 12) if int(bridge.call("get_fighter_action_id", 0)) == 0 else 0
			bridge.call("step_tick", b, 0)
			if int(bridge.call("get_sfx_event_count")) > 0:
				saw_sfx = true
			if float(bridge.call("get_camera_trauma")) > 0.0:
				saw_trauma = true
			if bool(bridge.call("is_fighter_in_meltdown", 0)):
				saw_meltdown = true
				break
		_assert_true(saw_sfx, "Expected SFX events from live simulation")
		_assert_true(saw_meltdown, "Thermal Meltdown must trigger on Overclock depletion")
		_assert_true(saw_trauma, "Camera trauma must be exposed on Meltdown impulse")

	# 4. Verify debug box overlays (Hitboxes RED, Hurtboxes GREEN, Pushboxes YELLOW) & toggles
	var overlay: DebugBoxOverlayScript = _arena.debug_overlay
	_assert_true(overlay != null, "DebugBoxOverlay node must exist")
	_arena.load_mock_snapshot()
	_assert_true(int(overlay.last_drawn_counts["hitboxes"]) == 1, "Mock snapshot should draw 1 RED hitbox")
	_assert_true(int(overlay.last_drawn_counts["hurtboxes"]) == 2, "Mock snapshot should draw 2 GREEN hurtboxes")
	_assert_true(int(overlay.last_drawn_counts["pushboxes"]) == 2, "Mock snapshot should draw 2 YELLOW pushboxes")

	overlay.toggle_hitboxes()
	_assert_true(int(overlay.last_drawn_counts["hitboxes"]) == 0, "Toggling hitboxes off must hide RED boxes")
	overlay.toggle_hitboxes()
	overlay.toggle_hurtboxes()
	_assert_true(int(overlay.last_drawn_counts["hurtboxes"]) == 0, "Toggling hurtboxes off must hide GREEN boxes")
	overlay.toggle_hurtboxes()
	overlay.toggle_pushboxes()
	_assert_true(int(overlay.last_drawn_counts["pushboxes"]) == 0, "Toggling pushboxes off must hide YELLOW boxes")
	overlay.toggle_pushboxes()
	overlay.toggle_all()
	_assert_true(
		int(overlay.last_drawn_counts["hitboxes"]) == 0
		and int(overlay.last_drawn_counts["hurtboxes"]) == 0
		and int(overlay.last_drawn_counts["pushboxes"]) == 0,
		"Toggling overlay off must hide all debug boxes"
	)
	overlay.toggle_all()

	# 5. Verify dynamic 2.5D fighting-game tracking camera
	var cam: CombatCameraScript = _arena.combat_camera
	_assert_true(cam != null, "CombatCamera node must exist")
	cam.set_fighter_positions(Vector2(-1.0, 0.0), Vector2(1.0, 0.0))
	var close_target: Vector3 = cam.compute_target_position()
	cam.set_fighter_positions(Vector2(-6.0, 0.0), Vector2(6.0, 0.0))
	var wide_target: Vector3 = cam.compute_target_position()
	_assert_true(wide_target.z > close_target.z, "Camera must zoom out as fighter separation grows")

	cam.set_fighter_positions(Vector2(-7.8, 0.0), Vector2(-6.8, 0.0))
	var corner_target: Vector3 = cam.compute_target_position()
	_assert_true(corner_target.x > -7.3, "Camera must clamp to stage bounds instead of panning past wall")

	cam.set_fighter_positions(Vector2(-1.0, 2.5), Vector2(1.0, 0.0))
	var jump_target: Vector3 = cam.compute_target_position()
	_assert_true(jump_target.y > close_target.y, "Camera must track upward during jumps")

	cam.snap_to_targets()
	cam.add_trauma(0.8, 15, Vector2(1.0, 0.0))
	var before_trauma: float = cam.get_current_trauma()
	_assert_true(before_trauma > 0.7, "Camera trauma must accumulate on impulse")
	cam.step_camera(0.016)
	_assert_true(cam.get_current_trauma() < before_trauma, "Camera trauma must decay smoothly")

	# 6. Verify Day-1 Console Readiness InputMap actions exist in project.godot
	for req_action in [
		"p1_up", "p1_down", "p1_left", "p1_right",
		"p1_lp", "p1_mp", "p1_hp", "p1_lk", "p1_mk", "p1_hk",
		"p1_macro_throw", "p1_macro_parry", "p1_macro_breach", "p1_macro_dash",
		"p2_up", "p2_down", "p2_left", "p2_right",
		"debug_toggle_boxes", "debug_toggle_hitboxes",
		"debug_toggle_hurtboxes", "debug_toggle_pushboxes", "debug_reset_match"
	]:
		_assert_true(InputMap.has_action(req_action), "Missing InputMap action: " + req_action)

	# 7. Verify Phase 2 AssetManifest stage indirection + L0_GREYBOX fallback
	var stage_ids := ["deck_09_rainfall", "maglev_00", "test_bay_04"]
	var expected_scenes := {
		"deck_09_rainfall": "res://rendering/scenes/stage_deck_09_rainfall.tscn",
		"maglev_00": "res://rendering/scenes/stage_maglev_00.tscn",
		"test_bay_04": "res://rendering/scenes/stage_test_bay_04.tscn",
	}
	for sid in stage_ids:
		var stage_res: Dictionary = _arena.asset_manifest.resolve("stage:%s" % sid)
		_assert_true(bool(stage_res.get("manifest_loaded", false)), "Stage manifest entry must load: " + sid)
		_assert_true(stage_res.get("resolved_tier", "") == "L2_3D_BLOCKOUT", "Stage must resolve to L2_3D_BLOCKOUT: " + sid)
		_assert_true(stage_res.get("resolved_scene_path", "") == expected_scenes[sid], "Unexpected scene path for stage: " + sid)
		_assert_true(not bool(stage_res.get("use_greybox_fallback", true)), "L2 stage should not fall back when scene exists: " + sid)

	var fallback_stage: Dictionary = _arena.asset_manifest.resolve("stage:nonexistent_stage_xyz")
	_assert_true(fallback_stage.get("resolved_tier", "") == "L0_GREYBOX", "Unknown stage must fall back to L0_GREYBOX")
	_assert_true(bool(fallback_stage.get("use_greybox_fallback", false)), "Unknown stage must flag use_greybox_fallback=true")
	_assert_true(fallback_stage.get("resolved_scene_path", "") == "res://rendering/scenes/greybox_arena.tscn", "Unknown stage fallback scene must be greybox_arena.tscn")

	# 8. Verify Phase 2 read-only ExoshellSimBridge super-freeze hooks (zero sim mutation)
	if _arena.is_live_sim_active():
		var bridge: Node = _arena.sim_bridge
		_arena.reset_match(1, 3)
		var hook_idle: Dictionary = bridge.call("get_super_camera_hook")
		_assert_true(not bool(hook_idle.get("active", true)), "Idle match should not have active super camera hook")
		_assert_true(int(bridge.call("get_super_freeze_level")) == 0, "Idle match super freeze level must be 0")
		_assert_true(not bool(bridge.call("is_flatline_triggered")), "Idle match Flatline trigger must be false")
		_assert_true(not bool(bridge.call("is_critical_flatline_eligible", 0)), "Full-HP fighter must not be Critical Flatline eligible")
		var snap_with_hook: Dictionary = bridge.call("get_frame_snapshot")
		_assert_true(snap_with_hook.has("super_camera_hook"), "FrameSnapshot dict must expose read-only super_camera_hook")

	# 9. Verify L3 Flatline & Critical Flatline cinematic camera choreography
	cam.set_fighter_positions(Vector2(-2.0, 0.0), Vector2(2.0, 0.0))
	cam.snap_to_targets()
	var pose_freeze: Dictionary = cam.sample_flatline_pose(0.10, Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1.0, false)
	var pose_orbit: Dictionary = cam.sample_flatline_pose(0.42, Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1.0, false)
	var pose_climax: Dictionary = cam.sample_flatline_pose(0.68, Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1.0, true)
	var pose_return: Dictionary = cam.sample_flatline_pose(0.95, Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1.0, true)
	_assert_true(pose_freeze.get("phase", "") == "freeze_flash", "Flatline t=0.10 must be freeze_flash")
	_assert_true(pose_orbit.get("phase", "") == "orbit_sweep", "Flatline t=0.42 must be orbit_sweep")
	_assert_true(pose_climax.get("phase", "") == "impact_climax", "Flatline t=0.68 must be impact_climax")
	_assert_true(pose_return.get("phase", "") == "return_blend", "Flatline t=0.95 must be return_blend")
	_assert_true(float(pose_freeze.get("fov", 38.0)) < 32.0, "Flatline freeze_flash must tighten FOV")
	_assert_true(float(pose_climax.get("fov", 38.0)) > 40.0, "Critical Flatline impact_climax must widen FOV punch")

	cam.trigger_flatline(0, Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1.0, true)
	_assert_true(cam.is_cinematic_active(), "Camera must enter active cinematic mode on trigger_flatline")
	var cin_state: Dictionary = cam.get_cinematic_state()
	_assert_true(cin_state.get("sequence_name", "") == "critical_flatline", "Critical Flatline sequence name expected")
	for _f in range(180):
		cam.step_camera(1.0 / 60.0)
	_assert_true(not cam.is_cinematic_active(), "Critical Flatline cinematic must complete and return cleanly to 2.5D gameplay")
	_assert_true(absf(cam.fov - cam.base_fov) < 0.25, "Camera FOV must restore cleanly to base_fov after cinematic")

	# 10. Load & validate all 3 Phase 2 L2 stage scenes, round-state hooks, wall-bounce hooks, and L3 previews
	for sid in stage_ids:
		var stage_res: Dictionary = _arena.asset_manifest.resolve("stage:%s" % sid)
		var scene_path: String = str(stage_res.get("resolved_scene_path", ""))
		var stage_packed: PackedScene = load(scene_path)
		_assert_true(stage_packed != null, "L2 stage scene must load cleanly: " + scene_path)
		if stage_packed == null:
			continue
		var stage_inst: Node = stage_packed.instantiate()
		root.add_child(stage_inst)
		stage_inst.auto_step_simulation = false
		_assert_true(stage_inst.has_method("set_round_state"), "Stage missing set_round_state: " + sid)
		_assert_true(stage_inst.has_method("get_round_state_info"), "Stage missing get_round_state_info: " + sid)
		_assert_true(stage_inst.has_method("trigger_wall_bounce_damage"), "Stage missing trigger_wall_bounce_damage: " + sid)
		_assert_true(stage_inst.has_method("trigger_flatline_camera"), "Stage missing trigger_flatline_camera: " + sid)
		_assert_true(stage_inst.has_method("set_flatline_preview"), "Stage missing set_flatline_preview: " + sid)
		_assert_true(stage_inst.has_method("set_fighter_showcase_pose"), "Stage missing set_fighter_showcase_pose: " + sid)
		_assert_true(stage_inst.has_method("get_fighter_screen_rects"), "Stage missing get_fighter_screen_rects: " + sid)

		stage_inst.call("set_fighter_showcase_pose", Vector2(-2.2, 0.0), Vector2(2.2, 0.0), 1, 3)
		stage_inst.call("set_round_state", 1, false)
		var r1_info: Dictionary = stage_inst.call("get_round_state_info")
		_assert_true(int(r1_info.get("round_number", 0)) == 1 and not bool(r1_info.get("is_final_round", true)), "Stage R1 state mismatch: " + sid)

		stage_inst.call("set_round_state", 2, false)
		var r2_info: Dictionary = stage_inst.call("get_round_state_info")
		_assert_true(int(r2_info.get("round_number", 0)) == 2 and not bool(r2_info.get("is_final_round", true)), "Stage R2 state mismatch: " + sid)

		stage_inst.call("trigger_wall_bounce_damage", -1)
		stage_inst.call("trigger_wall_bounce_damage", 1)
		stage_inst.call("set_round_state", 3, true)
		var r3_info: Dictionary = stage_inst.call("get_round_state_info")
		_assert_true(bool(r3_info.get("is_final_round", false)), "Stage Final Round flag mismatch: " + sid)
		_assert_true(bool(r3_info.get("left_wall_damaged", false)) and bool(r3_info.get("right_wall_damaged", false)), "Stage wall bounce flags mismatch: " + sid)

		var preview_pose: Dictionary = stage_inst.call("set_flatline_preview", 0.45, 0, true)
		_assert_true(preview_pose.get("phase", "") == "orbit_sweep", "Stage L3 preview pose phase mismatch: " + sid)
		stage_inst.call("set_debug_boxes_enabled", false)
		var rects: Array = stage_inst.call("get_fighter_screen_rects")
		_assert_true(rects.size() == 2, "Stage must project 2 fighter screen rects: " + sid)

		stage_inst.queue_free()

	if _failures.is_empty():
		print("[WS4 Verify] ALL CHECKS PASSED (live GDExtension, 60fps tick, AssetManifest fighter+stage indirection, 3 L2 stages + round-state & wall-bounce hooks, L3 Flatline/Critical Flatline camera, RED/GREEN/YELLOW debug boxes, InputMap).")
		quit(0)
	else:
		printerr("[WS4 Verify] FAILED with %d error(s)." % _failures.size())
		quit(1)
