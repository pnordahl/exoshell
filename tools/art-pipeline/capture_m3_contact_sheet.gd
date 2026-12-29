extends SceneTree

## EXOSHELL — Phase 3A M3 Golden Fighter 6-Panel Contact Sheet Capture Runner (WS8)
##
## Captures 6 hero creative-review panels of VEX-09 (L2.5 articulated rig) on
## `DECK 09 // RAINFALL` with live Swiss-grid `MatchHUD` at both 16:9 (1920x1080)
## and 21:9 (2560x1080), measuring:
##   - Pixel-exact WCAG character-to-background silhouette contrast (Pass 1/2/3)
##   - Real Godot 4.8 Forward+ GPU & CPU frame time in milliseconds (<= 16.6 ms)
##
## Usage:
##   Godot --audio-driver Dummy --windowed --resolution 640x360 \
##     --path client --script ../tools/art-pipeline/capture_m3_contact_sheet.gd \
##     -- --config=<jobs.json>

const STAGE_SCENE_PATH := "res://rendering/scenes/stage_deck_09_rainfall.tscn"
const HUD_SCENE_PATH := "res://ui/scenes/match_hud.tscn"
const VEX_GLB_REL := "../client/rendering/assets/fighters/vex-09/vex_09_l3.glb"

const PHASE_SETUP := 0
const PHASE_WARMUP := 1
const PHASE_PASS1_CLEAN := 2
const PHASE_PASS2_BG := 3
const PHASE_PASS3_MASK := 4
const PHASE_CLEANUP := 5

var _jobs: Array = []
var _job_index: int = 0
var _phase: int = PHASE_SETUP
var _frame_counter: int = 0
var _summary_path: String = ""
var _results: Array = []
var _failures: PackedStringArray = PackedStringArray()

var _vp: SubViewport = null
var _stage: Node3D = null
var _hud: Control = null
var _current_job: Dictionary = {}
var _current_meta: Dictionary = {}
var _frame_cpu_samples_ms: Array[float] = []
var _frame_gpu_samples_ms: Array[float] = []
var _last_tick_usec: int = 0

func _initialize() -> void:
	var cfg_path := _parse_arg_value("--config=")
	if cfg_path.is_empty() or not FileAccess.file_exists(cfg_path):
		printerr("[m3_capture] ERROR: missing or unreadable --config=<path>")
		quit(2)
		return

	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(cfg_path))
	if not (parsed is Dictionary):
		printerr("[m3_capture] ERROR: invalid JSON config")
		quit(2)
		return

	var cfg: Dictionary = parsed
	_jobs = cfg.get("jobs", [])
	_summary_path = str(cfg.get("summary_json", ""))
	print(
		"[m3_capture] Starting %d M3 contact-sheet job(s) | renderer=%s driver=%s"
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
			_begin_job()
		PHASE_WARMUP:
			_frame_counter += 1
			var now_us := Time.get_ticks_usec()
			if _frame_counter == 1:
				_apply_panel_scenario()
			if _frame_counter >= 4 and _vp != null:
				var rid := _vp.get_viewport_rid()
				var cpu_ms := RenderingServer.viewport_get_measured_render_time_cpu(rid)
				var gpu_ms := RenderingServer.viewport_get_measured_render_time_gpu(rid)
				if cpu_ms > 0.0:
					_frame_cpu_samples_ms.append(cpu_ms)
				elif _last_tick_usec > 0:
					_frame_cpu_samples_ms.append(float(now_us - _last_tick_usec) / 1000.0)
				if gpu_ms > 0.0:
					_frame_gpu_samples_ms.append(gpu_ms)
			_last_tick_usec = now_us
			if _frame_counter >= int(_current_job.get("warmup_frames", 10)):
				_capture_display_with_hud()
		PHASE_PASS1_CLEAN:
			_frame_counter += 1
			if _frame_counter >= 3:
				_capture_clean_composite()
		PHASE_PASS2_BG:
			_frame_counter += 1
			if _frame_counter >= 3:
				_capture_background()
		PHASE_PASS3_MASK:
			_frame_counter += 1
			if _frame_counter >= 3:
				_capture_mask()
		PHASE_CLEANUP:
			_frame_counter += 1
			if _frame_counter >= 2:
				_job_index += 1
				_phase = PHASE_SETUP

	return false

func _begin_job() -> void:
	_current_job = _jobs[_job_index]
	_frame_counter = 0
	_frame_cpu_samples_ms.clear()
	_frame_gpu_samples_ms.clear()
	_last_tick_usec = Time.get_ticks_usec()

	var width := int(_current_job.get("width", 1920))
	var height := int(_current_job.get("height", 1080))
	_current_meta = {
		"panel_id": str(_current_job.get("panel_id", "")),
		"panel_title": str(_current_job.get("panel_title", "")),
		"aspect_label": str(_current_job.get("aspect_label", "16x9")),
		"width": width,
		"height": height,
		"display_png": str(_current_job.get("display_png", "")),
		"thumb_png": str(_current_job.get("thumb_png", "")),
		"clean_png": str(_current_job.get("clean_png", "")),
		"bg_png": str(_current_job.get("bg_png", "")),
		"mask_png": str(_current_job.get("mask_png", "")),
		"renderer": RenderingServer.get_current_rendering_method(),
		"driver": RenderingServer.get_current_rendering_driver_name(),
		"ok": false,
	}

	var stage_packed: PackedScene = load(STAGE_SCENE_PATH)
	var hud_packed: PackedScene = load(HUD_SCENE_PATH)
	if stage_packed == null or hud_packed == null:
		_fail_job("Failed to load stage or HUD PackedScene")
		return

	_vp = SubViewport.new()
	_vp.name = "M3Viewport_%d" % _job_index
	_vp.size = Vector2i(width, height)
	_vp.own_world_3d = true
	_vp.transparent_bg = false
	_vp.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	_vp.msaa_3d = Viewport.MSAA_2X
	root.add_child(_vp)
	RenderingServer.viewport_set_measure_render_time(_vp.get_viewport_rid(), true)

	_stage = stage_packed.instantiate() as Node3D
	_stage.auto_step_simulation = false
	_stage.poll_debug_actions = false
	_stage.show_debug_boxes_on_start = false
	_vp.add_child(_stage)

	var hud_layer := CanvasLayer.new()
	hud_layer.name = "HudOverlayLayer"
	_vp.add_child(hud_layer)

	_hud = hud_packed.instantiate() as Control
	_hud.auto_discover_sim_bridge = false
	_hud.training_mode_enabled = false
	_hud.release_focus_during_combat = true
	hud_layer.add_child(_hud)
	_hud.set_anchors_preset(Control.PRESET_FULL_RECT)
	_hud.training_frame_meter.visible = false
	_hud.p1_callout_label.visible = false
	_hud.p2_callout_label.visible = false
	_hud._callout_timer[0] = 0.0
	_hud._callout_timer[1] = 0.0
	_hud.source_badge_label.text = "M3 BENCHMARK"

	_apply_panel_scenario()
	_phase = PHASE_WARMUP

func _apply_panel_scenario() -> void:
	if _stage == null or _hud == null:
		return

	var panel_id := str(_current_job.get("panel_id", "neutral_r1"))
	if _stage.has_method("set_debug_boxes_enabled"):
		_stage.call("set_debug_boxes_enabled", false)

	var vex_abs := ProjectSettings.globalize_path("res://").path_join(VEX_GLB_REL).simplify_path()

	# Base showcase scenario template (VEX-09 P1 vs NULL-0 P2)
	var round_num := 1
	var final_round := false
	var timer_frames := 5940 # 99s
	var p1_pos := Vector2(-1.85, 0.0)
	var p2_pos := Vector2(2.05, 0.0)
	var p1_action_id := 0
	var p1_action_name := "idle"
	var p1_action_frame := 6
	var p1_hitstop := 0
	var p1_hp := 10000
	var p1_oc := 6000
	var p1_ov := 3000
	var p1_meltdown := 0
	var p1_meltdown_timer := 0
	var p1_combo := 0
	var p1_force_overclock := false

	var p2_action_id := 0
	var p2_action_name := "idle"
	var p2_action_frame := 0
	var p2_hitstop := 0
	var p2_hp := 9000
	var p2_oc := 6000
	var p2_ov := 3000
	var p2_meltdown := 0

	var vfx_events: Array = []
	var sfx_events: Array = []
	var l3_preview_t := -1.0

	match panel_id:
		"panel1_neutral_r1":
			round_num = 1
			final_round = false
			timer_frames = 5940
			p1_action_id = 0
			p1_action_name = "idle"
			p1_action_frame = 6
			p1_oc = 6000
			p1_ov = 3000
			p2_oc = 6000
			p2_ov = 3000
		"panel2_piston_upper_overclock":
			round_num = 1
			final_round = false
			timer_frames = 5400
			p1_pos = Vector2(-0.85, 0.0)
			p2_pos = Vector2(2.10, 0.0)
			p1_action_id = 1024
			p1_action_name = "piston_upper"
			p1_action_frame = 6 # Active rise frame with SmearMesh_PistonUpper visible!
			p1_oc = 4000
			p1_ov = 2000
			p1_force_overclock = true
			p2_hp = 8200
			vfx_events = [
				{"effect_id": "OverclockFlash", "severity": 9500, "location_world": Vector2(-0.55, 1.45), "mirror": 0},
				{"effect_id": "HitSparkMedium", "severity": 8500, "location_world": Vector2(-0.35, 1.85), "mirror": 0},
			]
		"panel3_5hp_hitstop_impact":
			round_num = 2
			final_round = false
			timer_frames = 4680
			p1_pos = Vector2(-0.70, 0.0)
			p2_pos = Vector2(0.85, 0.0)
			p1_action_id = 1003
			p1_action_name = "5_hp"
			p1_action_frame = 10 # Active impact frame with SmearMesh_5HP visible!
			p1_hitstop = 15
			p1_oc = 4500
			p1_ov = 2350
			p1_combo = 2
			p2_action_id = 9
			p2_hitstop = 15
			p2_hp = 6800
			p2_oc = 3500
			vfx_events = [
				{"effect_id": "HitSparkHeavy", "severity": 10000, "location_world": Vector2(0.28, 1.24), "mirror": 0},
				{"effect_id": "HitSparkMedium", "severity": 9500, "location_world": Vector2(0.22, 1.32), "mirror": 0},
				{"effect_id": "HydraulicIchorSplatter", "severity": 10000, "location_world": Vector2(0.42, 1.18), "mirror": 0},
			]
			sfx_events = [
				{"sound_cue_id": "HitHeavy", "intensity_bps": 10000},
			]
		"panel4_thermal_lock":
			round_num = 2
			final_round = false
			timer_frames = 3840
			p1_pos = Vector2(-1.65, 0.0)
			p2_pos = Vector2(1.90, 0.0)
			p1_action_id = 0
			p1_action_name = "idle"
			p1_action_frame = 12
			p1_hp = 5400
			p1_oc = 0
			p1_meltdown = 1
			p1_meltdown_timer = 420
			p1_ov = 2600
			p2_hp = 7200
			p2_oc = 2500
			vfx_events = [
				{"effect_id": "MeltdownSteamVent", "severity": 10000, "location_world": Vector2(-1.65, 1.42), "mirror": 0},
				{"effect_id": "MeltdownSteamVent", "severity": 9000, "location_world": Vector2(-1.55, 1.60), "mirror": 0},
			]
		"panel5_override_l3_flatline":
			round_num = 1
			final_round = false
			timer_frames = 2700
			p1_pos = Vector2(-1.45, 0.0)
			p2_pos = Vector2(1.85, 0.0)
			p1_action_id = 1053
			p1_action_name = "override_l3_flatline"
			p1_action_frame = 9 # Explosive super lunge with smear + high thermal coil glow
			p1_hp = 2100 # Critical Flatline (< 25% HP)
			p1_oc = 3000
			p1_ov = 3000
			p1_force_overclock = true
			p2_hp = 4800
			p2_oc = 2000
			l3_preview_t = 0.24
			vfx_events = [
				{"effect_id": "SuperFreezeFlare", "severity": 10000, "location_world": Vector2(-0.85, 1.25), "mirror": 0},
				{"effect_id": "BreachImpactArc", "severity": 9500, "location_world": Vector2(-0.65, 1.30), "mirror": 0},
			]
			sfx_events = [
				{"sound_cue_id": "SuperActivateL3", "intensity_bps": 10000},
			]
		"panel6_final_round_escalation":
			round_num = 3
			final_round = true
			timer_frames = 1800 # 30s
			p1_pos = Vector2(-1.75, 0.0)
			p2_pos = Vector2(1.85, 0.0)
			p1_action_id = 1020
			p1_action_name = "arc_bolt"
			p1_action_frame = 15 # Active plasma thrust pose
			p1_hp = 4200
			p1_oc = 2200
			p1_ov = 3000
			p2_hp = 3900
			p2_oc = 1800
			p2_ov = 3000

	_stage.call("set_round_state", round_num, final_round)
	_stage.call("set_fighter_showcase_pose", p1_pos, p2_pos, 1, 2)

	var snap := {
		"contract_version": 1,
		"frame_number": 120,
		"round_number": round_num,
		"round_timer_frames": timer_frames,
		"p1_rounds_won": 1 if round_num >= 3 else (1 if round_num == 2 else 0),
		"p2_rounds_won": 1 if round_num >= 3 else 0,
		"fighters": [
			{
				"fighter_id": 1,
				"fighter_slug": "vex-09",
				"position_world": p1_pos,
				"facing": "FacingRight",
				"facing_sign": 1,
				"action_id": p1_action_id,
				"action_name": p1_action_name,
				"action_frame": p1_action_frame,
				"hitstop_remaining": p1_hitstop,
				"in_meltdown": p1_meltdown,
				"meltdown_timer": p1_meltdown_timer,
				"in_system_lockout": false,
				"hp": p1_hp,
				"max_hp": 10000,
				"overclock_millicells": p1_oc,
				"override_millistocks": p1_ov,
				"combo_count": p1_combo,
				"frame_advantage": 4,
				"force_overclock_tell": p1_force_overclock,
				"active_hitboxes": [{"left": 0, "top": 98304, "right": 65536, "bottom": 32768}] if p1_action_id >= 1000 else [],
			},
			{
				"fighter_id": 2,
				"fighter_slug": "null-0",
				"position_world": p2_pos,
				"facing": "FacingLeft",
				"facing_sign": -1,
				"action_id": p2_action_id,
				"action_name": p2_action_name,
				"action_frame": p2_action_frame,
				"hitstop_remaining": p2_hitstop,
				"in_meltdown": p2_meltdown,
				"meltdown_timer": 0,
				"in_system_lockout": false,
				"hp": p2_hp,
				"max_hp": 9000,
				"overclock_millicells": p2_oc,
				"override_millistocks": p2_ov,
				"combo_count": 0,
				"frame_advantage": -4,
				"active_hitboxes": [],
			},
		],
		"vfx_events": vfx_events,
		"sfx_events": sfx_events,
		"camera_impulses": [],
	}

	_stage.apply_snapshot(snap)
	_hud.p1_callout_label.visible = false
	_hud.p2_callout_label.visible = false
	_hud._callout_timer[0] = 0.0
	_hud._callout_timer[1] = 0.0
	_hud.push_live_snapshot(snap)
	_hud.source_badge_label.text = "ROUND %02d" % round_num if not final_round else "FINAL ROUND"
	_hud._pulse_clock = 1.25
	_hud._update_warning_pulses()

	# Spawn real articulated stepped Overclock afterimages on Panel 2 (piston_upper)
	if panel_id == "panel2_piston_upper_overclock" and _stage.kinetic_vfx != null:
		_stage.kinetic_vfx.spawn_articulated_afterimage_trail(
			vex_abs,
			"piston_upper",
			[5, 3, 1],
			p1_pos,
			1.0
		)

	if l3_preview_t >= 0.0 and _stage.has_method("set_flatline_preview"):
		_stage.call("set_flatline_preview", l3_preview_t, 0, true)

	if _stage.combat_camera != null:
		_stage.combat_camera.current = true
		if l3_preview_t < 0.0:
			_stage.combat_camera.snap_to_targets()

func _capture_display_with_hud() -> void:
	var img := _vp.get_texture().get_image()
	if img == null or img.is_empty():
		_fail_job("Empty viewport image on display pass")
		return
	var err := img.save_png(str(_current_job.get("display_png", "")))
	if err != OK:
		_fail_job("Failed to save display PNG (err=%d)" % err)
		return
	var thumb_path := str(_current_job.get("thumb_png", ""))
	if not thumb_path.is_empty():
		var thumb := img.duplicate() as Image
		var tw := int(_current_job.get("thumb_w", 640))
		var th := int(_current_job.get("thumb_h", 360))
		thumb.resize(tw, th, Image.INTERPOLATE_LANCZOS)
		thumb.save_png(thumb_path)

	# Record measured CPU and GPU frame times (ms)
	_current_meta["cpu_frame_ms"] = _median(_frame_cpu_samples_ms)
	_current_meta["gpu_frame_ms"] = _median(_frame_gpu_samples_ms)
	_current_meta["total_frame_ms"] = maxf(float(_current_meta["cpu_frame_ms"]), float(_current_meta["gpu_frame_ms"]))

	# Hide HUD + transient VFX for pure 3D silhouette contrast measurement
	_hud.visible = false
	var vfx_layer := _stage.get_node_or_null("VfxLayer")
	if vfx_layer is Node3D:
		(vfx_layer as Node3D).visible = false

	_phase = PHASE_PASS1_CLEAN
	_frame_counter = 0

func _capture_clean_composite() -> void:
	var img := _vp.get_texture().get_image()
	if img == null or img.is_empty():
		_fail_job("Empty viewport image on clean composite pass")
		return
	var err := img.save_png(str(_current_job.get("clean_png", "")))
	if err != OK:
		_fail_job("Failed to save clean composite PNG")
		return

	var p1 := _stage.get_node_or_null("FighterP1_L0")
	var p2 := _stage.get_node_or_null("FighterP2_L0")
	if p1 is Node3D:
		(p1 as Node3D).visible = false
	if p2 is Node3D:
		(p2 as Node3D).visible = false

	_phase = PHASE_PASS2_BG
	_frame_counter = 0

func _capture_background() -> void:
	var img := _vp.get_texture().get_image()
	if img == null or img.is_empty():
		_fail_job("Empty viewport image on background pass")
		return
	var err := img.save_png(str(_current_job.get("bg_png", "")))
	if err != OK:
		_fail_job("Failed to save background PNG")
		return

	var p1 := _stage.get_node_or_null("FighterP1_L0")
	var p2 := _stage.get_node_or_null("FighterP2_L0")
	var keep: Array = []
	if p1 is Node3D:
		(p1 as Node3D).visible = true
		keep.append(p1)
	if p2 is Node3D:
		(p2 as Node3D).visible = true
		keep.append(p2)

	_hide_non_fighters(_stage, keep)
	_force_black_environment(_stage)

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

	_phase = PHASE_PASS3_MASK
	_frame_counter = 0

func _capture_mask() -> void:
	var img := _vp.get_texture().get_image()
	if img == null or img.is_empty():
		_fail_job("Empty viewport image on mask pass")
		return
	var err := img.save_png(str(_current_job.get("mask_png", "")))
	if err != OK:
		_fail_job("Failed to save mask PNG")
		return

	_current_meta["ok"] = true
	_results.append(_current_meta)
	print(
		"[m3_capture] OK: %s (%s %dx%d) | CPU=%.2fms GPU=%.2fms"
		% [
			str(_current_meta["panel_id"]),
			str(_current_meta["aspect_label"]),
			int(_current_meta["width"]),
			int(_current_meta["height"]),
			float(_current_meta["cpu_frame_ms"]),
			float(_current_meta["gpu_frame_ms"]),
		]
	)
	_teardown_vp()

func _fail_job(reason: String) -> void:
	printerr("[m3_capture] FAIL: %s" % reason)
	_failures.append(reason)
	_current_meta["ok"] = false
	_current_meta["error"] = reason
	_results.append(_current_meta)
	_teardown_vp()

func _teardown_vp() -> void:
	if _vp != null and is_instance_valid(_vp):
		_vp.queue_free()
	_vp = null
	_stage = null
	_hud = null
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
	if node is MeshInstance3D:
		var mi := node as MeshInstance3D
		if mi.name.to_lower().contains("smear") or mi.name.to_lower().contains("polymer"):
			mi.visible = false
			return
		mi.material_override = mat
		if mi.mesh != null:
			for s in range(mi.mesh.get_surface_count()):
				mi.set_surface_override_material(s, mat)
	elif node is GeometryInstance3D:
		(node as GeometryInstance3D).material_override = mat
	for child in node.get_children():
		_apply_material_override_recursive(child, mat)

static func _median(vals: Array[float]) -> float:
	if vals.is_empty():
		return 0.0
	var s := vals.duplicate()
	s.sort()
	return float(s[s.size() / 2])

func _write_summary() -> void:
	if _summary_path.is_empty():
		return
	var f := FileAccess.open(_summary_path, FileAccess.WRITE)
	if f != null:
		f.store_string(JSON.stringify({
			"ok": _failures.is_empty(),
			"failures": Array(_failures),
			"results": _results,
		}, "  "))
		f.close()
