extends PenanceStageArena
class_name PenanceStageTransitLineZero

## WS4 Phase 2 L2 Stage: Transit Line Zero (`stage_id = "transit_line_zero"`).
## Open roof of a high-speed mag-lev freight car racing through brutalist lower-slum viaducts.
## Round-state storytelling:
## - Round 1: Viaduct cruise speed; passing overhead maintenance arches & neon signs cast
##   rhythmic shadow sweeps across the deck.
## - Round 2: Sub-spire tunnel overclock; higher scroll velocity & amber tunnel hazard strips.
## - Final Round: Redline emergency transit; extreme arch sweep cadence & crimson brake-arc strobes.

const ARCH_SPAN_MIN_X := -20.0
const ARCH_SPAN_MAX_X := 20.0
const SIGN_SPAN_MIN_X := -24.0
const SIGN_SPAN_MAX_X := 24.0

@onready var passing_arches: Node3D = get_node_or_null("StageGeometry/PassingArches")
@onready var passing_neon_signs: Node3D = get_node_or_null("StageGeometry/PassingNeonSigns")
@onready var tunnel_hazards: Node3D = get_node_or_null("StageGeometry/TunnelHazardStrips")
@onready var redline_strobes: Node3D = get_node_or_null("StageGeometry/RedlineStrobes")
@onready var redline_light_left: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightLeft")
@onready var redline_light_right: OmniLight3D = get_node_or_null("StageGeometry/RedlineStrobes/RedlineLightRight")
@onready var sweep_light: DirectionalLight3D = get_node_or_null("SodiumKeyLight")
@onready var left_coupler_arc: Node3D = get_node_or_null("StageGeometry/LeftCouplerArc")
@onready var right_coupler_arc: Node3D = get_node_or_null("StageGeometry/RightCouplerArc")

var _effective_round: int = 1
var _arch_scroll_speed: float = 11.0
var _sign_scroll_speed: float = 6.5

func _ready() -> void:
	stage_id = "transit_line_zero"
	stage_display_name = "Transit Line Zero"
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	match _effective_round:
		1:
			_arch_scroll_speed = 11.0
			_sign_scroll_speed = 6.5
		2:
			_arch_scroll_speed = 17.5
			_sign_scroll_speed = 10.5
		_:
			_arch_scroll_speed = 25.0
			_sign_scroll_speed = 15.0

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
	# Scroll overhead maintenance arches to convey high-speed mag-lev transit.
	if passing_arches != null:
		var span := ARCH_SPAN_MAX_X - ARCH_SPAN_MIN_X
		for child in passing_arches.get_children():
			if child is Node3D:
				child.position.x -= _arch_scroll_speed * delta
				if child.position.x < ARCH_SPAN_MIN_X:
					child.position.x += span

	# Parallax scroll for distant high-altitude Synod neon signage.
	if passing_neon_signs != null:
		var sign_span := SIGN_SPAN_MAX_X - SIGN_SPAN_MIN_X
		for child in passing_neon_signs.get_children():
			if child is Node3D:
				child.position.x -= _sign_scroll_speed * delta
				if child.position.x < SIGN_SPAN_MIN_X:
					child.position.x += sign_span

	# Rhythmic shadow-sweep modulation synced to overhead arch cadence (never dropping below readable minimum).
	if sweep_light != null:
		var sweep_freq := 3.2 if _effective_round == 1 else (5.0 if _effective_round == 2 else 7.4)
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
