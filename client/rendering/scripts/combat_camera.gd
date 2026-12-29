extends Camera3D
class_name PenanceCombatCamera

## WS4 Smooth Dynamic 2.5D Fighting-Game Tracking Camera.
## Frames both fighters dynamically by panning midpoint, tracking jumps,
## zooming based on separation, clamping frustum cleanly to stage bounds,
## and applying quadratic screen-shake trauma + directional impulses
## sourced strictly from immutable `FrameSnapshot.camera_impulses`.

const FIXED_ONE := 65536.0
const BASIS_POINTS_ONE := 10000.0

@export var stage_half_width: float = 8.0
@export var stage_visual_margin: float = 1.8
@export var horizontal_framing_padding: float = 2.4
@export var vertical_framing_padding: float = 1.6

@export var min_zoom_z: float = 7.4
@export var max_zoom_z: float = 12.2
@export var base_height_y: float = 1.60
@export var jump_follow_factor: float = 0.42
@export var max_jump_lift_y: float = 1.65
@export var pitch_tilt_deg: float = -4.0

@export var pan_smoothing: float = 11.0
@export var vertical_smoothing: float = 8.5
@export var zoom_smoothing: float = 7.0

@export var max_shake_offset: Vector2 = Vector2(0.32, 0.22)
@export var max_shake_roll_deg: float = 2.2
@export var impulse_offset_scale: float = 0.24
@export var default_trauma_decay_rate: float = 2.6

var _p1_world: Vector2 = Vector2(-2.0, 0.0)
var _p2_world: Vector2 = Vector2(2.0, 0.0)
var _base_pos: Vector3 = Vector3(0.0, 1.85, 7.6)

var _trauma: float = 0.0
var _trauma_decay_rate: float = 2.6
var _shake_clock: float = 0.0
var _directional_kick: Vector2 = Vector2.ZERO

func _ready() -> void:
	_base_pos = position
	snap_to_targets()

func _process(delta: float) -> void:
	step_camera(delta)

func set_fighter_positions(p1_world: Vector2, p2_world: Vector2) -> void:
	_p1_world = p1_world
	_p2_world = p2_world

func apply_camera_impulses(impulses: Array) -> void:
	for imp_var in impulses:
		if not (imp_var is Dictionary):
			continue
		var imp: Dictionary = imp_var
		var trauma_norm := 0.0
		if imp.has("trauma_norm"):
			trauma_norm = float(imp.get("trauma_norm", 0.0))
		else:
			trauma_norm = clampf(float(imp.get("trauma_bps", 0)) / BASIS_POINTS_ONE, 0.0, 1.0)

		var decay_frames := int(imp.get("decay_frames", 12))
		var dir_vec := Vector2.ZERO
		if imp.has("direction_world") and imp["direction_world"] is Vector2:
			dir_vec = imp["direction_world"]
		elif imp.has("direction") and imp["direction"] is Dictionary:
			var d: Dictionary = imp["direction"]
			dir_vec = Vector2(float(d.get("x", 0)) / FIXED_ONE, float(d.get("y", 0)) / FIXED_ONE)

		add_trauma(trauma_norm, decay_frames, dir_vec)

func add_trauma(trauma_norm: float, decay_frames: int = 12, direction: Vector2 = Vector2.ZERO) -> void:
	var clamped := clampf(trauma_norm, 0.0, 1.0)
	if clamped <= 0.0:
		return
	_trauma = clampf(_trauma + clamped, 0.0, 1.0)
	var duration_sec := maxf(float(decay_frames) / 60.0, 0.06)
	_trauma_decay_rate = maxf(1.0 / duration_sec, default_trauma_decay_rate * 0.5)
	if direction.length_squared() > 0.0001:
		_directional_kick = (_directional_kick + direction.normalized() * clamped * impulse_offset_scale).limit_length(0.35)

func get_current_trauma() -> float:
	return _trauma

func compute_target_position() -> Vector3:
	var aspect := _get_viewport_aspect()
	var tan_half_vfov := tan(deg_to_rad(fov) * 0.5)
	var tan_half_hfov := maxf(tan_half_vfov * aspect, 0.1)

	var sep_x := absf(_p2_world.x - _p1_world.x)
	var max_y := maxf(_p1_world.y, _p2_world.y)
	var sep_y := absf(_p2_world.y - _p1_world.y)

	var required_half_w := sep_x * 0.5 + horizontal_framing_padding
	var z_for_width := required_half_w / tan_half_hfov

	var required_half_h := (max_y + 2.1 + vertical_framing_padding) * 0.5 + sep_y * 0.2
	var z_for_height := required_half_h / maxf(tan_half_vfov, 0.1)

	var target_z := clampf(maxf(z_for_width, z_for_height), min_zoom_z, max_zoom_z)

	# Clamp horizontal pan so the camera frustum stays cleanly inside stage bounds.
	var visible_half_w := target_z * tan_half_hfov
	var visual_half_span := stage_half_width + stage_visual_margin
	var max_pan_x := maxf(0.0, visual_half_span - visible_half_w)
	var mid_x := (_p1_world.x + _p2_world.x) * 0.5
	var target_x := clampf(mid_x, -max_pan_x, max_pan_x)

	var jump_lift := clampf(max_y * jump_follow_factor, 0.0, max_jump_lift_y)
	var target_y := base_height_y + jump_lift

	return Vector3(target_x, target_y, target_z)

func snap_to_targets() -> void:
	_base_pos = compute_target_position()
	_trauma = 0.0
	_directional_kick = Vector2.ZERO
	h_offset = 0.0
	v_offset = 0.0
	position = _base_pos
	rotation_degrees = Vector3(pitch_tilt_deg, 0.0, 0.0)

func step_camera(delta: float) -> void:
	var dt := maxf(delta, 0.0)
	var target := compute_target_position()

	var tx := 1.0 - exp(-pan_smoothing * dt)
	var ty := 1.0 - exp(-vertical_smoothing * dt)
	var tz := 1.0 - exp(-zoom_smoothing * dt)

	_base_pos.x = lerpf(_base_pos.x, target.x, tx)
	_base_pos.y = lerpf(_base_pos.y, target.y, ty)
	_base_pos.z = lerpf(_base_pos.z, target.z, tz)

	# Quadratic trauma screen-shake + damped directional kick.
	var shake_x := 0.0
	var shake_y := 0.0
	var shake_roll := 0.0

	if _trauma > 0.0001:
		_shake_clock += dt * 48.0
		var shake := _trauma * _trauma
		shake_x = sin(_shake_clock * 1.73) * cos(_shake_clock * 0.89) * max_shake_offset.x * shake
		shake_y = cos(_shake_clock * 2.11) * sin(_shake_clock * 1.17) * max_shake_offset.y * shake
		shake_roll = sin(_shake_clock * 1.41) * max_shake_roll_deg * shake
		_trauma = maxf(0.0, _trauma - _trauma_decay_rate * dt)
	else:
		_trauma = 0.0

	_directional_kick = _directional_kick.lerp(Vector2.ZERO, 1.0 - exp(-18.0 * dt))

	position = _base_pos
	h_offset = shake_x + _directional_kick.x
	v_offset = shake_y + _directional_kick.y
	rotation_degrees = Vector3(pitch_tilt_deg, 0.0, shake_roll)

func _get_viewport_aspect() -> float:
	var vp := get_viewport()
	if vp != null:
		var sz := vp.get_visible_rect().size
		if sz.y > 1.0:
			return sz.x / sz.y
	return 16.0 / 9.0
