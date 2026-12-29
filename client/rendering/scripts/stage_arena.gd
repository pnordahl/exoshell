extends ExoshellGreyboxArena
class_name ExoshellStageArena

## WS4 Phase 2 Base L2 Stage Controller.
## Extends `ExoshellGreyboxArena` with:
## - `AssetManifest` stage metadata resolution (`stage:<stage_id>`, `L0_GREYBOX` fallback).
## - Dynamic round-state environmental storytelling hooks (Round 1 / Round 2 / Final Round).
## - Wall-bounce environmental destruction hooks (left/right corner boundaries).
## - Dedicated foreground fighter separation lighting rig (`>= 3:1` silhouette contrast).
## - L3 Flatline cinematic camera & stage super-freeze lighting choreography.
## - Deterministic QA showcase placement & projected fighter viewport rects.

signal round_state_changed(round_number: int, is_final_round: bool, state_name: String)
signal wall_bounce_triggered(side: int)
signal flatline_visual_triggered(attacker_slot: int, is_critical_flatline: bool)

@export var stage_id: String = "deck_09_rainfall"
@export var stage_display_name: String = "DECK 09 // RAINFALL"
@export var current_round_state: int = 1
@export var is_final_round: bool = false

var resolved_stage_manifest: Dictionary = {}
var _stage_time: float = 0.0
var _round_state_name: String = "round_1"
var _super_dim_factor: float = 0.0
var _base_ambient_energy: float = 0.45
var _base_key_energy: float = 1.65
var _left_wall_damaged: bool = false
var _right_wall_damaged: bool = false
var _last_snapshot_round: int = 1

@onready var world_env: WorldEnvironment = get_node_or_null("WorldEnvironment")
@onready var fighter_key_light: OmniLight3D = get_node_or_null("FighterSilhouetteLight")

func _ready() -> void:
	show_debug_boxes_on_start = false
	super._ready()
	resolved_stage_manifest = asset_manifest.resolve("stage:%s" % stage_id)
	if world_env != null and world_env.environment != null:
		_base_ambient_energy = world_env.environment.ambient_light_energy
	if has_node("KeyLight"):
		var key_node := get_node("KeyLight")
		if key_node is Light3D:
			_base_key_energy = key_node.light_energy

	if combat_camera != null:
		if not combat_camera.cinematic_started.is_connected(_on_camera_cinematic_started):
			combat_camera.cinematic_started.connect(_on_camera_cinematic_started)
		if not combat_camera.cinematic_finished.is_connected(_on_camera_cinematic_finished):
			combat_camera.cinematic_finished.connect(_on_camera_cinematic_finished)

	set_round_state(current_round_state, is_final_round)

func _process(delta: float) -> void:
	super._process(delta)
	_stage_time += delta
	_update_fighter_separation_light()
	_step_super_dim(delta)
	_step_stage_environment(delta)

func apply_snapshot(snapshot: Dictionary) -> void:
	super.apply_snapshot(snapshot)
	var snap_round := maxi(1, int(snapshot.get("round_number", 1)))
	if snap_round != _last_snapshot_round:
		_last_snapshot_round = snap_round
		set_round_state(snap_round, snap_round >= 3)

## Toggle debug hitbox/hurtbox/pushbox overlay cleanly (for QA captures or training mode).
func set_debug_boxes_enabled(enabled: bool) -> void:
	show_debug_boxes_on_start = enabled
	if debug_overlay != null:
		debug_overlay.set_overlay_enabled(enabled)

## Transition stage environmental storytelling across Round 1, Round 2, and Final Round.
func set_round_state(round_number: int, final_round: bool = false) -> void:
	var clamped_round := clampi(round_number, 1, 3)
	current_round_state = clamped_round
	is_final_round = final_round or clamped_round >= 3
	var effective_round := 3 if is_final_round else clamped_round
	var manifest_states: Dictionary = resolved_stage_manifest.get("round_states", {})
	_round_state_name = str(manifest_states.get(str(effective_round), "round_%d" % effective_round))
	_apply_stage_round_state(effective_round, is_final_round)
	round_state_changed.emit(effective_round, is_final_round, _round_state_name)

## Inspect active stage & round-state metadata.
func get_round_state_info() -> Dictionary:
	return {
		"stage_id": stage_id,
		"stage_display_name": stage_display_name,
		"round_number": 3 if is_final_round else current_round_state,
		"is_final_round": is_final_round,
		"state_name": _round_state_name,
		"left_wall_damaged": _left_wall_damaged,
		"right_wall_damaged": _right_wall_damaged,
		"resolved_tier": str(resolved_stage_manifest.get("resolved_tier", "L2_3D_BLOCKOUT")),
		"silhouette_contrast_min_ratio": float(resolved_stage_manifest.get("silhouette_contrast_min_ratio", 3.0)),
	}

## Trigger corner wall-bounce destruction storytelling (`side < 0` left wall, `side > 0` right wall).
func trigger_wall_bounce_damage(side: int) -> void:
	var norm_side := -1 if side < 0 else 1
	if norm_side < 0:
		_left_wall_damaged = true
	else:
		_right_wall_damaged = true
	_apply_wall_bounce_visual(norm_side)
	wall_bounce_triggered.emit(norm_side)

## Deterministically place fighters on stage and snap camera for visual QA / showcase captures.
func set_fighter_showcase_pose(
	p1_world: Vector2,
	p2_world: Vector2,
	p1_id: int = 1,
	p2_id: int = 3
) -> void:
	auto_step_simulation = false
	p1_fighter_id = p1_id
	p2_fighter_id = p2_id
	var p1_slug := AssetManifestScript.slug_for_fighter_id(p1_id)
	var p2_slug := AssetManifestScript.slug_for_fighter_id(p2_id)
	var showcase_snap := {
		"contract_version": 1,
		"frame_number": 1,
		"round_number": 3 if is_final_round else current_round_state,
		"round_timer_frames": 5940,
		"fighters": [
			{
				"fighter_id": p1_id,
				"fighter_slug": p1_slug,
				"position_world": p1_world,
				"facing": "FacingRight" if p1_world.x <= p2_world.x else "FacingLeft",
				"facing_sign": 1 if p1_world.x <= p2_world.x else -1,
				"action_id": 0,
				"action_frame": 0,
				"hitstop_remaining": 0,
				"in_meltdown": 0,
				"in_system_lockout": false,
				"hp": 10000,
				"max_hp": 10000,
				"overclock_millicells": 6000,
				"override_millistocks": 3000,
			},
			{
				"fighter_id": p2_id,
				"fighter_slug": p2_slug,
				"position_world": p2_world,
				"facing": "FacingLeft" if p1_world.x <= p2_world.x else "FacingRight",
				"facing_sign": -1 if p1_world.x <= p2_world.x else 1,
				"action_id": 0,
				"action_frame": 0,
				"hitstop_remaining": 0,
				"in_meltdown": 0,
				"in_system_lockout": false,
				"hp": 11500,
				"max_hp": 11500,
				"overclock_millicells": 6000,
				"override_millistocks": 3000,
			},
		],
		"vfx_events": [],
		"sfx_events": [],
		"camera_impulses": [],
	}
	_rebuild_fighter_rigs_from_snapshot(showcase_snap)
	apply_snapshot(showcase_snap)
	if combat_camera != null:
		combat_camera.cancel_cinematic()
	_update_fighter_separation_light()

## Project both foreground fighter silhouettes into viewport pixel rectangles for QA analysis.
func get_fighter_screen_rects() -> Array[Rect2]:
	var rects: Array[Rect2] = []
	if combat_camera == null:
		return rects
	var roots: Array[Node3D] = [fighter_p1_root, fighter_p2_root]
	for idx in range(roots.size()):
		var root_node := roots[idx]
		if root_node == null:
			continue
		var vis: Dictionary = _fighter_visuals[idx] if idx < _fighter_visuals.size() else {}
		var h := float(vis.get("height", 1.85))
		var r := float(vis.get("radius", 0.38))
		var base := root_node.global_position
		var corners: Array[Vector3] = [
			base + Vector3(-r * 1.15, 0.02, -r),
			base + Vector3(r * 1.15, 0.02, r),
			base + Vector3(-r * 1.15, h, -r),
			base + Vector3(r * 1.15, h, r),
			base + Vector3(-r * 1.15, h * 0.5, r),
			base + Vector3(r * 1.15, h * 0.5, -r),
		]
		var min_p := Vector2(INF, INF)
		var max_p := Vector2(-INF, -INF)
		for corner in corners:
			var projected := combat_camera.unproject_position(corner)
			min_p.x = minf(min_p.x, projected.x)
			min_p.y = minf(min_p.y, projected.y)
			max_p.x = maxf(max_p.x, projected.x)
			max_p.y = maxf(max_p.y, projected.y)
		if min_p.x < max_p.x and min_p.y < max_p.y:
			rects.append(Rect2(min_p, max_p - min_p))
	return rects

## Trigger the full timed L3 Flatline cinematic camera & stage super-freeze lighting cue.
func trigger_flatline_camera(attacker_slot: int = 0, is_critical_flatline: bool = false) -> void:
	if combat_camera == null:
		return
	var slot := clampi(attacker_slot, 0, 1)
	var p1_pos := Vector2(fighter_p1_root.position.x, fighter_p1_root.position.y) if fighter_p1_root != null else Vector2(-2.0, 0.0)
	var p2_pos := Vector2(fighter_p2_root.position.x, fighter_p2_root.position.y) if fighter_p2_root != null else Vector2(2.0, 0.0)
	var att_pos := p1_pos if slot == 0 else p2_pos
	var def_pos := p2_pos if slot == 0 else p1_pos
	var f_sign := 1.0 if att_pos.x <= def_pos.x else -1.0
	combat_camera.trigger_flatline(slot, att_pos, def_pos, f_sign, is_critical_flatline)
	flatline_visual_triggered.emit(slot, is_critical_flatline)

## Deterministically snap L3 Flatline camera & stage lighting to `normalized_t in [0.0, 1.0]`.
func set_flatline_preview(
	normalized_t: float,
	attacker_slot: int = 0,
	is_critical_flatline: bool = false
) -> Dictionary:
	if combat_camera == null:
		return {}
	var slot := clampi(attacker_slot, 0, 1)
	var p1_pos := Vector2(fighter_p1_root.position.x, fighter_p1_root.position.y) if fighter_p1_root != null else Vector2(-2.0, 0.0)
	var p2_pos := Vector2(fighter_p2_root.position.x, fighter_p2_root.position.y) if fighter_p2_root != null else Vector2(2.0, 0.0)
	var att_pos := p1_pos if slot == 0 else p2_pos
	var def_pos := p2_pos if slot == 0 else p1_pos
	var f_sign := 1.0 if att_pos.x <= def_pos.x else -1.0
	var pose := combat_camera.set_cinematic_preview_t(normalized_t, slot, att_pos, def_pos, f_sign, is_critical_flatline)
	_super_dim_factor = 1.0 if normalized_t < 0.85 else (1.0 - (normalized_t - 0.85) / 0.15)
	_apply_super_dim_lighting()
	_update_fighter_separation_light()
	return pose

func _update_fighter_separation_light() -> void:
	if fighter_key_light == null or fighter_p1_root == null or fighter_p2_root == null:
		return
	if combat_camera != null and combat_camera.is_cinematic_active():
		var state := combat_camera.get_cinematic_state()
		var slot := clampi(int(state.get("attacker_slot", 0)), 0, 1)
		var att_root := fighter_p1_root if slot == 0 else fighter_p2_root
		var att_anchor := att_root.position + Vector3(0.0, 1.25, 0.0)
		var to_cam := combat_camera.position - att_anchor
		var dir_to_cam := to_cam.normalized() if to_cam.length_squared() > 0.001 else Vector3(0.0, 0.2, 1.0).normalized()
		var side := Vector3.UP.cross(dir_to_cam)
		if side.length_squared() > 0.001:
			side = side.normalized()
		else:
			side = Vector3.RIGHT
		fighter_key_light.position = att_anchor + dir_to_cam * 2.05 + Vector3(0.0, 0.55, 0.0) + side * 0.45
		return
	var mid_x := (fighter_p1_root.position.x + fighter_p2_root.position.x) * 0.5
	var max_y := maxf(fighter_p1_root.position.y, fighter_p2_root.position.y)
	fighter_key_light.position = Vector3(mid_x, 2.35 + max_y * 0.35, 2.25)

func _on_camera_cinematic_started(_sequence_name: String, _attacker_slot: int, _is_critical: bool) -> void:
	_super_dim_factor = 1.0
	_apply_super_dim_lighting()

func _on_camera_cinematic_finished(_sequence_name: String) -> void:
	_super_dim_factor = 0.0
	_apply_super_dim_lighting()

func _step_super_dim(delta: float) -> void:
	if combat_camera == null:
		return
	var target_dim := 1.0 if combat_camera.is_cinematic_active() else 0.0
	if absf(_super_dim_factor - target_dim) > 0.001:
		_super_dim_factor = lerpf(_super_dim_factor, target_dim, 1.0 - exp(-10.0 * delta))
		_apply_super_dim_lighting()

func _apply_super_dim_lighting() -> void:
	if world_env != null and world_env.environment != null:
		world_env.environment.ambient_light_energy = lerpf(_base_ambient_energy, _base_ambient_energy * 0.24, _super_dim_factor)
	if fighter_key_light != null:
		# Keep foreground fighter crisply separated without blowing out ceramic/obsidian albedo during L3 Flatline
		fighter_key_light.light_energy = lerpf(3.0, 2.75, _super_dim_factor)

# Virtual hooks overridden by concrete L2 stage scripts.
func _apply_stage_round_state(_round_num: int, _final_round: bool) -> void:
	pass

func _step_stage_environment(_delta: float) -> void:
	pass

func _apply_wall_bounce_visual(_side: int) -> void:
	pass
