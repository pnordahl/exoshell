extends Control
class_name ExoshellSwissChevronTrim

## Procedural Swiss-Grid 45-degree hazard-chevron & micro-telemetry wireframe Control (WS6 / Track A).
## Zero raw input polling; presentation-only Control drawn cleanly via CanvasItem `_draw()`.

@export var accent_color: Color = Color(1.0, 0.231, 0.0, 1.0)
@export var secondary_color: Color = Color(0.949, 0.949, 0.941, 0.35)
@export var mirror_direction: bool = false
@export var draw_micro_wireframe: bool = true
@export var stripe_width: float = 7.0
@export var stripe_gap: float = 6.0

var alert_flashing: bool = false
var _flash_phase: float = 0.0

func set_accent_color(col: Color) -> void:
	if accent_color != col:
		accent_color = col
		queue_redraw()

func set_alert_flashing(enabled: bool, phase: float = 0.0) -> void:
	var changed := (alert_flashing != enabled) or (enabled and absf(_flash_phase - phase) > 0.05)
	alert_flashing = enabled
	_flash_phase = phase
	if changed:
		queue_redraw()

func _draw() -> void:
	var rect := Rect2(Vector2.ZERO, size)
	if rect.size.x <= 2.0 or rect.size.y <= 2.0:
		return

	var base_col := accent_color
	if alert_flashing:
		var pulse := 0.5 + 0.5 * sin(_flash_phase * 14.0)
		base_col = Color(1.0, 0.231, 0.0, 1.0).lerp(Color(1.0, 0.07, 0.14, 1.0), pulse)
		base_col.a = 0.65 + 0.35 * pulse

	var h := rect.size.y
	var w := rect.size.x
	var chevron_h := h * (0.58 if draw_micro_wireframe else 1.0)
	var step := maxf(4.0, stripe_width + stripe_gap)
	var slant := chevron_h if not mirror_direction else -chevron_h

	# Dark obsidian backing rail under chevrons
	draw_rect(Rect2(0.0, 0.0, w, chevron_h), Color(0.039, 0.043, 0.051, 0.78), true)

	# 45-degree diagonal hazard chevrons clipped inside [0, w]
	var x := -absf(slant) - step
	while x < w + absf(slant) + step:
		var x0 := clampf(x, 0.0, w)
		var x1 := clampf(x + stripe_width, 0.0, w)
		var x2 := clampf(x + stripe_width + slant, 0.0, w)
		var x3 := clampf(x + slant, 0.0, w)
		if x1 > x0 or x2 > x3:
			var poly := PackedVector2Array([
				Vector2(x0, chevron_h),
				Vector2(x1, chevron_h),
				Vector2(x2, 0.0),
				Vector2(x3, 0.0),
			])
			draw_colored_polygon(poly, base_col)
		x += step

	# Swiss micro-telemetry wireframe ticks beneath the chevron rail
	if draw_micro_wireframe and h > chevron_h + 2.0:
		var y_line := chevron_h + 3.0
		var wire_col := Color(secondary_color.r, secondary_color.g, secondary_color.b, 0.42)
		if alert_flashing:
			wire_col = Color(base_col.r, base_col.g, base_col.b, 0.72)
		draw_line(Vector2(0.0, y_line), Vector2(w, y_line), wire_col, 1.0)
		var tick_step := 22.0
		var tx := 0.0
		var idx := 0
		while tx <= w:
			var tick_h := 5.0 if (idx % 4) == 0 else 2.5
			draw_line(Vector2(tx, y_line), Vector2(tx, minf(h, y_line + tick_h)), wire_col, 1.0)
			tx += tick_step
			idx += 1
