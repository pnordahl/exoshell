extends Node3D
class_name ExoshellDebugBoxOverlay

## WS4 Live Toggleable Debug Box Overlay Renderer.
## Renders Q16.16 simulation bounding boxes converted cleanly into Godot 3D world space:
## - Hitboxes  in RED
## - Hurtboxes in GREEN
## - Pushboxes in YELLOW

const FIXED_ONE := 65536.0

const COLOR_HITBOX_FILL := Color(1.0, 0.10, 0.10, 0.40)
const COLOR_HITBOX_WIRE := Color(1.0, 0.22, 0.22, 1.0)

const COLOR_HURTBOX_FILL := Color(0.10, 0.95, 0.28, 0.14)
const COLOR_HURTBOX_WIRE := Color(0.22, 1.0, 0.40, 1.0)

const COLOR_PUSHBOX_FILL := Color(1.0, 0.88, 0.08, 0.11)
const COLOR_PUSHBOX_WIRE := Color(1.0, 0.94, 0.18, 1.0)

@export var overlay_enabled: bool = true
@export var show_hitboxes: bool = true
@export var show_hurtboxes: bool = true
@export var show_pushboxes: bool = true
@export var plane_z: float = 0.56

var _fill_mesh: ImmediateMesh
var _wire_mesh: ImmediateMesh
var _fill_instance: MeshInstance3D
var _wire_instance: MeshInstance3D
var _last_snapshot: Dictionary = {}

var last_drawn_counts: Dictionary = {
	"hitboxes": 0,
	"hurtboxes": 0,
	"pushboxes": 0,
}

func _ready() -> void:
	_ensure_meshes()

func _ensure_meshes() -> void:
	if _fill_mesh != null and _wire_mesh != null:
		return

	_fill_mesh = ImmediateMesh.new()
	var fill_mat := StandardMaterial3D.new()
	fill_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	fill_mat.vertex_color_use_as_albedo = true
	fill_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	fill_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	fill_mat.no_depth_test = true
	fill_mat.render_priority = 10

	_fill_instance = MeshInstance3D.new()
	_fill_instance.name = "BoxFillLayer"
	_fill_instance.mesh = _fill_mesh
	_fill_instance.material_override = fill_mat
	_fill_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(_fill_instance)

	_wire_mesh = ImmediateMesh.new()
	var wire_mat := StandardMaterial3D.new()
	wire_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	wire_mat.vertex_color_use_as_albedo = true
	wire_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	wire_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	wire_mat.no_depth_test = true
	wire_mat.render_priority = 11

	_wire_instance = MeshInstance3D.new()
	_wire_instance.name = "BoxWireLayer"
	_wire_instance.mesh = _wire_mesh
	_wire_instance.material_override = wire_mat
	_wire_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(_wire_instance)

func set_overlay_enabled(enabled: bool) -> void:
	overlay_enabled = enabled
	_redraw()

func toggle_all() -> bool:
	overlay_enabled = not overlay_enabled
	_redraw()
	return overlay_enabled

func toggle_hitboxes() -> bool:
	show_hitboxes = not show_hitboxes
	_redraw()
	return show_hitboxes

func toggle_hurtboxes() -> bool:
	show_hurtboxes = not show_hurtboxes
	_redraw()
	return show_hurtboxes

func toggle_pushboxes() -> bool:
	show_pushboxes = not show_pushboxes
	_redraw()
	return show_pushboxes

func update_from_snapshot(snapshot: Dictionary) -> void:
	_last_snapshot = snapshot
	_redraw()

func _redraw() -> void:
	_ensure_meshes()
	_fill_mesh.clear_surfaces()
	_wire_mesh.clear_surfaces()

	last_drawn_counts = {
		"hitboxes": 0,
		"hurtboxes": 0,
		"pushboxes": 0,
	}

	if not overlay_enabled or _last_snapshot.is_empty():
		return

	var fighters: Array = _last_snapshot.get("fighters", [])
	if fighters.is_empty():
		return

	var fill_boxes: Array[Dictionary] = []
	var wire_boxes: Array[Dictionary] = []

	for f_variant in fighters:
		if not (f_variant is Dictionary):
			continue
		var fighter: Dictionary = f_variant

		if show_pushboxes and fighter.has("pushbox"):
			var push_rect := _box_dict_to_world_rect(fighter.get("pushbox", {}))
			if push_rect.size.x > 0.0 and push_rect.size.y > 0.0:
				var entry := {
					"rect": push_rect,
					"z": plane_z,
					"fill": COLOR_PUSHBOX_FILL,
					"wire": COLOR_PUSHBOX_WIRE,
					"cross": false,
				}
				fill_boxes.append(entry)
				wire_boxes.append(entry)
				last_drawn_counts["pushboxes"] = int(last_drawn_counts["pushboxes"]) + 1

		if show_hurtboxes:
			var hurtboxes: Array = fighter.get("active_hurtboxes", [])
			for box_var in hurtboxes:
				if not (box_var is Dictionary):
					continue
				var hurt_rect := _box_dict_to_world_rect(box_var)
				if hurt_rect.size.x > 0.0 and hurt_rect.size.y > 0.0:
					var entry := {
						"rect": hurt_rect,
						"z": plane_z + 0.015,
						"fill": COLOR_HURTBOX_FILL,
						"wire": COLOR_HURTBOX_WIRE,
						"cross": false,
					}
					fill_boxes.append(entry)
					wire_boxes.append(entry)
					last_drawn_counts["hurtboxes"] = int(last_drawn_counts["hurtboxes"]) + 1

		if show_hitboxes:
			var hitboxes: Array = fighter.get("active_hitboxes", [])
			for box_var in hitboxes:
				if not (box_var is Dictionary):
					continue
				var hit_rect := _box_dict_to_world_rect(box_var)
				if hit_rect.size.x > 0.0 and hit_rect.size.y > 0.0:
					var entry := {
						"rect": hit_rect,
						"z": plane_z + 0.03,
						"fill": COLOR_HITBOX_FILL,
						"wire": COLOR_HITBOX_WIRE,
						"cross": true,
					}
					fill_boxes.append(entry)
					wire_boxes.append(entry)
					last_drawn_counts["hitboxes"] = int(last_drawn_counts["hitboxes"]) + 1

	if not fill_boxes.is_empty():
		_fill_mesh.surface_begin(Mesh.PRIMITIVE_TRIANGLES)
		for entry in fill_boxes:
			_emit_filled_rect(entry["rect"], float(entry["z"]), entry["fill"])
		_fill_mesh.surface_end()

	if not wire_boxes.is_empty():
		_wire_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
		for entry in wire_boxes:
			_emit_wire_rect(entry["rect"], float(entry["z"]), entry["wire"], bool(entry["cross"]))
		_wire_mesh.surface_end()

static func _box_dict_to_world_rect(box_dict: Dictionary) -> Rect2:
	var x0 := float(box_dict.get("left", 0)) / FIXED_ONE
	var x1 := float(box_dict.get("right", 0)) / FIXED_ONE
	var y0 := float(box_dict.get("bottom", 0)) / FIXED_ONE
	var y1 := float(box_dict.get("top", 0)) / FIXED_ONE
	return Rect2(x0, y0, maxf(0.0, x1 - x0), maxf(0.0, y1 - y0))

func _emit_filled_rect(rect: Rect2, z: float, color: Color) -> void:
	var x0 := rect.position.x
	var x1 := rect.position.x + rect.size.x
	var y0 := rect.position.y
	var y1 := rect.position.y + rect.size.y

	var bl := Vector3(x0, y0, z)
	var br := Vector3(x1, y0, z)
	var tr := Vector3(x1, y1, z)
	var tl := Vector3(x0, y1, z)

	_fill_mesh.surface_set_color(color)
	_fill_mesh.surface_add_vertex(bl)
	_fill_mesh.surface_add_vertex(br)
	_fill_mesh.surface_add_vertex(tr)

	_fill_mesh.surface_add_vertex(bl)
	_fill_mesh.surface_add_vertex(tr)
	_fill_mesh.surface_add_vertex(tl)

func _emit_wire_rect(rect: Rect2, z: float, color: Color, draw_cross: bool) -> void:
	var x0 := rect.position.x
	var x1 := rect.position.x + rect.size.x
	var y0 := rect.position.y
	var y1 := rect.position.y + rect.size.y

	var bl := Vector3(x0, y0, z)
	var br := Vector3(x1, y0, z)
	var tr := Vector3(x1, y1, z)
	var tl := Vector3(x0, y1, z)

	_wire_mesh.surface_set_color(color)
	_wire_mesh.surface_add_vertex(bl)
	_wire_mesh.surface_add_vertex(br)

	_wire_mesh.surface_add_vertex(br)
	_wire_mesh.surface_add_vertex(tr)

	_wire_mesh.surface_add_vertex(tr)
	_wire_mesh.surface_add_vertex(tl)

	_wire_mesh.surface_add_vertex(tl)
	_wire_mesh.surface_add_vertex(bl)

	if draw_cross:
		_wire_mesh.surface_add_vertex(bl)
		_wire_mesh.surface_add_vertex(tr)
		_wire_mesh.surface_add_vertex(tl)
		_wire_mesh.surface_add_vertex(br)
