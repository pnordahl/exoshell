extends Camera3D
class_name ExoshellCombatCamera

## WS4 Smooth Dynamic 2.5D Fighting-Game Tracking Camera + L3 Flatline Cinematics.
## - Frames both fighters dynamically by panning midpoint, tracking jumps,
##   zooming based on separation, clamping frustum cleanly to stage bounds,
##   and applying quadratic screen-shake trauma + directional impulses
##   sourced strictly from immutable `FrameSnapshot.camera_impulses`.
## - Executes multi-beat 3D cinematic perspective sweeps for Level 3 Execution
##   Rite (and Critical Flatline <= 25% vitality) + L1/L2 super-freeze zoom punches,
##   blending seamlessly back to the 2.5D combat plane without mutating sim state.

signal cinematic_started(sequence_name: String, attacker_slot: int, is_critical_flatline: bool)
signal cinematic_phase_changed(phase_name: String)
signal cinematic_finished(sequence_name: String)

const FIXED_ONE := 65536.0
const BASIS_POINTS_ONE := 10000.0

const FLATLINE_DURATION := 2.2
const CRITICAL_FLATLINE_DURATION := 2.6
const SUPER_L2_DURATION := 0.65
const SUPER_L1_DURATION := 0.45

@export var stage_half_width: float = 8.0
@export var stage_visual_margin: float = 1.1
@export var horizontal_framing_padding: float = 1.55
@export var vertical_framing_padding: float = 1.25

@export var min_zoom_z: float = 5.6
@export var max_zoom_z: float = 11.2
@export var base_height_y: float = 1.38
@export var jump_follow_factor: float = 0.42
@export var max_jump_lift_y: float = 1.65
@export var pitch_tilt_deg: float = -4.0
@export var base_fov: float = 38.0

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

# Cinematic L3 Flatline / Super-Freeze state (presentation-only).
var _cinematic_active: bool = false
var _cinematic_sequence: String = ""
var _cinematic_phase: String = "gameplay"
var _cinematic_elapsed: float = 0.0
var _cinematic_duration: float = FLATLINE_DURATION
var _cinematic_super_level: int = 0
var _cinematic_attacker_slot: int = 0
var _cinematic_attacker_world: Vector2 = Vector2(-2.0, 0.0)
var _cinematic_defender_world: Vector2 = Vector2(2.0, 0.0)
var _cinematic_facing_sign: float = 1.0
var _cinematic_is_critical: bool = false
var _cinematic_climax_triggered: bool = false
var _cinematic_preview_locked: bool = false

func _ready() -> void:
	_base_pos = position
	if fov > 1.0:
		base_fov = fov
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

func is_cinematic_active() -> bool:
	return _cinematic_active

func get_cinematic_state() -> Dictionary:
	var progress := 0.0
	if _cinematic_active and _cinematic_duration > 0.001:
		progress = clampf(_cinematic_elapsed / _cinematic_duration, 0.0, 1.0)
	return {
		"active": _cinematic_active,
		"sequence_name": _cinematic_sequence,
		"phase": _cinematic_phase,
		"progress": progress,
		"super_level": _cinematic_super_level,
		"fov": fov,
		"is_critical_flatline": _cinematic_is_critical,
		"attacker_slot": _cinematic_attacker_slot,
	}

## Trigger a Level 3 Flatline (or Critical Flatline when <= 25% vitality)
## cinematic 3D perspective sweep that returns seamlessly to 2.5D gameplay framing.
func trigger_flatline(
	attacker_slot: int,
	attacker_world: Vector2,
	defender_world: Vector2,
	facing_sign: float = 1.0,
	is_critical_flatline: bool = false
) -> void:
	trigger_super_freeze(3, attacker_slot, attacker_world, defender_world, facing_sign, is_critical_flatline)

## Trigger L1 / L2 super-freeze zoom punch or L3 Flatline full cinematic sweep.
func trigger_super_freeze(
	super_level: int,
	attacker_slot: int,
	attacker_world: Vector2,
	defender_world: Vector2,
	facing_sign: float = 1.0,
	is_critical_flatline: bool = false
) -> void:
	var clamped_level := clampi(super_level, 1, 3)
	_cinematic_active = true
	_cinematic_preview_locked = false
	_cinematic_super_level = clamped_level
	_cinematic_attacker_slot = clampi(attacker_slot, 0, 1)
	_cinematic_attacker_world = attacker_world
	_cinematic_defender_world = defender_world
	_cinematic_facing_sign = -1.0 if facing_sign < 0.0 else 1.0
	_cinematic_is_critical = is_critical_flatline and clamped_level >= 3
	_cinematic_elapsed = 0.0
	_cinematic_climax_triggered = false
	_cinematic_phase = "freeze_flash"

	if clamped_level >= 3:
		_cinematic_sequence = "critical_flatline" if _cinematic_is_critical else "flatline"
		_cinematic_duration = CRITICAL_FLATLINE_DURATION if _cinematic_is_critical else FLATLINE_DURATION
		add_trauma(0.55 if _cinematic_is_critical else 0.40, 14, Vector2(_cinematic_facing_sign, 0.2))
	elif clamped_level == 2:
		_cinematic_sequence = "augment_override_l2"
		_cinematic_duration = SUPER_L2_DURATION
		add_trauma(0.28, 10, Vector2(_cinematic_facing_sign, 0.1))
	else:
		_cinematic_sequence = "redline_protocol_l1"
		_cinematic_duration = SUPER_L1_DURATION
		add_trauma(0.22, 8, Vector2(_cinematic_facing_sign, 0.05))

	cinematic_started.emit(_cinematic_sequence, _cinematic_attacker_slot, _cinematic_is_critical)
	cinematic_phase_changed.emit(_cinematic_phase)
	_apply_cinematic_sample(0.0)

## Consume a read-only `super_camera_hook` dictionary emitted by `ExoshellSimBridge`.
func apply_super_camera_hook(hook: Dictionary) -> bool:
	if hook.is_empty() or not bool(hook.get("active", false)):
		return false
	var lvl := int(hook.get("super_level", 0))
	if lvl <= 0:
		return false
	var slot := int(hook.get("attacker_slot", 0))
	var att_pos: Vector2 = hook.get("attacker_position_world", _p1_world if slot == 0 else _p2_world)
	var def_pos: Vector2 = hook.get("defender_position_world", _p2_world if slot == 0 else _p1_world)
	var f_sign := float(hook.get("facing_sign", 1.0))
	var is_crit := bool(hook.get("is_critical_flatline", false))
	trigger_super_freeze(lvl, slot, att_pos, def_pos, f_sign, is_crit)
	return true

## Cancel any running cinematic immediately and restore exact 2.5D combat framing.
func cancel_cinematic() -> void:
	var was_active := _cinematic_active
	var finished_seq := _cinematic_sequence
	_cinematic_active = false
	_cinematic_preview_locked = false
	_cinematic_sequence = ""
	_cinematic_phase = "gameplay"
	_cinematic_elapsed = 0.0
	_cinematic_super_level = 0
	_cinematic_is_critical = false
	_cinematic_climax_triggered = false
	fov = base_fov
	snap_to_targets()
	if was_active:
		cinematic_finished.emit(finished_seq)

## Snap the camera deterministically to a normalized timestamp `t in [0.0, 1.0]`
## of an L3 Flatline sequence (ideal for visual QA screenshot capture).
func set_cinematic_preview_t(
	normalized_t: float,
	attacker_slot: int,
	attacker_world: Vector2,
	defender_world: Vector2,
	facing_sign: float = 1.0,
	is_critical_flatline: bool = false
) -> Dictionary:
	_cinematic_active = true
	_cinematic_preview_locked = true
	_cinematic_super_level = 3
	_cinematic_attacker_slot = clampi(attacker_slot, 0, 1)
	_cinematic_attacker_world = attacker_world
	_cinematic_defender_world = defender_world
	_cinematic_facing_sign = -1.0 if facing_sign < 0.0 else 1.0
	_cinematic_is_critical = is_critical_flatline
	_cinematic_sequence = "critical_flatline" if is_critical_flatline else "flatline"
	_cinematic_duration = CRITICAL_FLATLINE_DURATION if is_critical_flatline else FLATLINE_DURATION
	var clamped_t := clampf(normalized_t, 0.0, 1.0)
	_cinematic_elapsed = clamped_t * _cinematic_duration
	_trauma = 0.0
	_directional_kick = Vector2.ZERO
	h_offset = 0.0
	v_offset = 0.0
	return _apply_cinematic_sample(clamped_t)

## Pure deterministic pose sampler for the 4-beat L3 Flatline sequence:
## - `freeze_flash`  [0.00, 0.22): tight low-angle hero close-up on attacker
## - `orbit_sweep`   [0.22, 0.58): 3D orbital perspective sweep across the 2.5D plane
## - `impact_climax` [0.58, 0.80): wide punch-in framing impact corridor + heavy trauma
## - `return_blend`  [0.80, 1.00]: cubic ease-out back to exact 2.5D gameplay framing
func sample_flatline_pose(
	normalized_t: float,
	attacker_world: Vector2,
	defender_world: Vector2,
	facing_sign: float = 1.0,
	is_critical_flatline: bool = false
) -> Dictionary:
	var t := clampf(normalized_t, 0.0, 1.0)
	var sign_f := -1.0 if facing_sign < 0.0 else 1.0
	var gameplay_pos := compute_target_position()
	var gameplay_look := Vector3(
		gameplay_pos.x,
		gameplay_pos.y + tan(deg_to_rad(pitch_tilt_deg)) * gameplay_pos.z,
		0.0
	)

	var att_anchor := Vector3(attacker_world.x, attacker_world.y + 1.24, 0.0)
	var def_anchor := Vector3(defender_world.x, defender_world.y + 1.12, 0.0)
	var mid_anchor := att_anchor.lerp(def_anchor, 0.48)

	var freeze_z := 2.75 if is_critical_flatline else 3.15
	var freeze_fov := 23.0 if is_critical_flatline else 26.0
	var freeze_roll := sign_f * (10.0 if is_critical_flatline else 7.0)
	var freeze_pos := Vector3(
		attacker_world.x + sign_f * 0.65,
		attacker_world.y + 1.38,
		freeze_z
	)
	var freeze_look := att_anchor + Vector3(sign_f * 0.14, 0.08, 0.0)

	var orbit_radius := 3.35 if is_critical_flatline else 3.70
	var orbit_end_angle := -sign_f * (0.92 if is_critical_flatline else 0.72)
	var orbit_start_angle := sign_f * 0.22
	var orbit_end_pos := Vector3(
		attacker_world.x + sin(orbit_end_angle) * orbit_radius,
		attacker_world.y + 1.56,
		cos(orbit_end_angle) * orbit_radius
	)
	var orbit_end_look := att_anchor.lerp(mid_anchor, 0.72)

	var climax_pos := Vector3(
		mid_anchor.x - sign_f * (1.35 if is_critical_flatline else 1.05),
		mid_anchor.y + 0.12,
		4.35 if is_critical_flatline else 4.75
	)
	var climax_look := mid_anchor + Vector3(sign_f * 0.25, -0.05, 0.0)
	var climax_fov := 47.0 if is_critical_flatline else 44.0
	var climax_roll := -sign_f * (8.5 if is_critical_flatline else 5.0)

	var phase := "return_blend"
	var cam_pos := gameplay_pos
	var cam_look := gameplay_look
	var cam_fov := base_fov
	var cam_roll := 0.0

	if t < 0.22:
		phase = "freeze_flash"
		var u := _ease_out_cubic(t / 0.22)
		cam_pos = gameplay_pos.lerp(freeze_pos, u)
		cam_look = gameplay_look.lerp(freeze_look, u)
		cam_fov = lerpf(base_fov, freeze_fov, u)
		cam_roll = lerpf(0.0, freeze_roll, u)
	elif t < 0.58:
		phase = "orbit_sweep"
		var u := _ease_in_out_cubic((t - 0.22) / 0.36)
		var angle := lerpf(orbit_start_angle, orbit_end_angle, u)
		var r := lerpf(freeze_z, orbit_radius, u)
		var arc_y := lerpf(freeze_pos.y, orbit_end_pos.y, u) + sin(u * PI) * 0.24
		cam_pos = Vector3(
			attacker_world.x + sin(angle) * r,
			arc_y,
			maxf(1.85, cos(angle) * r)
		)
		cam_look = freeze_look.lerp(orbit_end_look, u)
		cam_fov = lerpf(freeze_fov, 34.0, u)
		cam_roll = lerpf(freeze_roll, -sign_f * (9.5 if is_critical_flatline else 6.0), u)
	elif t < 0.80:
		phase = "impact_climax"
		var u := _ease_out_cubic((t - 0.58) / 0.22)
		cam_pos = orbit_end_pos.lerp(climax_pos, u)
		cam_look = orbit_end_look.lerp(climax_look, u)
		cam_fov = lerpf(34.0, climax_fov, u)
		cam_roll = lerpf(-sign_f * (9.5 if is_critical_flatline else 6.0), climax_roll, u)
	else:
		phase = "return_blend"
		var u := _ease_in_out_cubic((t - 0.80) / 0.20)
		cam_pos = climax_pos.lerp(gameplay_pos, u)
		cam_look = climax_look.lerp(gameplay_look, u)
		cam_fov = lerpf(climax_fov, base_fov, u)
		cam_roll = lerpf(climax_roll, 0.0, u)

	return {
		"phase": phase,
		"position": cam_pos,
		"look_at": cam_look,
		"fov": cam_fov,
		"roll_deg": cam_roll,
		"is_critical_flatline": is_critical_flatline,
	}

func _sample_quick_super_freeze_pose(normalized_t: float) -> Dictionary:
	var t := clampf(normalized_t, 0.0, 1.0)
	var gameplay_pos := compute_target_position()
	var gameplay_look := Vector3(
		gameplay_pos.x,
		gameplay_pos.y + tan(deg_to_rad(pitch_tilt_deg)) * gameplay_pos.z,
		0.0
	)
	var punch_pos := Vector3(
		_cinematic_attacker_world.x + _cinematic_facing_sign * 0.45,
		_cinematic_attacker_world.y + 1.42,
		4.6 if _cinematic_super_level == 2 else 5.3
	)
	var punch_look := Vector3(_cinematic_attacker_world.x, _cinematic_attacker_world.y + 1.18, 0.0)
	var punch_fov := 29.0 if _cinematic_super_level == 2 else 31.5
	var punch_roll := _cinematic_facing_sign * (4.5 if _cinematic_super_level == 2 else 3.0)

	var phase := "return_blend"
	var w := 0.0
	if t < 0.35:
		phase = "freeze_flash"
		w = _ease_out_cubic(t / 0.35)
	elif t < 0.65:
		phase = "super_hold"
		w = 1.0
	else:
		phase = "return_blend"
		w = 1.0 - _ease_in_out_cubic((t - 0.65) / 0.35)

	return {
		"phase": phase,
		"position": gameplay_pos.lerp(punch_pos, w),
		"look_at": gameplay_look.lerp(punch_look, w),
		"fov": lerpf(base_fov, punch_fov, w),
		"roll_deg": lerpf(0.0, punch_roll, w),
		"is_critical_flatline": false,
	}

func _apply_cinematic_sample(normalized_t: float) -> Dictionary:
	var pose: Dictionary
	if _cinematic_super_level >= 3:
		pose = sample_flatline_pose(
			normalized_t,
			_cinematic_attacker_world,
			_cinematic_defender_world,
			_cinematic_facing_sign,
			_cinematic_is_critical
		)
	else:
		pose = _sample_quick_super_freeze_pose(normalized_t)

	var new_phase := str(pose.get("phase", "gameplay"))
	if new_phase != _cinematic_phase:
		_cinematic_phase = new_phase
		cinematic_phase_changed.emit(_cinematic_phase)

	if _cinematic_super_level >= 3 and new_phase == "impact_climax" and not _cinematic_climax_triggered:
		_cinematic_climax_triggered = true
		var climax_trauma := 1.0 if _cinematic_is_critical else 0.85
		add_trauma(climax_trauma, 22 if _cinematic_is_critical else 16, Vector2(_cinematic_facing_sign, 0.18))

	var cam_pos: Vector3 = pose["position"]
	var cam_look: Vector3 = pose["look_at"]
	var cam_fov := float(pose["fov"])
	var cam_roll := float(pose["roll_deg"])

	position = cam_pos
	fov = cam_fov
	var dir := cam_look - cam_pos
	if dir.length_squared() > 0.0001:
		var basis_look := Basis.looking_at(dir.normalized(), Vector3.UP)
		basis = basis_look.rotated(basis_look.z, deg_to_rad(cam_roll))
	return pose

static func _ease_out_cubic(x: float) -> float:
	var c := clampf(x, 0.0, 1.0)
	var inv := 1.0 - c
	return 1.0 - inv * inv * inv

static func _ease_in_out_cubic(x: float) -> float:
	var c := clampf(x, 0.0, 1.0)
	if c < 0.5:
		return 4.0 * c * c * c
	var inv := -2.0 * c + 2.0
	return 1.0 - (inv * inv * inv) * 0.5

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
	fov = base_fov
	position = _base_pos
	rotation_degrees = Vector3(pitch_tilt_deg, 0.0, 0.0)

func step_camera(delta: float) -> void:
	var dt := maxf(delta, 0.0)

	# Quadratic trauma screen-shake + damped directional kick (shared across gameplay & cinematics).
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

	if _cinematic_active:
		if _cinematic_preview_locked:
			return
		_cinematic_elapsed += dt
		var norm_t := clampf(_cinematic_elapsed / maxf(_cinematic_duration, 0.01), 0.0, 1.0)
		var pose := _apply_cinematic_sample(norm_t)
		var cam_roll := float(pose.get("roll_deg", 0.0)) + shake_roll
		var cam_pos: Vector3 = pose["position"]
		var cam_look: Vector3 = pose["look_at"]
		var dir := cam_look - cam_pos
		if dir.length_squared() > 0.0001:
			var basis_look := Basis.looking_at(dir.normalized(), Vector3.UP)
			basis = basis_look.rotated(basis_look.z, deg_to_rad(cam_roll))
		h_offset = shake_x + _directional_kick.x
		v_offset = shake_y + _directional_kick.y

		if _cinematic_elapsed >= _cinematic_duration:
			var finished_seq := _cinematic_sequence
			_cinematic_active = false
			_cinematic_sequence = ""
			_cinematic_phase = "gameplay"
			_cinematic_super_level = 0
			_cinematic_is_critical = false
			_base_pos = compute_target_position()
			fov = base_fov
			position = _base_pos
			rotation_degrees = Vector3(pitch_tilt_deg, 0.0, shake_roll)
			cinematic_finished.emit(finished_seq)
		return

	var target := compute_target_position()

	var tx := 1.0 - exp(-pan_smoothing * dt)
	var ty := 1.0 - exp(-vertical_smoothing * dt)
	var tz := 1.0 - exp(-zoom_smoothing * dt)

	_base_pos.x = lerpf(_base_pos.x, target.x, tx)
	_base_pos.y = lerpf(_base_pos.y, target.y, ty)
	_base_pos.z = lerpf(_base_pos.z, target.z, tz)

	fov = lerpf(fov, base_fov, 1.0 - exp(-12.0 * dt))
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
