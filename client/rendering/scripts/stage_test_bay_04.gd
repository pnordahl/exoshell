extends ExoshellStageArena
class_name ExoshellStageTestBay04

## WS4 M3 Graphic Redline Look-Dev Stage: TEST BAY 04 (`stage_id = "test_bay_04"`).
## Cavernous, sterile brutalist concrete calibration chamber lined with painted Swiss
## floor measurement grids, overhead gantry floodlight banks with volumetric cones,
## Swiss-grid holographic telemetry readouts, and suspended synthetic chassis racks:
## - Machined dark calibration deck (`wet_steel_grate.gdshader`, Forward+ SSR) with
##   sub-floor diagnostic slit glow and crisp Swiss measurement grid markings.
## - Brutalist precast concrete chamber walls & acoustic baffles
##   (`brutalist_megastructure.gdshader`) with upper observation gallery slits.
## - Three Swiss-grid holographic diagnostic telemetry boards (`swiss_monolith_holo.gdshader`).
##
## Round-state environmental escalation (docs/01-gdd.md §6):
## - Round 1: Baseline sterile calibration chamber; intact matte concrete acoustic panels;
##   steady overhead floodlight cones and nominal Swiss-grid telemetry waveforms.
## - Round 2: Diagnostic telemetry arrays activate with vertical laser scan-bar sweep,
##   faster telemetry waveforms, brighter sub-floor cyan-volt illumination, and brisker
##   chassis gantry micro-oscillation.
## - Final Round / Wall Bounce: Corner acoustic panels crack to expose glowing cyan &
##   signal-orange fiber-optic conduits + breach spark particles (`GPUParticles3D`),
##   telemetry boards switch to redline alert mode, floodlight cones tint warning-amber,
##   and alternating overhead calibration warning strobes fire.

@onready var stage_floor: MeshInstance3D = get_node_or_null("StageGeometry/StageFloor")
@onready var overhead_floodlights: Node3D = get_node_or_null("StageGeometry/OverheadFloodlights")
@onready var telemetry_readouts: Node3D = get_node_or_null("StageGeometry/TelemetryReadouts")
@onready var dust_particles: GPUParticles3D = get_node_or_null("StageGeometry/ChamberDustParticles")
@onready var subfloor_light: OmniLight3D = get_node_or_null("StageGeometry/SubfloorDiagLight")
@onready var chassis_silhouettes: Node3D = get_node_or_null("StageGeometry/SuspendedChassisRacks")
@onready var diagnostic_arrays: Node3D = get_node_or_null("StageGeometry/DiagnosticArrays")
@onready var diag_scan_bar: Node3D = get_node_or_null("StageGeometry/DiagnosticArrays/DiagScanBar")
@onready var calibration_strobes: Node3D = get_node_or_null("StageGeometry/CalibrationStrobes")
@onready var strobe_light_l: OmniLight3D = get_node_or_null("StageGeometry/CalibrationStrobes/CalibrationStrobeLeft")
@onready var strobe_light_r: OmniLight3D = get_node_or_null("StageGeometry/CalibrationStrobes/CalibrationStrobeRight")
@onready var left_panel_intact: Node3D = get_node_or_null("StageGeometry/LeftAcousticPanelIntact")
@onready var left_panel_cracked: Node3D = get_node_or_null("StageGeometry/LeftAcousticPanelCracked")
@onready var right_panel_intact: Node3D = get_node_or_null("StageGeometry/RightAcousticPanelIntact")
@onready var right_panel_cracked: Node3D = get_node_or_null("StageGeometry/RightAcousticPanelCracked")

var _effective_round: int = 1
var _chassis_nodes: Array[Node3D] = []
var _chassis_base_y: Array[float] = []
var _holo_panels: Array[MeshInstance3D] = []
var _flood_cone_mats: Array[StandardMaterial3D] = []
var _left_breach_sparks: GPUParticles3D = null
var _right_breach_sparks: GPUParticles3D = null

func _ready() -> void:
	stage_id = "test_bay_04"
	stage_display_name = "TEST BAY 04"
	stage_surface_wetness = 0.18

	if stage_floor != null:
		var fm: Material = stage_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			stage_floor.set_surface_override_material(0, fm.duplicate())

	if telemetry_readouts != null:
		for child in telemetry_readouts.get_children():
			if child is MeshInstance3D:
				var m: Material = child.get_surface_override_material(0)
				if m is ShaderMaterial:
					child.set_surface_override_material(0, m.duplicate())
				_holo_panels.append(child)

	if overhead_floodlights != null:
		for child in overhead_floodlights.get_children():
			if child is MeshInstance3D and child.name.begins_with("FloodCone"):
				var cm: Material = child.get_surface_override_material(0)
				if cm is StandardMaterial3D:
					var dup := cm.duplicate() as StandardMaterial3D
					child.set_surface_override_material(0, dup)
					_flood_cone_mats.append(dup)

	if chassis_silhouettes != null:
		for child in chassis_silhouettes.get_children():
			if child is Node3D:
				_chassis_nodes.append(child)
				_chassis_base_y.append(child.position.y)

	if left_panel_cracked != null:
		_left_breach_sparks = left_panel_cracked.get_node_or_null("BreachSparks") as GPUParticles3D
	if right_panel_cracked != null:
		_right_breach_sparks = right_panel_cracked.get_node_or_null("BreachSparks") as GPUParticles3D

	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if dust_particles != null:
		dust_particles.emitting = true

	if diagnostic_arrays != null:
		diagnostic_arrays.visible = _effective_round >= 2

	if calibration_strobes != null:
		calibration_strobes.visible = _effective_round >= 3

	# Update Swiss-grid diagnostic telemetry boards for Round 1 / 2 / Final Round
	var wave_speed := 1.0 if _effective_round == 1 else (2.4 if _effective_round == 2 else 3.8)
	var alert_amt := 1.0 if _effective_round >= 3 else 0.0
	for panel in _holo_panels:
		var sm: Material = panel.get_surface_override_material(0)
		if sm is ShaderMaterial:
			(sm as ShaderMaterial).set_shader_parameter("waveform_speed", wave_speed)
			(sm as ShaderMaterial).set_shader_parameter("alert_mode", alert_amt)

	# Update calibration deck sub-floor glow & overhead floodlight volumetric cones
	var glow_col := Color(0.0, 0.78, 0.90, 1.0)
	var glow_str := 0.18
	if _effective_round == 2:
		glow_col = Color(0.18, 0.94, 1.0, 1.0)
		glow_str = 0.34
	elif _effective_round >= 3:
		glow_col = Color(1.0, 0.24, 0.04, 1.0)
		glow_str = 0.46

	if stage_floor != null:
		var fm: Material = stage_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_color", glow_col)
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_strength", glow_str)

	for cone_mat in _flood_cone_mats:
		if _effective_round >= 3:
			cone_mat.albedo_color = Color(1.0, 0.34, 0.10, 0.095)
		elif _effective_round == 2:
			cone_mat.albedo_color = Color(0.55, 0.92, 1.0, 0.072)
		else:
			cone_mat.albedo_color = Color(0.62, 0.88, 1.0, 0.055)

	if subfloor_light != null:
		match _effective_round:
			1:
				subfloor_light.light_color = Color(0.0, 0.84, 0.96, 1.0)
				subfloor_light.light_energy = 1.35
			2:
				subfloor_light.light_color = Color(0.18, 0.96, 1.0, 1.0)
				subfloor_light.light_energy = 2.05
			_:
				subfloor_light.light_color = Color(1.0, 0.24, 0.04, 1.0)
				subfloor_light.light_energy = 2.9

	if strobe_light_l != null:
		strobe_light_l.light_energy = 3.0 if _effective_round >= 3 else 0.0
	if strobe_light_r != null:
		strobe_light_r.light_energy = 3.0 if _effective_round >= 3 else 0.0

	var show_left_cracked := _left_wall_damaged or _effective_round >= 3
	var show_right_cracked := _right_wall_damaged or _effective_round >= 3
	_set_panel_breach_state(-1, show_left_cracked)
	_set_panel_breach_state(1, show_right_cracked)

func _step_stage_environment(_delta: float) -> void:
	# Subtle mechanical suspension micro-oscillation on background synthetic chassis racks.
	var cadence := 1.1 if _effective_round == 1 else (2.2 if _effective_round == 2 else 3.4)
	for i in range(_chassis_nodes.size()):
		var rack := _chassis_nodes[i]
		var phase := float(i) * 0.65
		rack.position.y = _chassis_base_y[i] + sin(_stage_time * cadence + phase) * 0.06
		rack.rotation_degrees.y = sin(_stage_time * (cadence * 0.5) + phase) * (2.2 if _effective_round < 3 else 4.8)

	# Vertical diagnostic laser scan-bar sweep along upper backwall in Round 2+.
	if _effective_round >= 2 and diag_scan_bar != null:
		var scan_speed := 1.8 if _effective_round == 2 else 3.2
		diag_scan_bar.position.y = 4.6 + sin(_stage_time * scan_speed) * 1.45

	if _effective_round >= 3:
		var pulse_l := 1.4 + 2.4 * maxf(0.0, sin(_stage_time * 7.8))
		var pulse_r := 1.4 + 2.4 * maxf(0.0, sin(_stage_time * 7.8 + PI))
		if strobe_light_l != null:
			strobe_light_l.light_energy = pulse_l
		if strobe_light_r != null:
			strobe_light_r.light_energy = pulse_r

func _apply_wall_bounce_visual(side: int) -> void:
	_set_panel_breach_state(side, true)

func _set_panel_breach_state(side: int, cracked: bool) -> void:
	if side < 0:
		if left_panel_intact != null:
			left_panel_intact.visible = not cracked
		if left_panel_cracked != null:
			left_panel_cracked.visible = cracked
		if _left_breach_sparks != null:
			_left_breach_sparks.emitting = cracked
	else:
		if right_panel_intact != null:
			right_panel_intact.visible = not cracked
		if right_panel_cracked != null:
			right_panel_cracked.visible = cracked
		if _right_breach_sparks != null:
			_right_breach_sparks.emitting = cracked
