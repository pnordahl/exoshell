extends PenanceStageArena
class_name PenanceStageTitheFoundry

## WS4 Phase 2 L2 Stage: The Tithe Foundry (`stage_id = "tithe_foundry"`).
## Heavy industrial platform suspended above molten slag crucibles under acid rain.
## Round-state storytelling:
## - Round 1: Debtor cages hoisted above crucibles under cold sodium-amber floodlights.
## - Round 2: Foundry chutes open pouring molten slag runoff; perimeter steam vents erupt.
## - Final Round: Emergency sirens flash crimson; overhead Debt Ledger hologram displays
##   catastrophic default alert bars.

@onready var round1_cages: Node3D = get_node_or_null("StageGeometry/Round1Cages")
@onready var round2_hazards: Node3D = get_node_or_null("StageGeometry/Round2Hazards")
@onready var final_round_alerts: Node3D = get_node_or_null("StageGeometry/FinalRoundAlerts")
@onready var ledger_standby: Node3D = get_node_or_null("StageGeometry/DebtLedgerFrame/LedgerStandbyBars")
@onready var ledger_alert: Node3D = get_node_or_null("StageGeometry/FinalRoundAlerts/LedgerAlertBars")
@onready var siren_left: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/EmergencySirenLeft")
@onready var siren_right: OmniLight3D = get_node_or_null("StageGeometry/FinalRoundAlerts/EmergencySirenRight")
@onready var molten_pit_light: OmniLight3D = get_node_or_null("StageGeometry/MoltenPitLight")
@onready var left_damage_fx: Node3D = get_node_or_null("StageGeometry/LeftWallDamageSparks")
@onready var right_damage_fx: Node3D = get_node_or_null("StageGeometry/RightWallDamageSparks")

var _cage_base_y: Array[float] = []
var _steam_nodes: Array[Node3D] = []
var _effective_round: int = 1

func _ready() -> void:
	stage_id = "tithe_foundry"
	stage_display_name = "The Tithe Foundry"
	if round1_cages != null:
		for child in round1_cages.get_children():
			if child is Node3D:
				_cage_base_y.append(child.position.y)
	if round2_hazards != null:
		for child in round2_hazards.get_children():
			if child is Node3D and child.name.begins_with("SteamVent"):
				_steam_nodes.append(child)
	super._ready()

func _apply_stage_round_state(round_num: int, final_round: bool) -> void:
	_effective_round = 3 if final_round else clampi(round_num, 1, 3)

	if round1_cages != null:
		round1_cages.visible = true

	if round2_hazards != null:
		round2_hazards.visible = _effective_round >= 2

	if final_round_alerts != null:
		final_round_alerts.visible = _effective_round >= 3

	if ledger_standby != null:
		ledger_standby.visible = _effective_round < 3

	if ledger_alert != null:
		ledger_alert.visible = _effective_round >= 3

	if molten_pit_light != null:
		match _effective_round:
			1:
				molten_pit_light.light_color = Color(0.95, 0.50, 0.14, 1.0)
				molten_pit_light.light_energy = 1.6
			2:
				molten_pit_light.light_color = Color(1.0, 0.44, 0.10, 1.0)
				molten_pit_light.light_energy = 2.6
			_:
				molten_pit_light.light_color = Color(1.0, 0.24, 0.10, 1.0)
				molten_pit_light.light_energy = 3.2

	if siren_left != null:
		siren_left.light_energy = 2.8 if _effective_round >= 3 else 0.0
	if siren_right != null:
		siren_right.light_energy = 2.8 if _effective_round >= 3 else 0.0

	if left_damage_fx != null:
		left_damage_fx.visible = _left_wall_damaged
	if right_damage_fx != null:
		right_damage_fx.visible = _right_wall_damaged

func _step_stage_environment(_delta: float) -> void:
	# Gentle debtor cage hoist & sway in the midground crucible shaft.
	if round1_cages != null:
		var idx := 0
		for child in round1_cages.get_children():
			if child is Node3D and idx < _cage_base_y.size():
				var phase := float(idx) * 1.35
				var speed := 0.85 if _effective_round == 1 else 1.45
				child.position.y = _cage_base_y[idx] + sin(_stage_time * speed + phase) * 0.28
				child.rotation_degrees.z = sin(_stage_time * (speed * 0.7) + phase) * 3.5
				idx += 1

	# Perimeter steam vents erupt and pulse from Round 2 onward.
	if _effective_round >= 2:
		var vent_idx := 0
		for vent in _steam_nodes:
			var pulse := 0.75 + 0.45 * sin(_stage_time * (4.5 if _effective_round == 2 else 7.2) + float(vent_idx) * 1.1)
			vent.scale = Vector3(1.0, pulse * (1.0 if _effective_round == 2 else 1.35), 1.0)
			vent_idx += 1

	# Emergency crimson sirens pulse in Final Round.
	if _effective_round >= 3:
		var strobe_l := 1.2 + 2.4 * maxf(0.0, sin(_stage_time * 8.5))
		var strobe_r := 1.2 + 2.4 * maxf(0.0, sin(_stage_time * 8.5 + PI))
		if siren_left != null:
			siren_left.light_energy = strobe_l
		if siren_right != null:
			siren_right.light_energy = strobe_r

func _apply_wall_bounce_visual(side: int) -> void:
	if side < 0 and left_damage_fx != null:
		left_damage_fx.visible = true
	elif side > 0 and right_damage_fx != null:
		right_damage_fx.visible = true
