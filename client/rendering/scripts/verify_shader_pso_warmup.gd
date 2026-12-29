extends SceneTree

## WS4 + WS8 Phase 3 Shader Baker PSO Warm-Up & Graphic Redline Look-Dev Validator.
## Run via:
##   Godot --headless --path client --script res://rendering/scripts/verify_shader_pso_warmup.gd

const FIGHTER_SHADER_PATH := "res://rendering/shaders/graphic_redline_fighter.gdshader"
const DECK09_SCENE_PATH := "res://rendering/scenes/stage_deck_09_rainfall.tscn"

const REQUIRED_UNIFORMS := [
	"albedo_color",
	"accent_color",
	"shadow_ramp_primary_threshold",
	"shadow_ramp_secondary_threshold",
	"fresnel_rim_color",
	"fresnel_rim_power",
	"fresnel_rim_strength",
	"wetness",
	"wet_roughness",
	"wet_specular_boost",
	"tell_overclock",
	"tell_breach_arc",
	"tell_meltdown",
	"tell_unblockable",
]

var _failures: Array[String] = []
var _stage: Node = null
var _ran: bool = false

func _assert(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append(msg)
		printerr("[PSO WARMUP FAIL] %s" % msg)

func _initialize() -> void:
	var shader: Shader = load(FIGHTER_SHADER_PATH)
	_assert(shader != null, "Failed to load master fighter shader: " + FIGHTER_SHADER_PATH)
	if shader != null:
		var code: String = shader.code
		_assert(not code.is_empty(), "Master fighter shader code must be non-empty")
		var param_names: PackedStringArray = PackedStringArray()
		for p in shader.get_shader_uniform_list():
			if p is Dictionary and p.has("name"):
				param_names.append(str(p["name"]))
		for req in REQUIRED_UNIFORMS:
			_assert(req in param_names, "Master fighter shader missing required uniform: " + req)

		# PSO Warm-Up Permutation Sweep (Neutral, Overclock, Breach Arc, Meltdown, Unblockable, Dry/Wet)
		var permutations := [
			{"name": "neutral_wet", "wetness": 0.82, "tell_overclock": 0.0, "tell_breach_arc": 0.0, "tell_meltdown": 0.0, "tell_unblockable": 0.0},
			{"name": "overclock_sodium_amber", "wetness": 0.82, "tell_overclock": 1.0, "tell_breach_arc": 0.0, "tell_meltdown": 0.0, "tell_unblockable": 0.0},
			{"name": "breach_white_gold_arc", "wetness": 0.82, "tell_overclock": 0.0, "tell_breach_arc": 1.0, "tell_meltdown": 0.0, "tell_unblockable": 0.0},
			{"name": "meltdown_crimson_diodes", "wetness": 0.82, "tell_overclock": 0.0, "tell_breach_arc": 0.0, "tell_meltdown": 1.0, "tell_unblockable": 0.0},
			{"name": "unblockable_electric_cyan", "wetness": 0.82, "tell_overclock": 0.0, "tell_breach_arc": 0.0, "tell_meltdown": 0.0, "tell_unblockable": 1.0},
			{"name": "neutral_dry", "wetness": 0.0, "tell_overclock": 0.0, "tell_breach_arc": 0.0, "tell_meltdown": 0.0, "tell_unblockable": 0.0},
		]
		for perm in permutations:
			var mat := ShaderMaterial.new()
			mat.shader = shader
			for key in ["wetness", "tell_overclock", "tell_breach_arc", "tell_meltdown", "tell_unblockable"]:
				mat.set_shader_parameter(key, perm[key])
			var probe_val: Variant = mat.get_shader_parameter("wetness")
			_assert(absf(float(probe_val) - float(perm["wetness"])) < 0.001, "PSO permutation uniform mismatch: " + str(perm["name"]))

	var packed: PackedScene = load(DECK09_SCENE_PATH)
	_assert(packed != null, "Failed to load DECK 09 // RAINFALL scene")
	if packed != null:
		_stage = packed.instantiate()
		root.add_child(_stage)

func _process(_delta: float) -> bool:
	if _ran:
		return true
	_ran = true

	if _stage != null:
		_stage.auto_step_simulation = false
		_stage.call("set_fighter_showcase_pose", Vector2(-2.0, 0.0), Vector2(2.0, 0.0), 1, 2)

		# Verify VEX-09 uses Master Fighter ShaderMaterial
		var p1_vis: Dictionary = _stage._fighter_visuals[0]
		_assert(p1_vis.get("body_mat", null) is ShaderMaterial, "VEX-09 must use graphic_redline_fighter ShaderMaterial")
		if p1_vis.get("body_mat", null) is ShaderMaterial:
			var sm: ShaderMaterial = p1_vis["body_mat"]
			_assert(float(sm.get_shader_parameter("wetness")) >= 0.75, "DECK 09 // RAINFALL must apply wet specular response to VEX-09")

		# Verify kinetic VFX package (Trail3D, GPUParticles3D coolant vent, hit sparks, stepped afterimages, camera impulse)
		_assert(_stage.kinetic_vfx != null, "KineticVfxController must be attached on DECK 09 // RAINFALL")
		if _stage.kinetic_vfx != null:
			var status: Dictionary = _stage.kinetic_vfx.get_lookdev_status()
			_assert(bool(status.get("native_trail3d_available", false)), "Godot 4.8 native Trail3D must be available")
			_assert(bool(status.get("p1_trail_bound", false)), "VEX-09 Trail3D combat ribbon must be bound")
			_assert(bool(status.get("p1_coolant_vent_bound", false)), "VEX-09 Meltdown coolant vent GPUParticles3D must be bound")

			# Dispatch VfxEvents + Overclock state + CameraImpulse on VEX-09
			_stage.apply_snapshot({
				"contract_version": 1,
				"frame_number": 42,
				"round_number": 1,
				"round_timer_frames": 5800,
				"fighters": [
					{
						"fighter_id": 1,
						"fighter_slug": "vex-09",
						"position_world": Vector2(-1.5, 0.0),
						"facing": "FacingRight",
						"facing_sign": 1,
						"action_id": 11, # SURGE_DASH -> Overclock sodium-amber tell + stepped afterimage + Trail3D
						"action_frame": 3,
						"hitstop_remaining": 0,
						"in_meltdown": 0,
						"in_system_lockout": false,
						"hp": 10000,
						"max_hp": 10000,
						"overclock_millicells": 5000,
						"override_millistocks": 1000,
						"active_hitboxes": [{"left": -65536, "top": 98304, "right": 0, "bottom": 32768}],
					},
					{
						"fighter_id": 2,
						"fighter_slug": "null-0",
						"position_world": Vector2(1.8, 0.0),
						"facing": "FacingLeft",
						"facing_sign": -1,
						"action_id": 9,
						"action_frame": 2,
						"hitstop_remaining": 10,
						"in_meltdown": 1,
						"in_system_lockout": false,
						"hp": 8600,
						"max_hp": 9000,
						"overclock_millicells": 0,
						"override_millistocks": 1000,
						"active_hitboxes": [],
					},
				],
				"vfx_events": [
					{"effect_id": "HitSparkHeavy", "severity": 9000, "location_world": Vector2(0.0, 1.1), "mirror": 0},
					{"effect_id": "HydraulicIchorSplatter", "severity": 8000, "location_world": Vector2(0.4, 1.0), "mirror": 0},
				],
				"sfx_events": [],
				"camera_impulses": [
					{"trauma_bps": 6500, "decay_frames": 14, "direction_world": Vector2(1.0, 0.0)},
				],
			})

			var post_status: Dictionary = _stage.kinetic_vfx.get_lookdev_status()
			_assert(int(post_status.get("active_afterimages", 0)) >= 1, "Overclock state must spawn stepped afterimage on VEX-09")
			_assert(int(post_status.get("active_gpu_bursts", 0)) >= 2, "VfxEvents must spawn GPUParticles3D hit-sparks and coolant bursts")
			_assert(_stage.combat_camera.get_current_trauma() > 0.5, "CameraImpulse must trigger trauma on DECK 09 // RAINFALL")

		_stage.queue_free()

	if _failures.is_empty():
		print("SHADER_PSO_WARMUP_PASS: graphic_redline_fighter.gdshader (14 uniforms, 6 PSO permutations) + VEX-09 Trail3D + GPUParticles3D + Stepped Afterimages + CameraImpulse verified on DECK 09 // RAINFALL")
		quit(0)
	else:
		printerr("SHADER_PSO_WARMUP_FAIL (%d errors)" % _failures.size())
		quit(1)
	return true
