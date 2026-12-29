extends Control

## WS6 Phase 0 Diegetic HUD & Training Frame Meter Shell.
## Consumes `contracts/mocks/sample_frame_snapshot.json` directly and enforces
## 100% gamepad focus navigation (Day-1 Console Readiness Rule).

const MOCK_REL_PATH := "../../contracts/mocks/sample_frame_snapshot.json"

@onready var p1_name: Label = $TopBar/P1Panel/P1Name
@onready var p1_hp: ProgressBar = $TopBar/P1Panel/P1HealthBar
@onready var p1_oc: ProgressBar = $TopBar/P1Panel/P1OverclockBar
@onready var p1_penance: ProgressBar = $TopBar/P1Panel/P1PenanceBar

@onready var p2_name: Label = $TopBar/P2Panel/P2Name
@onready var p2_hp: ProgressBar = $TopBar/P2Panel/P2HealthBar
@onready var p2_oc: ProgressBar = $TopBar/P2Panel/P2OverclockBar
@onready var p2_penance: ProgressBar = $TopBar/P2Panel/P2PenanceBar

@onready var timer_label: Label = $TopBar/RoundTimerLabel
@onready var frame_adv_label: Label = $TrainingFrameMeter/MeterVBox/FrameAdvantageLabel
@onready var resume_button: Button = $TrainingFrameMeter/MeterVBox/GamepadMenuBar/ResumeButton

func _ready() -> void:
	# Mandatory Day-1 console gamepad initial focus (no pointer simulation).
	resume_button.grab_focus()
	load_mock_snapshot()

func _resolve_mock_path() -> String:
	return ProjectSettings.globalize_path("res://").path_join(MOCK_REL_PATH).simplify_path()

func load_mock_snapshot() -> void:
	var mock_path := _resolve_mock_path()
	if not FileAccess.file_exists(mock_path):
		push_warning("Mock FrameSnapshot not found: %s" % mock_path)
		return
	var raw := FileAccess.get_file_as_string(mock_path)
	var parsed: Variant = JSON.parse_string(raw)
	if parsed is Dictionary:
		apply_snapshot(parsed)

func apply_snapshot(snapshot: Dictionary) -> void:
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	var f1: Dictionary = fighters[0]
	var f2: Dictionary = fighters[1]

	p1_name.text = str(f1.get("fighter_slug", "P1")).to_upper()
	p1_hp.max_value = float(f1.get("max_hp", 10000))
	p1_hp.value = float(f1.get("hp", 10000))
	p1_oc.max_value = 6000.0
	p1_oc.value = float(f1.get("overclock_millicells", 6000))
	p1_penance.max_value = 3000.0
	p1_penance.value = float(f1.get("penance_millistocks", 0))

	p2_name.text = str(f2.get("fighter_slug", "P2")).to_upper()
	p2_hp.max_value = float(f2.get("max_hp", 10000))
	p2_hp.value = float(f2.get("hp", 10000))
	p2_oc.max_value = 6000.0
	p2_oc.value = float(f2.get("overclock_millicells", 6000))
	p2_penance.max_value = 3000.0
	p2_penance.value = float(f2.get("penance_millistocks", 0))

	var timer_sec := int(snapshot.get("round_timer_frames", 5940)) / 60
	timer_label.text = "%02d" % timer_sec

	var adv1 := int(f1.get("frame_advantage", 0))
	var adv2 := int(f2.get("frame_advantage", 0))
	var tick := int(snapshot.get("frame_number", 0))
	frame_adv_label.text = "FRAME METER | P1 ADV: %+df | P2 ADV: %+df | TICK: %d" % [adv1, adv2, tick]
