class_name FrameMeterStrip
extends Control

## WS6 Phase 1 Training Mode Frame Meter Strip.
## Renders a 60-frame dual-row (P1 / P2) scrolling timeline strip color-coded by
## Startup, Active, Recovery, Hitstun, Blockstun, Invuln, Armor, and System Lockout.
## Strictly presentation-only; consumes immutable FrameSnapshot dictionaries.

enum FramePhase {
	NEUTRAL = 0,
	STARTUP = 1,
	ACTIVE = 2,
	RECOVERY = 3,
	HITSTUN = 4,
	BLOCKSTUN = 5,
	INVULN = 6,
	ARMOR = 7,
	LOCKOUT = 8,
}

const STRIP_SLOTS := 60
const LABEL_GUTTER_PX := 42.0
const ROW_GAP_PX := 6.0
const CELL_GAP_PX := 2.0

const ACTION_BLOCK_HIGH := 7
const ACTION_BLOCK_LOW := 8
const ACTION_HITSTUN := 9
const ACTION_KNOCKDOWN := 10
const ACTION_SURGE_DASH := 11
const ACTION_KINETIC_GUARD := 12
const ACTION_PERFECT_DEFLECT := 13
const ACTION_BREACH_IMPACT := 14
const ACTION_THROW_STARTUP := 15
const ACTION_SYSTEM_LOCKOUT := 16

const PHASE_COLORS := {
	FramePhase.NEUTRAL: Color(0.14, 0.16, 0.20, 0.90),
	FramePhase.STARTUP: Color(0.15, 0.78, 0.85, 1.0),
	FramePhase.ACTIVE: Color(0.90, 0.22, 0.21, 1.0),
	FramePhase.RECOVERY: Color(0.23, 0.48, 0.92, 1.0),
	FramePhase.HITSTUN: Color(0.96, 0.65, 0.14, 1.0),
	FramePhase.BLOCKSTUN: Color(0.85, 0.47, 0.15, 1.0),
	FramePhase.INVULN: Color(0.98, 0.90, 0.64, 1.0),
	FramePhase.ARMOR: Color(0.66, 0.35, 0.96, 1.0),
	FramePhase.LOCKOUT: Color(0.86, 0.08, 0.28, 1.0),
}

const PHASE_NAMES := {
	FramePhase.NEUTRAL: "NEUTRAL",
	FramePhase.STARTUP: "STARTUP",
	FramePhase.ACTIVE: "ACTIVE",
	FramePhase.RECOVERY: "RECOVERY",
	FramePhase.HITSTUN: "HITSTUN",
	FramePhase.BLOCKSTUN: "BLOCKSTUN",
	FramePhase.INVULN: "INVULN",
	FramePhase.ARMOR: "ARMOR",
	FramePhase.LOCKOUT: "LOCKOUT",
}

var _p1_timeline: PackedInt32Array = PackedInt32Array()
var _p2_timeline: PackedInt32Array = PackedInt32Array()
var _last_frame_number: int = -1
var _write_cursor: int = 0
var _filled_slots: int = 0

# Track whether each fighter has already entered active frames during their current action
# so post-active frames classify accurately as RECOVERY rather than STARTUP.
var _fighter_last_action_id: Array[int] = [-1, -1]
var _fighter_saw_active: Array[bool] = [false, false]

func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	focus_mode = Control.FOCUS_NONE
	_reset_buffers()

func _reset_buffers() -> void:
	_p1_timeline.resize(STRIP_SLOTS)
	_p2_timeline.resize(STRIP_SLOTS)
	for i in range(STRIP_SLOTS):
		_p1_timeline[i] = FramePhase.NEUTRAL
		_p2_timeline[i] = FramePhase.NEUTRAL
	_last_frame_number = -1
	_write_cursor = 0
	_filled_slots = 0
	_fighter_last_action_id = [-1, -1]
	_fighter_saw_active = [false, false]
	queue_redraw()

func clear_history() -> void:
	_reset_buffers()

func classify_fighter_phase(player_index: int, fighter: Dictionary) -> int:
	var idx := clampi(player_index, 0, 1)
	var explicit_phase := str(fighter.get("frame_phase", "")).to_lower()
	match explicit_phase:
		"neutral":
			return FramePhase.NEUTRAL
		"startup":
			return FramePhase.STARTUP
		"active":
			_fighter_saw_active[idx] = true
			return FramePhase.ACTIVE
		"recovery":
			return FramePhase.RECOVERY
		"hitstun":
			return FramePhase.HITSTUN
		"blockstun":
			return FramePhase.BLOCKSTUN
		"invuln":
			return FramePhase.INVULN
		"armor":
			return FramePhase.ARMOR
		"lockout":
			return FramePhase.LOCKOUT

	var action_id := int(fighter.get("action_id", 0))
	var action_frame := int(fighter.get("action_frame", 0))
	if action_id != _fighter_last_action_id[idx] or action_frame <= 1:
		_fighter_last_action_id[idx] = action_id
		_fighter_saw_active[idx] = false

	var active_hitboxes: Variant = fighter.get("active_hitboxes", [])
	var hitbox_count := int(fighter.get("active_hitbox_count", 0))
	if active_hitboxes is Array and active_hitboxes.size() > hitbox_count:
		hitbox_count = active_hitboxes.size()

	if action_id == ACTION_SYSTEM_LOCKOUT:
		return FramePhase.LOCKOUT
	if action_id == ACTION_PERFECT_DEFLECT:
		return FramePhase.INVULN
	if action_id == ACTION_HITSTUN or action_id == ACTION_KNOCKDOWN:
		return FramePhase.HITSTUN
	if action_id == ACTION_BLOCK_HIGH or action_id == ACTION_BLOCK_LOW:
		return FramePhase.BLOCKSTUN
	if hitbox_count > 0:
		_fighter_saw_active[idx] = true
		return FramePhase.ACTIVE
	if action_id == ACTION_KINETIC_GUARD:
		return FramePhase.ARMOR
	if action_id == ACTION_BREACH_IMPACT:
		if not _fighter_saw_active[idx]:
			return FramePhase.ARMOR
		return FramePhase.RECOVERY
	if action_id == ACTION_THROW_STARTUP or action_id == ACTION_SURGE_DASH or action_id >= 1000:
		if _fighter_saw_active[idx]:
			return FramePhase.RECOVERY
		return FramePhase.STARTUP

	return FramePhase.NEUTRAL

func record_snapshot(snapshot: Dictionary) -> void:
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	var frame_number := int(snapshot.get("frame_number", 0))
	if frame_number == _last_frame_number:
		return
	if frame_number < _last_frame_number:
		_reset_buffers()

	var p1_phase := classify_fighter_phase(0, fighters[0])
	var p2_phase := classify_fighter_phase(1, fighters[1])
	_push_slot(p1_phase, p2_phase)
	_last_frame_number = frame_number
	queue_redraw()

func seed_preview_from_snapshot(snapshot: Dictionary) -> void:
	## Populate an illustrative timeline window leading into a static mock snapshot
	## (such as contracts/mocks/sample_frame_snapshot.json) so Training Mode frame
	## data is immediately legible during standalone preview.
	_reset_buffers()
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	var f1: Dictionary = fighters[0]
	var f2: Dictionary = fighters[1]
	var f1_action_frame := maxi(1, int(f1.get("action_frame", 1)))
	var f1_current_phase := classify_fighter_phase(0, f1)
	var f2_current_phase := classify_fighter_phase(1, f2)

	var neutral_lead := 12
	for _n in range(neutral_lead):
		_push_slot(FramePhase.NEUTRAL, FramePhase.NEUTRAL)

	var startup_frames := maxi(0, f1_action_frame - 1)
	if f1_current_phase == FramePhase.ACTIVE and startup_frames > 0:
		for _s in range(startup_frames):
			_push_slot(FramePhase.STARTUP, FramePhase.NEUTRAL)

	_push_slot(f1_current_phase, f2_current_phase)
	_last_frame_number = int(snapshot.get("frame_number", 0))
	queue_redraw()

func get_latest_phase_name(player_index: int) -> String:
	if _filled_slots <= 0:
		return PHASE_NAMES[FramePhase.NEUTRAL]
	var latest_idx := (_write_cursor - 1 + STRIP_SLOTS) % STRIP_SLOTS
	var phase: int = _p1_timeline[latest_idx] if player_index == 0 else _p2_timeline[latest_idx]
	return str(PHASE_NAMES.get(phase, "NEUTRAL"))

func _push_slot(p1_phase: int, p2_phase: int) -> void:
	if _p1_timeline.size() != STRIP_SLOTS:
		_reset_buffers()
	_p1_timeline[_write_cursor] = p1_phase
	_p2_timeline[_write_cursor] = p2_phase
	_write_cursor = (_write_cursor + 1) % STRIP_SLOTS
	_filled_slots = mini(_filled_slots + 1, STRIP_SLOTS)

func _draw() -> void:
	var rect := get_rect()
	var width := rect.size.x
	var height := rect.size.y
	if width <= LABEL_GUTTER_PX + 16.0 or height <= 16.0:
		return

	# Backdrop plate
	draw_rect(Rect2(Vector2.ZERO, rect.size), Color(0.06, 0.07, 0.10, 0.94), true)
	draw_rect(Rect2(Vector2.ZERO, rect.size), Color(0.35, 0.29, 0.19, 0.85), false, 1.0)

	var grid_x := LABEL_GUTTER_PX
	var grid_w := width - LABEL_GUTTER_PX - 8.0
	var top_pad := 6.0
	var bottom_pad := 6.0
	var row_h := maxf(10.0, (height - top_pad - bottom_pad - ROW_GAP_PX) * 0.5)
	var cell_step := grid_w / float(STRIP_SLOTS)
	var cell_w := maxf(2.0, cell_step - CELL_GAP_PX)

	var row1_y := top_pad
	var row2_y := top_pad + row_h + ROW_GAP_PX

	var font := ThemeDB.fallback_font
	var font_size := 12
	if font != null:
		draw_string(font, Vector2(10.0, row1_y + row_h * 0.72), "P1", HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, Color(0.95, 0.76, 0.35, 1.0))
		draw_string(font, Vector2(10.0, row2_y + row_h * 0.72), "P2", HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, Color(0.45, 0.85, 0.94, 1.0))

	# Ordered oldest-to-newest across the 60 visible frame cells
	var start_idx := 0 if _filled_slots < STRIP_SLOTS else _write_cursor
	var latest_visual_slot := maxi(0, _filled_slots - 1)

	for slot in range(STRIP_SLOTS):
		var x := grid_x + float(slot) * cell_step
		var p1_phase := FramePhase.NEUTRAL
		var p2_phase := FramePhase.NEUTRAL
		if slot < _filled_slots:
			var buf_idx := (start_idx + slot) % STRIP_SLOTS
			p1_phase = _p1_timeline[buf_idx]
			p2_phase = _p2_timeline[buf_idx]

		var p1_color: Color = PHASE_COLORS.get(p1_phase, PHASE_COLORS[FramePhase.NEUTRAL])
		var p2_color: Color = PHASE_COLORS.get(p2_phase, PHASE_COLORS[FramePhase.NEUTRAL])

		draw_rect(Rect2(x, row1_y, cell_w, row_h), p1_color, true)
		draw_rect(Rect2(x, row2_y, cell_w, row_h), p2_color, true)

		# Subtle 10-frame rhythm divider ticks
		if slot > 0 and slot % 10 == 0:
			draw_line(
				Vector2(x - 1.0, top_pad - 2.0),
				Vector2(x - 1.0, height - bottom_pad + 2.0),
				Color(0.55, 0.50, 0.38, 0.45),
				1.0
			)

	# Current playhead indicator on the most recently recorded frame slot
	if _filled_slots > 0:
		var head_x := grid_x + float(latest_visual_slot) * cell_step
		draw_rect(
			Rect2(head_x - 1.0, top_pad - 2.0, cell_w + 2.0, height - top_pad - bottom_pad + 4.0),
			Color(1.0, 0.96, 0.80, 0.95),
			false,
			1.5
		)
