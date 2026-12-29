extends ExoshellStageArena
class_name ExoshellStageDeck09Rainfall

## WS4 L2 Stage: DECK 09 // RAINFALL (`stage_id = "deck_09_rainfall"`).
## Flagship open-air Spire-Nine rooftop steel-mesh proving deck under torrential rain,
## hovering matte-white geometric surveillance drones, volumetric searchlights, and
## massive distant Swiss-grid holographic industrial telemetry monoliths.
##
## Round-state environmental storytelling (docs/01-gdd.md §6):
## - Round 1: Torrential downpour; surveillance drones sweep searchlights over wet steel
##   grating while distant telemetry monoliths log live combat metrics.
## - Round 2: Sub-deck coolant arrays purge high-pressure white nitrogen plumes along the
##   hazard perimeter; holographic telemetry waveforms intensify across megastructures.
## - Final Round: Emergency perimeter strobes flash signal-orange/crimson; drone searchlights
##   lock onto the combat plane as background telemetry monoliths switch to redline warning states.

@onready var surveillance_drones: Node3D = get_node_or_null("StageGeometry/SurveillanceDrones")
@onready var rain_curtain: Node3D = get_node_or_null("StageGeometry/RainCurtain")
@onready var round2_coolant_plumes: Node3D = get_node_or_null("StageGeometry/Round2CoolantPlumes")
@onready var final_round_alerts: Node3D = get_node_or_null("StageGeometry/FinalRoundAlerts")
@onready var telemetry_standby: Node3D = get_node_or_null("StageGeometry/TelemetryMonolith/TelemetryStandbyBars")
@onready var telemetry_alert: Node3D = get_node_or_null("StageGeometry/FinalRoundAlerts/TelemetryAlertBars")
@onready var strobe_left: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/LockdownStrobeLeft")
@onready var strobe_right: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/LockdownStrobeRight")
@onready var subdeck_telemetry_light: OmniLight3D = get_node_or_null("StageGeometry/SubdeckTelemetryLight")
@onready var left_damage_fx: Node3D = get_node_or_null("StageGeometry/LeftWallDamageSparks")
@onready var right_damage_fx: Node3D = get_node_or_null("StageGeometry/RightWallDamageSparks")

var _drone_base_pos: Array[Vector3] = []
var _plume_nodes: Array[Node3D] = []
var _rain_sheets: Array[Node3D] = []
var _effective_round: int = 1

func _ready() -> void:
	stage_id = "deck_09_rainfall"
	stage_display_name = "DECK 09 // RAINFALL"
	stage_surface_wetness = 0.82
	if surveillance_drones != null:
		for child in surveillance_drones.get_children():
			if child is Node3D:
				_drone_base_pos.append(child.position)
	if round2_coolant_plumes != null:
		for child in round2_coolant_plumes.get_children():
			if child is Node3D and child.name.begins_with("NitrogenPlume"):
				_plume_nodes.append(child)
	if rain_curtain != null:
		for child in rain_curtain.get_children():
			if child is Node3D:
				_rain_sheets.append(child)
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if surveillance_drones != null:
		surveillance_drones.visible = true

	if round2_coolant_plumes != null:
		round2_coolant_plumes.visible = _effective_round >= 2

	if final_round_alerts != null:
		final_round_alerts.visible = _effective_round >= 3

	if telemetry_standby != null:
		telemetry_standby.visible = _effective_round < 3

	if telemetry_alert != null:
		telemetry_alert.visible = _effective_round >= 3

	if subdeck_telemetry_light != null:
		match _effective_round:
			1:
				subdeck_telemetry_light.light_color = Color(0.0, 0.84, 0.96, 1.0)
				subdeck_telemetry_light.light_energy = 1.4
			2:
				subdeck_telemetry_light.light_color = Color(0.10, 0.92, 1.0, 1.0)
				subdeck_telemetry_light.light_energy = 2.1
			_:
				subdeck_telemetry_light.light_color = Color(1.0, 0.23, 0.04, 1.0)
				subdeck_telemetry_light.light_energy = 2.8

	if strobe_left != null:
		strobe_left.light_energy = 2.6 if _effective_round >= 3 else 0.0
	if strobe_right != null:
		strobe_right.light_energy = 2.6 if _effective_round >= 3 else 0.0

	if left_damage_fx != null:
		left_damage_fx.visible = _left_wall_damaged
	if right_damage_fx != null:
		right_damage_fx.visible = _right_wall_damaged

func _step_stage_environment(delta: float) -> void:
	# Surveillance drones hover & sweep volumetric searchlights over the wet deck.
	if surveillance_drones != null:
		var idx := 0
		for child in surveillance_drones.get_children():
			if child is Node3D and idx < _drone_base_pos.size():
				var phase := float(idx) * 1.45
				var speed := 0.95 if _effective_round == 1 else (1.35 if _effective_round == 2 else 1.85)
				var base_p := _drone_base_pos[idx]
				child.position.y = base_p.y + sin(_stage_time * speed + phase) * 0.22
				child.position.x = base_p.x + cos(_stage_time * (speed * 0.6) + phase) * 0.35
				var lock_sweep := 0.0 if _effective_round >= 3 else sin(_stage_time * (speed * 0.8) + phase) * 8.0
				child.rotation_degrees.z = lock_sweep
				idx += 1

	# Torrential vertical rain streaks scrolling rapidly down behind the combat plane.
	for i in range(_rain_sheets.size()):
		var sheet := _rain_sheets[i]
		sheet.position.y -= (14.0 + float(i) * 2.2) * delta
		if sheet.position.y < -2.5:
			sheet.position.y += 10.5

	# Pressurized white nitrogen coolant plumes pulse along hazard perimeter in Round 2+.
	if _effective_round >= 2:
		var plume_idx := 0
		for plume in _plume_nodes:
			var pulse := 0.78 + 0.42 * sin(_stage_time * (4.8 if _effective_round == 2 else 7.4) + float(plume_idx) * 1.1)
			plume.scale = Vector3(1.0, pulse * (1.0 if _effective_round == 2 else 1.3), 1.0)
			plume_idx += 1

	# Emergency signal-orange / crimson lockdown strobes in Final Round.
	if _effective_round >= 3:
		var strobe_l := 1.1 + 2.3 * maxf(0.0, sin(_stage_time * 8.5))
		var strobe_r := 1.1 + 2.3 * maxf(0.0, sin(_stage_time * 8.5 + PI))
		if strobe_left != null:
			strobe_left.light_energy = strobe_l
		if strobe_right != null:
			strobe_right.light_energy = strobe_r

func _apply_wall_bounce_visual(side: int) -> void:
	if side < 0 and left_damage_fx != null:
		left_damage_fx.visible = true
	elif side > 0 and right_damage_fx != null:
		right_damage_fx.visible = true
