extends PenanceStageArena
class_name PenanceStageCathedralColdIron

## WS4 Phase 2 L2 Stage: Cathedral of Cold Iron (`stage_id = "cathedral_cold_iron"`).
## Echoing corporate basilica of dark fluted concrete, tarnished silver relief plates,
## chanting cybernetic choir monks, and decorative marble columns concealing cable bundles.
## Round-state storytelling:
## - Round 1: Cold silver-cyan Synod nave vigil; intact marble corner columns; steady choir chant.
## - Round 2: Choir litany intensifies; upper golden liturgical braziers ignite; column hairline glow.
## - Final Round: Inquisition climax; marble columns splinter exposing pulsing fiber-optic cables;
##   crimson clerestory shafts descend high above the nave.

@onready var choir_monks: Node3D = get_node_or_null("StageGeometry/ChoirMonks")
@onready var upper_braziers: Node3D = get_node_or_null("StageGeometry/UpperBraziers")
@onready var inquisition_beams: Node3D = get_node_or_null("StageGeometry/InquisitionBeams")
@onready var inquisition_light_l: OmniLight3D = get_node_or_null("StageGeometry/InquisitionBeams/InquisitionLightLeft")
@onready var inquisition_light_r: OmniLight3D = get_node_or_null("StageGeometry/InquisitionBeams/InquisitionLightRight")
@onready var left_col_intact: Node3D = get_node_or_null("StageGeometry/LeftCornerIntact")
@onready var left_col_splintered: Node3D = get_node_or_null("StageGeometry/LeftCornerSplintered")
@onready var right_col_intact: Node3D = get_node_or_null("StageGeometry/RightCornerIntact")
@onready var right_col_splintered: Node3D = get_node_or_null("StageGeometry/RightCornerSplintered")

var _effective_round: int = 1
var _monk_nodes: Array[Node3D] = []
var _monk_base_y: Array[float] = []

func _ready() -> void:
	stage_id = "cathedral_cold_iron"
	stage_display_name = "Cathedral of Cold Iron"
	if choir_monks != null:
		for child in choir_monks.get_children():
			if child is Node3D:
				_monk_nodes.append(child)
				_monk_base_y.append(child.position.y)
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if upper_braziers != null:
		upper_braziers.visible = _effective_round >= 2

	if inquisition_beams != null:
		inquisition_beams.visible = _effective_round >= 3

	if inquisition_light_l != null:
		inquisition_light_l.light_energy = 2.4 if _effective_round >= 3 else 0.0
	if inquisition_light_r != null:
		inquisition_light_r.light_energy = 2.4 if _effective_round >= 3 else 0.0

	# Final round escalates destruction so both columns reveal exposed bundled cabling,
	# while Rounds 1-2 respect individual wall-bounce impacts.
	var show_left_splinter := _left_wall_damaged or _effective_round >= 3
	var show_right_splinter := _right_wall_damaged or _effective_round >= 3
	_set_column_fracture_state(-1, show_left_splinter)
	_set_column_fracture_state(1, show_right_splinter)

func _step_stage_environment(_delta: float) -> void:
	# Subtle synchronized liturgical swaying of the background cybernetic choir monks.
	var cadence := 1.4 if _effective_round == 1 else (2.5 if _effective_round == 2 else 3.6)
	for i in range(_monk_nodes.size()):
		var monk := _monk_nodes[i]
		var phase := float(i) * 0.45
		monk.position.y = _monk_base_y[i] + sin(_stage_time * cadence + phase) * 0.04
		monk.rotation_degrees.x = sin(_stage_time * cadence + phase) * (2.5 if _effective_round < 3 else 5.5)

	if _effective_round >= 3:
		var pulse := 1.8 + 0.9 * sin(_stage_time * 4.5)
		if inquisition_light_l != null:
			inquisition_light_l.light_energy = pulse
		if inquisition_light_r != null:
			inquisition_light_r.light_energy = pulse

func _apply_wall_bounce_visual(side: int) -> void:
	_set_column_fracture_state(side, true)

func _set_column_fracture_state(side: int, splintered: bool) -> void:
	if side < 0:
		if left_col_intact != null:
			left_col_intact.visible = not splintered
		if left_col_splintered != null:
			left_col_splintered.visible = splintered
	else:
		if right_col_intact != null:
			right_col_intact.visible = not splintered
		if right_col_splintered != null:
			right_col_splintered.visible = splintered
