extends ExoshellStageArena
class_name ExoshellStageMaglev00

## WS4 L2 Stage: MAGLEV 00 (`stage_id = "maglev_00"`).
## Open roof of a high-speed magnetic-levitation industrial freight car racing through
## brutalist lower-sector transit tunnels under signal-orange maintenance gantries.
##
## Round-state environmental storytelling (docs/01-gdd.md §6):
## - Round 1: Transit cruise speed; passing overhead signal-orange maintenance gantries
##   and hazard arches cast rapid, rhythmic shadow sweeps across the fighters.
## - Round 2: Sub-sector tunnel overclock; higher scroll velocity & signal-orange/volt
##   tunnel hazard strips.
## - Final Round: Redline emergency transit; extreme gantry sweep cadence & crimson
##   magnetic brake-arc strobes.

const ARCH_SPAN_MIN_X := -20.0
const ARCH_SPAN_MAX_X := 20.0
const SIGN_SPAN_MIN_X := -24.0
const SIGN_SPAN_MAX_X := 24.0

@onready var passing_gantries: Node3D = get_node_or_null("StageGeometry/PassingGantries")
@onready var passing_telemetry_signs: Node3D = get_node_or_null("StageGeometry/PassingTelemetrySigns")
@onready var tunnel_hazards: Node3D = get_node_or_null("StageGeometry/TunnelHazardStrips")
@onready var redline_strobes: Node3D = get_node_or_null("StageGeometry/RedlineStrobes")
@onready var redline_light_left: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightLeft")
@onready var redline_light_right: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightRight")
@onready var sweep_light: DirectionalLight3D = get_node_or_null("KeyLight")
@onready var left_coupler_arc: Node3D = get_node_or_null("StageGeometry/LeftCouplerArc")
@onready var right_coupler_arc: Node3D = get_node_or_null("StageGeometry/RightCouplerArc")

var _effective_round: int = 1
var _gantry_scroll_speed: float = 11.5
var _sign_scroll_speed: float = 6.8

func _ready() -> void:
	stage_id = "maglev_00"
	stage_display_name = "MAGLEV 00"
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	match _effective_round:
		1:
			_gantry_scroll_speed = 11.5
			_sign_scroll_speed = 6.8
		2:
			_gantry_scroll_speed = 18.0
			_sign_scroll_speed = 10.8
		_:
			_gantry_scroll_speed = 25.5
			_sign_scroll_speed = 15.5

	if tunnel_hazards != null:
		tunnel_hazards.visible = _effective_round >= 2

	if redline_strobes != null:
		redline_strobes.visible = _effective_round >= 3

	if redline_light_left != null:
		redline_light_left.light_energy = 2.6 if _effective_round >= 3 else 0.0
	if redline_light_right != null:
		redline_light_right.light_energy = 2.6 if _effective_round >= 3 else 0.0

	if left_coupler_arc != null:
		left_coupler_arc.visible = _left_wall_damaged
	if right_coupler_arc != null:
		right_coupler_arc.visible = _right_wall_damaged

func _step_stage_environment(delta: float) -> void:
	# Scroll overhead signal-orange maintenance gantries to convey high-speed mag-lev transit.
	if passing_gantries != null:
		var span := ARCH_SPAN_MAX_X - ARCH_SPAN_MIN_X
		for child in passing_gantries.get_children():
			if child is Node3D:
				child.position.x -= _gantry_scroll_speed * delta
				if child.position.x < ARCH_SPAN_MIN_X:
					child.position.x += span

	# Parallax scroll for distant brutalist tunnel telemetry signage.
	if passing_telemetry_signs != null:
		var sign_span := SIGN_SPAN_MAX_X - SIGN_SPAN_MIN_X
		for child in passing_telemetry_signs.get_children():
			if child is Node3D:
				child.position.x -= _sign_scroll_speed * delta
				if child.position.x < SIGN_SPAN_MIN_X:
					child.position.x += sign_span

	# Rhythmic shadow-sweep modulation synced to overhead gantry cadence.
	if sweep_light != null:
		var sweep_freq := 3.4 if _effective_round == 1 else (5.2 if _effective_round == 2 else 7.6)
		var sweep_wave := 0.88 + 0.14 * sin(_stage_time * sweep_freq)
		sweep_light.light_energy = _base_key_energy * sweep_wave

	# Crimson emergency coupler strobes during Final Round redline transit.
	if _effective_round >= 3:
		var pulse_l := 1.0 + 2.2 * maxf(0.0, sin(_stage_time * 10.5))
		var pulse_r := 1.0 + 2.2 * maxf(0.0, sin(_stage_time * 10.5 + PI))
		if redline_light_left != null:
			redline_light_left.light_energy = pulse_l
		if redline_light_right != null:
			redline_light_right.light_energy = pulse_r

func _apply_wall_bounce_visual(side: int) -> void:
	if side < 0 and left_coupler_arc != null:
		left_coupler_arc.visible = true
	elif side > 0 and right_coupler_arc != null:
		right_coupler_arc.visible = true
