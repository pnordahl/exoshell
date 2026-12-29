extends SceneTree

## EXOSHELL — Godot 4.8+ Batch Stage Screenshot & Silhouette Mask Capture Runner (WS8)
##
## Invoked by `tools/art-pipeline/capture_visual_diff.py`:
##   Godot --audio-driver Dummy --windowed --resolution 640x360 \
##     --path <client_dir> --script <abs_path>/capture_stage_runner.gd \
##     -- --config=<jobs.json>
##
## For every requested (stage, resolution) job, executes 3 deterministic passes inside
## an isolated SubViewport at exact target pixel dimensions (e.g. 1920x1080, 2560x1080):
##   Pass 1 (composite): Clean full-window render of stage + fighters (no overlays/crops)
##   Pass 2 (background): Identical camera/lighting with fighters hidden
##   Pass 3 (mask): Unshaded Red (P1) / Blue (P2) silhouette mask on pure black

const PHASE_SETUP := 0
const PHASE_PASS1_WAIT := 1
const PHASE_PASS2_WAIT := 2
const PHASE_PASS3_WAIT := 3
const PHASE_CLEANUP := 4

var _jobs: Array = []
var _job_index: int = 0
var _phase: int = PHASE_SETUP
var _frame_counter: int = 0
var _failures: PackedStringArray = PackedStringArray()
var _results: Array = []
var _summary_path: String = ""

var _vp: SubViewport = null
var _arena: Node3D = null
var _current_job: Dictionary = {}
var _current_meta: Dictionary = {}

func _initialize() -> void:
	var config_path := _parse_arg_value("--config=")
	if config_path.is_empty():
		printerr("[capture_stage_runner] ERROR: missing --config=<path> user argument")
		quit(2)
		return

	if not FileAccess.file_exists(config_path):
		printerr("[capture_stage_runner] ERROR: config file not found: %s" % config_path)
		quit(2)
		return

	var raw := FileAccess.get_file_as_string(config_path)
	var parsed: Variant = JSON.parse_string(raw)
	if not (parsed is Dictionary):
		printerr("[capture_stage_runner] ERROR: invalid JSON config: %s" % config_path)
		quit(2)
		return

	var cfg: Dictionary = parsed
	_jobs = cfg.get("jobs", [])
	_summary_path = str(cfg.get("summary_json", ""))

	print(
		"[capture_stage_runner] Starting %d capture job(s) | renderer=%s driver=%s"
		% [
			_jobs.size(),
			RenderingServer.get_current_rendering_method(),
			RenderingServer.get_current_rendering_driver_name(),
		]
	)
	if _jobs.is_empty():
		_write_summary()
		quit(0)

func _parse_arg_value(prefix: String) -> String:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with(prefix):
			return arg.trim_prefix(prefix)
	return ""

func _process(_delta: float) -> bool:
	if _job_index >= _jobs.size():
		_write_summary()
		quit(0 if _failures.is_empty() else 1)
		return true

	match _phase:
		PHASE_SETUP:
			_begin_current_job()
		PHASE_PASS1_WAIT:
			_frame_counter += 1
			if _frame_counter == 1:
				# Re-snap camera after SubViewport has exact target aspect ratio active.
				_apply_job_pose_and_camera()
			if _frame_counter >= int(_current_job.get("warmup_frames", 5)):
				_capture_pass1_composite()
		PHASE_PASS2_WAIT:
			_frame_counter += 1
			if _frame_counter >= 3:
				_capture_pass2_background()
		PHASE_PASS3_WAIT:
			_frame_counter += 1
			if _frame_counter >= 3:
				_capture_pass3_mask()
		PHASE_CLEANUP:
			_frame_counter += 1
			if _frame_counter >= 2:
				_job_index += 1
				_phase = PHASE_SETUP

	return false

func _resolve_scene_path(job: Dictionary) -> Dictionary:
	var stage_id := str(job.get("stage_id", ""))
	var requested_path := str(job.get("scene_path", ""))
	var allow_fallback := bool(job.get("allow_fallback", false))
	var resolved_via := "explicit"
	var resolved_tier := "L2_3D_BLOCKOUT"
	var final_path := requested_path

	# Prefer AssetManifest resolution when available (mirrors Rules Section 3).
	var manifest_script_path := "res://rendering/scripts/asset_manifest_resolver.gd"
	if ResourceLoader.exists(manifest_script_path) and not stage_id.is_empty():
		var manifest_script: Script = load(manifest_script_path)
		if manifest_script != null:
			var manifest: Variant = manifest_script.new()
			if manifest != null and manifest.has_method("resolve"):
				var res: Variant = manifest.call("resolve", "stage:" + stage_id)
				if res is Dictionary and not res.is_empty():
					var candidate := ""
					for key in ["resolved_scene_path", "scene_path", "resolved_asset_path", "declared_asset_path"]:
						var val := str(res.get(key, ""))
						if not val.is_empty() and val.ends_with(".tscn") and ResourceLoader.exists(val):
							candidate = val
							break
					if not candidate.is_empty():
						var is_l0_fallback := candidate.ends_with("greybox_arena.tscn") and not requested_path.ends_with("greybox_arena.tscn")
						if not is_l0_fallback or allow_fallback:
							final_path = candidate
							resolved_via = "asset_manifest"
							resolved_tier = str(res.get("resolved_tier", resolved_tier))

	if final_path.is_empty() or not ResourceLoader.exists(final_path):
		if allow_fallback and ResourceLoader.exists("res://rendering/scenes/greybox_arena.tscn"):
			final_path = "res://rendering/scenes/greybox_arena.tscn"
			resolved_via = "l0_greybox_fallback"
			resolved_tier = "L0_GREYBOX"
		else:
			return {
				"ok": false,
				"error": "Stage scene not found for '%s': %s" % [stage_id, requested_path],
				"scene_path": final_path,
				"resolved_via": resolved_via,
				"resolved_tier": resolved_tier,
			}

	return {
		"ok": true,
		"scene_path": final_path,
		"resolved_via": resolved_via,
		"resolved_tier": resolved_tier,
	}

func _begin_current_job() -> void:
	_current_job = _jobs[_job_index]
	_frame_counter = 0

	var stage_id := str(_current_job.get("stage_id", "unknown"))
	var width := int(_current_job.get("width", 1920))
	var height := int(_current_job.get("height", 1080))
	var resolved := _resolve_scene_path(_current_job)

	_current_meta = {
		"stage_id": stage_id,
		"display_name": str(_current_job.get("display_name", stage_id)),
		"width": width,
		"height": height,
		"aspect_label": str(_current_job.get("aspect_label", "%dx%d" % [width, height])),
		"round_state": int(_current_job.get("round_state", 1)),
		"final_round": bool(_current_job.get("final_round", false)),
		"scene_path": str(resolved.get("scene_path", "")),
		"resolved_via": str(resolved.get("resolved_via", "")),
		"resolved_tier": str(resolved.get("resolved_tier", "")),
		"renderer": RenderingServer.get_current_rendering_method(),
		"driver": RenderingServer.get_current_rendering_driver_name(),
		"output_png": str(_current_job.get("output_png", "")),
		"bg_png": str(_current_job.get("bg_png", "")),
		"mask_png": str(_current_job.get("mask_png", "")),
		"ok": false,
	}

	if not bool(resolved.get("ok", false)):
		_fail_current_job(str(resolved.get("error", "scene resolution failed")))
		return

	var packed: Resource = load(str(resolved["scene_path"]))
	if not (packed is PackedScene):
		_fail_current_job("Failed to load PackedScene: %s" % str(resolved["scene_path"]))
		return

	var inst: Node = (packed as PackedScene).instantiate()
	if not (inst is Node3D):
		if inst != null:
			inst.queue_free()
		_fail_current_job("Stage scene root is not Node3D: %s" % str(resolved["scene_path"]))
		return

	_arena = inst as Node3D
	if _arena.get("auto_step_simulation") != null:
		_arena.set("auto_step_simulation", false)
	if _arena.get("poll_debug_actions") != null:
		_arena.set("poll_debug_actions", false)
	if _arena.get("show_debug_boxes_on_start") != null:
		_arena.set("show_debug_boxes_on_start", false)

	_vp = SubViewport.new()
	_vp.name = "CaptureViewport_%d" % _job_index
	_vp.size = Vector2i(width, height)
	_vp.own_world_3d = true
	_vp.transparent_bg = false
	_vp.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	_vp.msaa_3d = Viewport.MSAA_2X
	root.add_child(_vp)
	_vp.add_child(_arena)

	_apply_job_pose_and_camera()
	_phase = PHASE_PASS1_WAIT

func _apply_job_pose_and_camera() -> void:
	if _arena == null:
		return

	# Ensure debug overlays and transient VFX bursts are clean for silhouette QA.
	if _arena.has_method("set_debug_boxes_enabled"):
		_arena.call("set_debug_boxes_enabled", false)
	else:
		var dbg := _arena.get_node_or_null("DebugBoxOverlay")
		if dbg != null and dbg.has_method("set_overlay_enabled"):
			dbg.call("set_overlay_enabled", false)

	var vfx_layer := _arena.get_node_or_null("VfxLayer")
	if vfx_layer is Node3D:
		(vfx_layer as Node3D).visible = false

	# Round-state storytelling hook (ExoshellStageArena API).
	var round_num := int(_current_job.get("round_state", 1))
	var final_round := bool(_current_job.get("final_round", round_num >= 3))
	if _arena.has_method("set_round_state"):
		_arena.call("set_round_state", round_num, final_round)

	# Deterministic fighter showcase placement.
	var p1_pos_arr: Array = _current_job.get("p1_world", [-2.2, 0.0])
	var p2_pos_arr: Array = _current_job.get("p2_world", [2.2, 0.0])
	var p1_world := Vector2(float(p1_pos_arr[0]), float(p1_pos_arr[1]))
	var p2_world := Vector2(float(p2_pos_arr[0]), float(p2_pos_arr[1]))
	var p1_id := int(_current_job.get("p1_fighter_id", 1))
	var p2_id := int(_current_job.get("p2_fighter_id", 3))

	if _arena.has_method("set_fighter_showcase_pose"):
		_arena.call("set_fighter_showcase_pose", p1_world, p2_world, p1_id, p2_id)
	else:
		var p1_node := _arena.get_node_or_null("FighterP1_L0")
		var p2_node := _arena.get_node_or_null("FighterP2_L0")
		if p1_node is Node3D:
			(p1_node as Node3D).position = Vector3(p1_world.x, p1_world.y, 0.0)
		if p2_node is Node3D:
			(p2_node as Node3D).position = Vector3(p2_world.x, p2_world.y, 0.0)
		var cam := _find_combat_camera(_arena)
		if cam != null:
			cam.current = true
			if cam.has_method("set_fighter_positions"):
				cam.call("set_fighter_positions", p1_world, p2_world)
			if cam.has_method("snap_to_targets"):
				cam.call("snap_to_targets")

	# Optional L3 Flatline cinematic camera preview hook.
	var l3_t := float(_current_job.get("l3_preview_t", -1.0))
	if l3_t >= 0.0 and _arena.has_method("set_flatline_preview"):
		var attacker_slot := int(_current_job.get("l3_attacker_slot", 0))
		var is_crit := bool(_current_job.get("l3_critical", false))
		_arena.call("set_flatline_preview", l3_t, attacker_slot, is_crit)

	var cam_active := _find_combat_camera(_arena)
	if cam_active != null:
		cam_active.current = true

func _find_combat_camera(node: Node) -> Camera3D:
	var direct := node.get_node_or_null("CombatCamera")
	if direct is Camera3D:
		return direct as Camera3D
	for child in node.get_children():
		if child is Camera3D:
			return child as Camera3D
		var nested := _find_combat_camera(child)
		if nested != null:
			return nested
	return null

func _capture_pass1_composite() -> void:
	var img := _vp.get_texture().get_image()
	if img == null or img.is_empty():
		_fail_current_job("Pass 1 returned empty viewport image (dummy renderer active?)")
		return

	var out_path := str(_current_job.get("output_png", ""))
	var err := img.save_png(out_path)
	if err != OK:
		_fail_current_job("Failed to save Pass 1 composite PNG '%s' (err=%d)" % [out_path, err])
		return

	_current_meta["captured_width"] = img.get_width()
	_current_meta["captured_height"] = img.get_height()

	if _arena.has_method("get_round_state_info"):
		var rinfo: Variant = _arena.call("get_round_state_info")
		if rinfo is Dictionary:
			_current_meta["round_state_info"] = rinfo

	if _arena.has_method("get_fighter_screen_rects"):
		var rects: Variant = _arena.call("get_fighter_screen_rects")
		if rects is Array:
			var serialized: Array = []
			for rect_var in rects:
				if rect_var is Rect2:
					var r: Rect2 = rect_var
					serialized.append([r.position.x, r.position.y, r.size.x, r.size.y])
			_current_meta["fighter_screen_rects"] = serialized

	# Prepare Pass 2: hide fighters only (identical camera, lights, fog, stage).
	var p1 := _arena.get_node_or_null("FighterP1_L0")
	var p2 := _arena.get_node_or_null("FighterP2_L0")
	if p1 is Node3D:
		(p1 as Node3D).visible = false
	if p2 is Node3D:
		(p2 as Node3D).visible = false

	_phase = PHASE_PASS2_WAIT
	_frame_counter = 0

func _capture_pass2_background() -> void:
	var bg_path := str(_current_job.get("bg_png", ""))
	if not bg_path.is_empty():
		var img := _vp.get_texture().get_image()
		if img == null or img.is_empty():
			_fail_current_job("Pass 2 returned empty background image")
			return
		var err := img.save_png(bg_path)
		if err != OK:
			_fail_current_job("Failed to save Pass 2 background PNG '%s' (err=%d)" % [bg_path, err])
			return

	# Prepare Pass 3: pixel-perfect ground-truth silhouette mask (Red=P1, Blue=P2, Black=BG).
	var p1 := _arena.get_node_or_null("FighterP1_L0")
	var p2 := _arena.get_node_or_null("FighterP2_L0")
	var keep: Array = []
	if p1 is Node3D:
		(p1 as Node3D).visible = true
		keep.append(p1)
	if p2 is Node3D:
		(p2 as Node3D).visible = true
		keep.append(p2)

	_hide_non_fighters(_arena, keep)
	_force_black_environment(_arena)

	var mat_p1 := StandardMaterial3D.new()
	mat_p1.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat_p1.albedo_color = Color(1.0, 0.0, 0.0, 1.0)
	mat_p1.disable_fog = true

	var mat_p2 := StandardMaterial3D.new()
	mat_p2.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat_p2.albedo_color = Color(0.0, 0.0, 1.0, 1.0)
	mat_p2.disable_fog = true

	if p1 != null:
		_apply_material_override_recursive(p1, mat_p1)
	if p2 != null:
		_apply_material_override_recursive(p2, mat_p2)

	_phase = PHASE_PASS3_WAIT
	_frame_counter = 0

func _capture_pass3_mask() -> void:
	var mask_path := str(_current_job.get("mask_png", ""))
	if not mask_path.is_empty():
		var img := _vp.get_texture().get_image()
		if img == null or img.is_empty():
			_fail_current_job("Pass 3 returned empty silhouette mask image")
			return
		var err := img.save_png(mask_path)
		if err != OK:
			_fail_current_job("Failed to save Pass 3 mask PNG '%s' (err=%d)" % [mask_path, err])
			return

	_current_meta["ok"] = true
	_results.append(_current_meta)
	print(
		"[capture_stage_runner] OK: %s (%s %dx%d) -> %s"
		% [
			str(_current_meta["stage_id"]),
			str(_current_meta["aspect_label"]),
			int(_current_meta["captured_width"]),
			int(_current_meta["captured_height"]),
			str(_current_meta["output_png"]),
		]
	)
	_teardown_current_viewport()

func _fail_current_job(reason: String) -> void:
	printerr("[capture_stage_runner] FAIL: %s" % reason)
	_failures.append(reason)
	_current_meta["ok"] = false
	_current_meta["error"] = reason
	_results.append(_current_meta)
	_teardown_current_viewport()

func _teardown_current_viewport() -> void:
	if _vp != null and is_instance_valid(_vp):
		_vp.queue_free()
	_vp = null
	_arena = null
	_phase = PHASE_CLEANUP
	_frame_counter = 0

func _hide_non_fighters(node: Node, keep: Array) -> void:
	if node in keep:
		return
	if node is VisualInstance3D:
		(node as VisualInstance3D).visible = false
	for child in node.get_children():
		_hide_non_fighters(child, keep)

func _force_black_environment(node: Node) -> void:
	if node is WorldEnvironment:
		var we := node as WorldEnvironment
		var env := Environment.new()
		env.background_mode = Environment.BG_COLOR
		env.background_color = Color(0.0, 0.0, 0.0, 1.0)
		env.ambient_light_source = Environment.AMBIENT_SOURCE_DISABLED
		env.fog_enabled = false
		env.volumetric_fog_enabled = false
		env.glow_enabled = false
		env.tonemap_mode = Environment.TONE_MAPPER_LINEAR
		we.environment = env
	for child in node.get_children():
		_force_black_environment(child)

func _apply_material_override_recursive(node: Node, mat: Material) -> void:
	if node is GPUParticles3D or node.get_class() == "Trail3D":
		(node as Node3D).visible = false
		return
	if node is GeometryInstance3D:
		(node as GeometryInstance3D).material_override = mat
	if node is MeshInstance3D:
		var mi := node as MeshInstance3D
		if mi.mesh != null:
			for s in range(mi.mesh.get_surface_count()):
				mi.set_surface_override_material(s, mat)
	for child in node.get_children():
		_apply_material_override_recursive(child, mat)

func _write_summary() -> void:
	if _summary_path.is_empty():
		return
	var payload := {
		"ok": _failures.is_empty(),
		"failures": Array(_failures),
		"results": _results,
	}
	var f := FileAccess.open(_summary_path, FileAccess.WRITE)
	if f != null:
		f.store_string(JSON.stringify(payload, "  "))
		f.close()
