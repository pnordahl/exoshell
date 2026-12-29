extends ExoshellStageArena
class_name ExoshellStageDeck09Rainfall

## WS4 Phase 3A Look-Dev Stage: DECK 09 // RAINFALL (`stage_id = "deck_09_rainfall"`).
## Flagship open-air Spire-Nine rooftop proving deck:
## - Wet steel mesh grating (#0E1116, metallic 0.75, puddle roughness 0.12-0.22) with
##   Forward+ SSR reflections and animated raindrop ripple normal perturbation.
## - Dark brutalist megastructures in atmospheric fog (#0A0B0D to #1C2128), 3 hovering
##   geometric matte-white surveillance drones (#F2F2F0) sweeping volumetric searchlights,
##   and 2 distant translucent Swiss-grid holographic telemetry monoliths.
##
## Round-state escalation hooks (docs/01-gdd.md §6):
## - Round 1: Steady vertical rain + slow drone searchlight sweeps + nominal telemetry waveforms.
## - Round 2: Perimeter white nitrogen coolant vent plumes (`GPUParticles3D`) + faster waveforms.
## - Final Round: Signal-orange (#FF3B00) / crimson perimeter hazard strobes + searchlights
##   locked onto combat center + redline monolith alert state.

@onready var stage_floor: MeshInstance3D = get_node_or_null("StageGeometry/StageFloor")
@onready var surveillance_drones: Node3D = get_node_or_null("StageGeometry/SurveillanceDrones")
@onready var rain_curtain: Node3D = get_node_or_null("StageGeometry/RainCurtain")
@onready var rain_particles: GPUParticles3D = get_node_or_null("StageGeometry/RainCurtain/RainParticles")
@onready var round2_coolant_plumes: Node3D = get_node_or_null("StageGeometry/Round2CoolantPlumes")
@onready var final_round_alerts: Node3D = get_node_or_null("StageGeometry/FinalRoundAlerts")
@onready var monolith_left_panel: MeshInstance3D = get_node_or_null("StageGeometry/TelemetryMonolithLeft/HoloPanelLeft")
@onready var monolith_right_panel: MeshInstance3D = get_node_or_null("StageGeometry/TelemetryMonolithRight/HoloPanelRight")
@onready var strobe_left: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/LockdownStrobeLeft")
@onready var strobe_right: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/LockdownStrobeRight")
@onready var subdeck_telemetry_light: OmniLight3D = get_node_or_null("StageGeometry/SubdeckTelemetryLight")
@onready var left_damage_fx: Node3D = get_node_or_null("StageGeometry/LeftWallDamageSparks")
@onready var right_damage_fx: Node3D = get_node_or_null("StageGeometry/RightWallDamageSparks")

var _drone_nodes: Array[Node3D] = []
var _drone_base_pos: Array[Vector3] = []
var _drone_cone_mats: Array[StandardMaterial3D] = []
var _plume_nodes: Array[Node3D] = []
var _plume_particles: Array[GPUParticles3D] = []
var _rain_sheets: Array[Node3D] = []
var _effective_round: int = 1

func _ready() -> void:
	stage_id = "deck_09_rainfall"
	stage_display_name = "DECK 09 // RAINFALL"
	stage_surface_wetness = 0.85

	if surveillance_drones != null:
		for child in surveillance_drones.get_children():
			if child is Node3D:
				_drone_nodes.append(child)
				_drone_base_pos.append(child.position)
				var cone := child.get_node_or_null("SearchlightPivot/SearchlightCone")
				if cone is MeshInstance3D:
					var base_mat: Material = (cone as MeshInstance3D).get_surface_override_material(0)
					if base_mat is StandardMaterial3D:
						var dup := base_mat.duplicate() as StandardMaterial3D
						(cone as MeshInstance3D).set_surface_override_material(0, dup)
						_drone_cone_mats.append(dup)

	if round2_coolant_plumes != null:
		for child in round2_coolant_plumes.get_children():
			if child is GPUParticles3D:
				_plume_particles.append(child)
			elif child is Node3D and child.name.begins_with("NitrogenPlume"):
				_plume_nodes.append(child)

	if rain_curtain != null:
		for child in rain_curtain.get_children():
			if child is MeshInstance3D:
				_rain_sheets.append(child)

	# Ensure unique shader material instances for independent monolith telemetry parameters
	var holo_panels: Array[MeshInstance3D] = [monolith_left_panel, monolith_right_panel]
	for panel in holo_panels:
		if panel != null:
			var m: Material = panel.get_surface_override_material(0)
			if m is ShaderMaterial:
				panel.set_surface_override_material(0, m.duplicate())

	if stage_floor != null:
		var fm: Material = stage_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			stage_floor.set_surface_override_material(0, fm.duplicate())

	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if surveillance_drones != null:
		surveillance_drones.visible = true

	if rain_particles != null:
		rain_particles.emitting = true

	var plumes_active := _effective_round >= 2
	if round2_coolant_plumes != null:
		round2_coolant_plumes.visible = plumes_active
	for emitter in _plume_particles:
		emitter.emitting = plumes_active

	if final_round_alerts != null:
		final_round_alerts.visible = _effective_round >= 3

	# Update Swiss-grid holographic telemetry monolith shaders for Round 1 / 2 / Final Round
	var wave_speed := 1.0 if _effective_round == 1 else (2.4 if _effective_round == 2 else 3.6)
	var alert_amt := 1.0 if _effective_round >= 3 else 0.0
	var holo_panels: Array[MeshInstance3D] = [monolith_left_panel, monolith_right_panel]
	for panel in holo_panels:
		if panel != null:
			var sm: Material = panel.get_surface_override_material(0)
			if sm is ShaderMaterial:
				(sm as ShaderMaterial).set_shader_parameter("waveform_speed", wave_speed)
				(sm as ShaderMaterial).set_shader_parameter("alert_mode", alert_amt)

	# Update wet steel grating subdeck glow & searchlight cone tint
	var glow_col := Color(0.0, 0.78, 0.92, 1.0)
	var glow_str := 0.24
	if _effective_round == 2:
		glow_col = Color(0.16, 0.92, 1.0, 1.0)
		glow_str = 0.34
	elif _effective_round >= 3:
		glow_col = Color(1.0, 0.23, 0.0, 1.0)
		glow_str = 0.48

	if stage_floor != null:
		var fm: Material = stage_floor.get_surface_override_material(0)
		if fm is ShaderMaterial:
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_color", glow_col)
			(fm as ShaderMaterial).set_shader_parameter("subdeck_glow_strength", glow_str)

	for cone_mat in _drone_cone_mats:
		if _effective_round >= 3:
			cone_mat.albedo_color = Color(1.0, 0.32, 0.10, 0.12)
		else:
			cone_mat.albedo_color = Color(0.55, 0.82, 0.96, 0.065)

	if subdeck_telemetry_light != null:
		match _effective_round:
			1:
				subdeck_telemetry_light.light_color = Color(0.0, 0.84, 0.96, 1.0)
				subdeck_telemetry_light.light_energy = 1.45
			2:
				subdeck_telemetry_light.light_color = Color(0.12, 0.94, 1.0, 1.0)
				subdeck_telemetry_light.light_energy = 2.15
			_:
				subdeck_telemetry_light.light_color = Color(1.0, 0.23, 0.0, 1.0)
				subdeck_telemetry_light.light_energy = 3.1

	if strobe_left != null:
		strobe_left.light_energy = 3.4 if _effective_round >= 3 else 0.0
	if strobe_right != null:
		strobe_right.light_energy = 3.4 if _effective_round >= 3 else 0.0

	if left_damage_fx != null:
		left_damage_fx.visible = _left_wall_damaged
	if right_damage_fx != null:
		right_damage_fx.visible = _right_wall_damaged

	# Immediately snap drone searchlight lock pose on state transition (for deterministic QA frames)
	_update_drones_pose()

func _update_drones_pose() -> void:
	for idx in range(_drone_nodes.size()):
		var drone := _drone_nodes[idx]
		var base_p := _drone_base_pos[idx]
		var phase := float(idx) * 1.45
		var speed := 0.85 if _effective_round == 1 else (1.35 if _effective_round == 2 else 1.75)
		drone.position.y = base_p.y + sin(_stage_time * speed + phase) * 0.20
		drone.position.x = base_p.x + cos(_stage_time * (speed * 0.55) + phase) * 0.32

		var pivot := drone.get_node_or_null("SearchlightPivot")
		if pivot is Node3D:
			if _effective_round >= 3:
				# Final Round: searchlights lock directly onto combat center (0, 1.0, 0)
				var to_center := Vector3(0.0, 1.0, 0.0) - drone.position
				var target_z_deg := clampf(rad_to_deg(atan2(to_center.x, maxf(1.0, -to_center.y))) * 0.35, -18.0, 18.0)
				(pivot as Node3D).rotation_degrees = Vector3(0.0, 0.0, target_z_deg)
			else:
				# Round 1 & 2: steady volumetric searchlight sweep
				var sweep_amp := 9.0 if _effective_round == 1 else 13.5
				(pivot as Node3D).rotation_degrees = Vector3(0.0, 0.0, sin(_stage_time * (speed * 0.75) + phase) * sweep_amp)

func _step_stage_environment(delta: float) -> void:
	_update_drones_pose()

	# Steady vertical rain streaks scrolling rapidly behind combat plane
	for i in range(_rain_sheets.size()):
		var sheet := _rain_sheets[i]
		sheet.position.y -= (15.5 + float(i) * 2.2) * delta
		if sheet.position.y < -2.5:
			sheet.position.y += 10.5

	# Pressurized white nitrogen coolant plumes pulse along hazard perimeter in Round 2+
	if _effective_round >= 2:
		var plume_idx := 0
		for plume in _plume_nodes:
			var pulse := 0.82 + 0.36 * sin(_stage_time * (4.8 if _effective_round == 2 else 7.4) + float(plume_idx) * 1.1)
			plume.scale = Vector3(1.0, pulse * (1.0 if _effective_round == 2 else 1.25), 1.0)
			plume_idx += 1

	# Emergency signal-orange (#FF3B00) / crimson lockdown strobes in Final Round
	if _effective_round >= 3:
		var strobe_l := 1.6 + 2.8 * maxf(0.0, sin(_stage_time * 8.8))
		var strobe_r := 1.6 + 2.8 * maxf(0.0, sin(_stage_time * 8.8 + PI))
		if strobe_left != null:
			strobe_left.light_energy = strobe_l
		if strobe_right != null:
			strobe_right.light_energy = strobe_r

func _apply_wall_bounce_visual(side: int) -> void:
	if side < 0 and left_damage_fx != null:
		left_damage_fx.visible = true
	elif side > 0 and right_damage_fx != null:
		right_damage_fx.visible = true
