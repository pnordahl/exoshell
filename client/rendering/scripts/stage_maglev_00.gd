extends ExoshellStageArena
class_name ExoshellStageMaglev00

## WS4 M3 Graphic Redline Look-Dev Stage: MAGLEV 00 (`stage_id = "maglev_00"`).
## Open roof of a high-speed magnetic-levitation industrial freight car racing through
## brutalist lower-sector transit tunnels under signal-orange maintenance gantries:
## - Oil-slicked steel freight grating (`wet_steel_grate.gdshader`, Forward+ SSR) with
##   under-deck linear-motor traction glow.
## - Brutalist lower-sector transit tunnel wall & multi-layer parallax concrete pylons
##   (`brutalist_megastructure.gdshader`) in atmospheric tunnel fog.
## - Passing overhead maintenance gantries with volumetric light cones & Swiss-grid
##   holographic sector telemetry signage (`swiss_monolith_holo.gdshader`).
##
## Round-state environmental escalation (docs/01-gdd.md §6):
## - Round 1: Transit cruise speed; rhythmic gantry shadow-sweeps & nominal sector telemetry.
## - Round 2: Sub-sector tunnel overclock; higher parallax velocity, upper tunnel hazard
##   strips, electromagnetic rail brake-spark plumes (`GPUParticles3D`), faster waveforms.
## - Final Round: Redline emergency transit; extreme gantry cadence, alternating crimson /
##   signal-orange coupler strobes, redline telemetry alert mode, and crimson gantry cones.

const ARCH_SPAN_MIN_X := -20.0
const ARCH_SPAN_MAX_X := 20.0
const SIGN_SPAN_MIN_X := -24.0
const SIGN_SPAN_MAX_X := 24.0
const PYLON_SPAN_MIN_X := -24.0
const PYLON_SPAN_MAX_X := 24.0

@onready var freight_floor: MeshInstance3D = get_node_or_null("StageGeometry/FreightCarRoof")
@onready var deep_pylons: Node3D = get_node_or_null("StageGeometry/DeepTunnelPylons")
@onready var passing_gantries: Node3D = get_node_or_null("StageGeometry/PassingGantries")
@onready var passing_telemetry_signs: Node3D = get_node_or_null("StageGeometry/PassingTelemetrySigns")
@onready var speed_streaks: GPUParticles3D = get_node_or_null("StageGeometry/TransitSpeedStreaks")
@onready var traction_light: OmniLight3D = get_node_or_null("StageGeometry/MaglevTractionLight")
@onready var tunnel_hazards: Node3D = get_node_or_null("StageGeometry/TunnelHazardStrips")
@onready var brake_sparks: GPUParticles3D = get_node_or_null("StageGeometry/TunnelHazardStrips/Round2BrakeSparks")
@onready var redline_strobes: Node3D = get_node_or_null("StageGeometry/RedlineStrobes")
@onready var redline_light_left: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightLeft")
@onready var redline_light_right: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightRight")
@onready var sweep_light: DirectionalLight3D = get_node_or_null("KeyLight")
@onready var left_coupler_arc: Node3D = get_node_or_null("StageGeometry/LeftCouplerArc")
@onready var right_coupler_arc: Node3D = get_node_or_null("StageGeometry/RightCouplerArc")

var _effective_round: int = 1
var _gantry_scroll_speed: float = 11.5
var _sign_scroll_speed: float = 6.8
var _pylon_scroll_speed: float = 4.4
var _holo_panels: Array[MeshInstance3D] = []
var _gantry_cone_mats: Array[StandardMaterial3D] = []
var _left_arc_beam: Node3D = null
var _right_arc_beam: Node3D = null
var _left_arc_sparks: GPUParticles3D = null
var _right_arc_sparks: GPUParticles3D = null

func _ready() -> void:
	stage_id = "maglev_00"
	stage_display_name = "MAGLEV 00"
	stage_surface_wetness = 0.45

	if freight_floor != null:
		var fm: Material = freight_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			freight_floor.set_surface_override_material(0, fm.duplicate())

	if passing_telemetry_signs != null:
		for child in passing_telemetry_signs.get_children():
			if child is MeshInstance3D:
				var m: Material = child.get_surface_override_material(0)
				if m is ShaderMaterial:
					child.set_surface_override_material(0, m.duplicate())
				_holo_panels.append(child)

	if passing_gantries != null:
		for gantry in passing_gantries.get_children():
			if gantry is Node3D:
				var cone := gantry.get_node_or_null("GantryLightCone")
				if cone is MeshInstance3D:
					var cm: Material = (cone as MeshInstance3D).get_surface_override_material(0)
					if cm is StandardMaterial3D:
						var dup := cm.duplicate() as StandardMaterial3D
						(cone as MeshInstance3D).set_surface_override_material(0, dup)
						_gantry_cone_mats.append(dup)

	if left_coupler_arc != null:
		_left_arc_beam = left_coupler_arc.get_node_or_null("ArcBeam") as Node3D
		_left_arc_sparks = left_coupler_arc.get_node_or_null("CouplerSparkParticles") as GPUParticles3D
	if right_coupler_arc != null:
		_right_arc_beam = right_coupler_arc.get_node_or_null("ArcBeam") as Node3D
		_right_arc_sparks = right_coupler_arc.get_node_or_null("CouplerSparkParticles") as GPUParticles3D

	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	match _effective_round:
		1:
			_gantry_scroll_speed = 11.5
			_sign_scroll_speed = 6.8
			_pylon_scroll_speed = 4.4
		2:
			_gantry_scroll_speed = 18.5
			_sign_scroll_speed = 11.2
			_pylon_scroll_speed = 7.2
		_:
			_gantry_scroll_speed = 26.5
			_sign_scroll_speed = 16.0
			_pylon_scroll_speed = 10.5

	if speed_streaks != null:
		speed_streaks.emitting = true
		speed_streaks.speed_scale = 1.0 if _effective_round == 1 else (1.55 if _effective_round == 2 else 2.2)

	var hazards_active := _effective_round >= 2
	if tunnel_hazards != null:
		tunnel_hazards.visible = hazards_active
	if brake_sparks != null:
		brake_sparks.emitting = hazards_active
		brake_sparks.speed_scale = 1.0 if _effective_round == 2 else 1.55

	if redline_strobes != null:
		redline_strobes.visible = _effective_round >= 3

	# Update Swiss-grid transit telemetry holos for Round 1 / 2 / Final Round
	var wave_speed := 1.1 if _effective_round == 1 else (2.5 if _effective_round == 2 else 3.8)
	var alert_amt := 1.0 if _effective_round >= 3 else 0.0
	for panel in _holo_panels:
		var sm: Material = panel.get_surface_override_material(0)
		if sm is ShaderMaterial:
			(sm as ShaderMaterial).set_shader_parameter("waveform_speed", wave_speed)
			(sm as ShaderMaterial).set_shader_parameter("alert_mode", alert_amt)

	# Update freight grating traction-coil glow & gantry light cones
	var glow_col := Color(1.0, 0.34, 0.04, 1.0)
	var glow_str := 0.24
	if _effective_round == 2:
		glow_col = Color(1.0, 0.48, 0.06, 1.0)
		glow_str = 0.38
	elif _effective_round >= 3:
		glow_col = Color(1.0, 0.14, 0.06, 1.0)
		glow_str = 0.52

	if freight_floor != null:
		var fm: Material = freight_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_color", glow_col)
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_strength", glow_str)
			(fm as ShaderMaterial).set_shader_parameter("ripple_speed", 1.4 if _effective_round == 1 else (2.4 if _effective_round == 2 else 3.6))

	for cone_mat in _gantry_cone_mats:
		if _effective_round >= 3:
			cone_mat.albedo_color = Color(1.0, 0.18, 0.08, 0.10)
		elif _effective_round == 2:
			cone_mat.albedo_color = Color(1.0, 0.46, 0.10, 0.08)
		else:
			cone_mat.albedo_color = Color(1.0, 0.42, 0.14, 0.065)

	if traction_light != null:
		match _effective_round:
			1:
				traction_light.light_color = Color(1.0, 0.36, 0.06, 1.0)
				traction_light.light_energy = 1.5
			2:
				traction_light.light_color = Color(1.0, 0.48, 0.08, 1.0)
				traction_light.light_energy = 2.2
			_:
				traction_light.light_color = Color(1.0, 0.14, 0.06, 1.0)
				traction_light.light_energy = 3.1

	if redline_light_left != null:
		redline_light_left.light_energy = 3.2 if _effective_round >= 3 else 0.0
	if redline_light_right != null:
		redline_light_right.light_energy = 3.2 if _effective_round >= 3 else 0.0

	_set_coupler_arc_state(-1, _left_wall_damaged)
	_set_coupler_arc_state(1, _right_wall_damaged)

func _step_stage_environment(delta: float) -> void:
	# Multi-layer parallax scroll: foreground gantries -> mid-depth holo signage -> deep concrete pylons.
	if passing_gantries != null:
		var span := ARCH_SPAN_MAX_X - ARCH_SPAN_MIN_X
		for child in passing_gantries.get_children():
			if child is Node3D:
				child.position.x -= _gantry_scroll_speed * delta
				if child.position.x < ARCH_SPAN_MIN_X:
					child.position.x += span

	if passing_telemetry_signs != null:
		var sign_span := SIGN_SPAN_MAX_X - SIGN_SPAN_MIN_X
		for child in passing_telemetry_signs.get_children():
			if child is Node3D:
				child.position.x -= _sign_scroll_speed * delta
				if child.position.x < SIGN_SPAN_MIN_X:
					child.position.x += sign_span

	if deep_pylons != null:
		var pylon_span := PYLON_SPAN_MAX_X - PYLON_SPAN_MIN_X
		for child in deep_pylons.get_children():
			if child is Node3D:
				child.position.x -= _pylon_scroll_speed * delta
				if child.position.x < PYLON_SPAN_MIN_X:
					child.position.x += pylon_span

	# Rhythmic shadow-sweep modulation synced to overhead gantry cadence.
	if sweep_light != null:
		var sweep_freq := 3.4 if _effective_round == 1 else (5.4 if _effective_round == 2 else 8.0)
		var sweep_wave := 0.90 + 0.12 * sin(_stage_time * sweep_freq)
		sweep_light.light_energy = _base_key_energy * sweep_wave

	# Flicker damaged coupler energy arcs when corner wall-bounce has triggered.
	if _left_wall_damaged and _left_arc_beam != null:
		_left_arc_beam.scale = Vector3(1.0, 0.80 + 0.35 * absf(sin(_stage_time * 18.0)), 1.0)
	if _right_wall_damaged and _right_arc_beam != null:
		_right_arc_beam.scale = Vector3(1.0, 0.80 + 0.35 * absf(cos(_stage_time * 18.0)), 1.0)

	# Crimson / signal-orange emergency coupler strobes during Final Round redline transit.
	if _effective_round >= 3:
		var pulse_l := 1.4 + 2.6 * maxf(0.0, sin(_stage_time * 9.8))
		var pulse_r := 1.4 + 2.6 * maxf(0.0, sin(_stage_time * 9.8 + PI))
		if redline_light_left != null:
			redline_light_left.light_energy = pulse_l
		if redline_light_right != null:
			redline_light_right.light_energy = pulse_r

func _apply_wall_bounce_visual(side: int) -> void:
	_set_coupler_arc_state(side, true)

func _set_coupler_arc_state(side: int, active: bool) -> void:
	if side < 0:
		if left_coupler_arc != null:
			left_coupler_arc.visible = active
		if _left_arc_sparks != null:
			_left_arc_sparks.emitting = active
	else:
		if right_coupler_arc != null:
			right_coupler_arc.visible = active
		if _right_arc_sparks != null:
			_right_arc_sparks.emitting = active
