extends ExoshellStageArena
class_name ExoshellStageTestBay04

## WS4 L2 Stage: TEST BAY 04 (`stage_id = "test_bay_04"`).
## Cavernous, sterile brutalist concrete calibration chamber lined with painted Swiss
## floor measurement grids, overhead floodlight banks, and suspended matte-white
## synthetic chassis silhouettes.
##
## Round-state environmental storytelling (docs/01-gdd.md §6):
## - Round 1: Baseline sterile calibration chamber; intact matte concrete acoustic panels;
##   steady overhead floodlight banks and suspended synthetic chassis frames.
## - Round 2: Diagnostic telemetry arrays activate; upper calibration light bars intensify.
## - Final Round / Wall Bounce: Matte concrete acoustic panels crack, exposing glowing
##   cyan & signal-orange fiber-optic routing conduits and triggering automated overhead
##   calibration warning strobes.

@onready var chassis_silhouettes: Node3D = get_node_or_null("StageGeometry/SuspendedChassisRacks")
@onready var diagnostic_arrays: Node3D = get_node_or_null("StageGeometry/DiagnosticArrays")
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

func _ready() -> void:
	stage_id = "test_bay_04"
	stage_display_name = "TEST BAY 04"
	if chassis_silhouettes != null:
		for child in chassis_silhouettes.get_children():
			if child is Node3D:
				_chassis_nodes.append(child)
				_chassis_base_y.append(child.position.y)
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if diagnostic_arrays != null:
		diagnostic_arrays.visible = _effective_round >= 2

	if calibration_strobes != null:
		calibration_strobes.visible = _effective_round >= 3

	if strobe_light_l != null:
		strobe_light_l.light_energy = 2.4 if _effective_round >= 3 else 0.0
	if strobe_light_r != null:
		strobe_light_r.light_energy = 2.4 if _effective_round >= 3 else 0.0

	var show_left_cracked := _left_wall_damaged or _effective_round >= 3
	var show_right_cracked := _right_wall_damaged or _effective_round >= 3
	_set_panel_breach_state(-1, show_left_cracked)
	_set_panel_breach_state(1, show_right_cracked)

func _step_stage_environment(_delta: float) -> void:
	# Subtle mechanical suspension micro-oscillation on background synthetic chassis racks.
	var cadence := 1.1 if _effective_round == 1 else (2.1 if _effective_round == 2 else 3.2)
	for i in range(_chassis_nodes.size()):
		var rack := _chassis_nodes[i]
		var phase := float(i) * 0.65
		rack.position.y = _chassis_base_y[i] + sin(_stage_time * cadence + phase) * 0.05
		rack.rotation_degrees.y = sin(_stage_time * (cadence * 0.5) + phase) * (2.0 if _effective_round < 3 else 4.5)

	if _effective_round >= 3:
		var pulse_l := 1.4 + 1.4 * maxf(0.0, sin(_stage_time * 6.5))
		var pulse_r := 1.4 + 1.4 * maxf(0.0, sin(_stage_time * 6.5 + PI))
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
	else:
		if right_panel_intact != null:
			right_panel_intact.visible = not cracked
		if right_panel_cracked != null:
			right_panel_cracked.visible = cracked
