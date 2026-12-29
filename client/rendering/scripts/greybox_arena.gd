extends Node3D
class_name ExoshellGreyboxArena

## WS4 Phase 1 Greybox Arena Presentation Driver.
## - Drives live deterministic 60 FPS ticks through `ExoshellSimBridge` inside
##   `_physics_process` without EVER mutating simulation state directly.
## - Polls 100% of player and debug inputs via Godot `InputMap` (Day-1 Console
##   Readiness: zero raw mouse polling or hardcoded keyboard scancodes).
## - Resolves L0_GREYBOX parametric fighter capsules through `ExoshellAssetManifest`
##   indirection (never hardcoding asset paths).
## - Renders toggleable RED/GREEN/YELLOW debug box overlays and drives a smooth
##   dynamic 2.5D fighting-game tracking camera with trauma shake.

signal snapshot_updated(snapshot: Dictionary)
signal sfx_events_emitted(sfx_events: Array)
signal vfx_events_emitted(vfx_events: Array)

const AssetManifestScript := preload("res://rendering/scripts/asset_manifest_resolver.gd")
const CombatCameraScript := preload("res://rendering/scripts/combat_camera.gd")
const DebugBoxOverlayScript := preload("res://rendering/scripts/debug_box_overlay.gd")
const KineticVfxScript := preload("res://rendering/scripts/kinetic_vfx_controller.gd")
const GraphicRedlineFighterShader: Shader = preload("res://rendering/shaders/graphic_redline_fighter.gdshader")
const GraphicRedlineOutlineShader: Shader = preload("res://rendering/shaders/graphic_redline_outline.gdshader")

const FIXED_ONE := 65536.0
const MOCK_REL_PATH := "../contracts/mocks/sample_frame_snapshot.json"

## Action IDs matching `exoshell_contracts::universal_action` and VEX-09 moves.
const ACT_IDLE := 0
const ACT_WALK_FORWARD := 1
const ACT_WALK_BACK := 2
const ACT_CROUCH := 3
const ACT_SURGE_DASH := 11
const ACT_KINETIC_GUARD := 12
const ACT_PERFECT_DEFLECT := 13
const ACT_BREACH_IMPACT := 14
const ACT_THROW_STARTUP := 15
const ACT_SYSTEM_LOCKOUT := 16

const ACTION_ID_TO_CLIP := {
	0: "idle",
	1: "walk_forward",
	2: "walk_forward",
	3: "crouch",
	1001: "5_lp",
	1003: "5_hp",
	1020: "arc_bolt",
	1021: "piston_upper",
	1022: "rail_slide",
	1023: "arc_bolt",
	1024: "piston_upper",
	1025: "rail_slide",
	1035: "2_mk",
	1053: "override_l3_flatline",
}

@export var p1_fighter_id: int = 1
@export var p2_fighter_id: int = 3
@export var auto_step_simulation: bool = true
@export var poll_debug_actions: bool = true
@export var show_debug_boxes_on_start: bool = true
@export var stage_surface_wetness: float = 0.52

@onready var fighter_p1_root: Node3D = $FighterP1_L0
@onready var fighter_p2_root: Node3D = $FighterP2_L0
@onready var combat_camera: CombatCameraScript = $CombatCamera
@onready var debug_overlay: DebugBoxOverlayScript = $DebugBoxOverlay
@onready var vfx_layer: Node3D = $VfxLayer

var asset_manifest: AssetManifestScript
var sim_bridge: Node = null
var kinetic_vfx: KineticVfxScript = null
var latest_snapshot: Dictionary = {}
var resolved_rigs: Array[Dictionary] = [{}, {}]

var _fighter_visuals: Array[Dictionary] = [{}, {}]
var _active_vfx_bursts: Array[Dictionary] = []
var _injected_inputs_pending: bool = false
var _injected_p1_bits: int = 0
var _injected_p2_bits: int = 0
var _visual_time: float = 0.0

func _ready() -> void:
	asset_manifest = AssetManifestScript.new()
	if debug_overlay != null:
		debug_overlay.set_overlay_enabled(show_debug_boxes_on_start)
	if vfx_layer != null and kinetic_vfx == null:
		kinetic_vfx = KineticVfxScript.new()
		kinetic_vfx.name = "KineticVfxController"
		vfx_layer.add_child(kinetic_vfx)

	_init_sim_bridge()

	if sim_bridge != null:
		var initial_snap: Dictionary = sim_bridge.call("get_frame_snapshot")
		_rebuild_fighter_rigs_from_snapshot(initial_snap)
		apply_snapshot(initial_snap)
		if combat_camera != null:
			combat_camera.snap_to_targets()
	else:
		load_mock_snapshot()
		if combat_camera != null:
			combat_camera.snap_to_targets()

func _init_sim_bridge() -> void:
	if has_node("SimBridge"):
		sim_bridge = get_node("SimBridge")
		return

	if ClassDB.class_exists(&"ExoshellSimBridge"):
		var inst: Variant = ClassDB.instantiate(&"ExoshellSimBridge")
		if inst is Node:
			sim_bridge = inst
			sim_bridge.name = "SimBridge"
			add_child(sim_bridge)
			sim_bridge.call("reset_match", p1_fighter_id, p2_fighter_id)

func is_live_sim_active() -> bool:
	return sim_bridge != null

func reset_match(new_p1_id: int = -1, new_p2_id: int = -1) -> void:
	if new_p1_id > 0:
		p1_fighter_id = new_p1_id
	if new_p2_id > 0:
		p2_fighter_id = new_p2_id

	if sim_bridge != null:
		sim_bridge.call("reset_match", p1_fighter_id, p2_fighter_id)
		var snap: Dictionary = sim_bridge.call("get_frame_snapshot")
		_rebuild_fighter_rigs_from_snapshot(snap)
		apply_snapshot(snap)
		if combat_camera != null:
			combat_camera.snap_to_targets()

## Inject deterministic bitmasks for a single physics tick (used by automated QA/harness).
func inject_next_tick_inputs(p1_bits: int, p2_bits: int) -> void:
	_injected_inputs_pending = true
	_injected_p1_bits = p1_bits
	_injected_p2_bits = p2_bits

func _physics_process(_delta: float) -> void:
	_poll_debug_input_actions()

	if not auto_step_simulation or sim_bridge == null:
		return

	var p1_bits := 0
	var p2_bits := 0
	if _injected_inputs_pending:
		p1_bits = _injected_p1_bits
		p2_bits = _injected_p2_bits
		_injected_inputs_pending = false
	else:
		p1_bits = poll_player_input_bitmask("p1")
		p2_bits = poll_player_input_bitmask("p2")

	sim_bridge.call("step_tick", p1_bits, p2_bits)
	var snap: Dictionary = sim_bridge.call("get_frame_snapshot")
	apply_snapshot(snap)

func _process(delta: float) -> void:
	_visual_time += delta
	_step_vfx_bursts(delta)

func _poll_debug_input_actions() -> void:
	if not poll_debug_actions or debug_overlay == null:
		return
	if InputMap.has_action("debug_toggle_boxes") and Input.is_action_just_pressed("debug_toggle_boxes"):
		debug_overlay.toggle_all()
	if InputMap.has_action("debug_toggle_hitboxes") and Input.is_action_just_pressed("debug_toggle_hitboxes"):
		debug_overlay.toggle_hitboxes()
	if InputMap.has_action("debug_toggle_hurtboxes") and Input.is_action_just_pressed("debug_toggle_hurtboxes"):
		debug_overlay.toggle_hurtboxes()
	if InputMap.has_action("debug_toggle_pushboxes") and Input.is_action_just_pressed("debug_toggle_pushboxes"):
		debug_overlay.toggle_pushboxes()
	if InputMap.has_action("debug_reset_match") and Input.is_action_just_pressed("debug_reset_match"):
		reset_match()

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
		_rebuild_fighter_rigs_from_snapshot(parsed)
		apply_snapshot(parsed)

func apply_snapshot(snapshot: Dictionary) -> void:
	latest_snapshot = snapshot
	var fighters: Array = snapshot.get("fighters", [])
	if fighters.size() < 2:
		return

	var f1: Dictionary = fighters[0]
	var f2: Dictionary = fighters[1]

	var p1_pos := _extract_world_pos(f1)
	var p2_pos := _extract_world_pos(f2)

	_apply_fighter_visual(0, fighter_p1_root, f1, p1_pos)
	_apply_fighter_visual(1, fighter_p2_root, f2, p2_pos)

	if debug_overlay != null:
		debug_overlay.update_from_snapshot(snapshot)

	if combat_camera != null:
		combat_camera.set_fighter_positions(p1_pos, p2_pos)
		var impulses: Array = snapshot.get("camera_impulses", [])
		if not impulses.is_empty():
			combat_camera.apply_camera_impulses(impulses)
		var super_hook: Dictionary = _resolve_super_camera_hook(snapshot, p1_pos, p2_pos)
		if bool(super_hook.get("active", false)):
			combat_camera.apply_super_camera_hook(super_hook)

	var vfx_events: Array = snapshot.get("vfx_events", [])
	if not vfx_events.is_empty():
		_spawn_vfx_events(vfx_events)
		vfx_events_emitted.emit(vfx_events)

	var sfx_events: Array = snapshot.get("sfx_events", [])
	if not sfx_events.is_empty():
		sfx_events_emitted.emit(sfx_events)

	snapshot_updated.emit(snapshot)

## Unified InputMap polling only (Day-1 Console Readiness Rule).
## Never polls raw mouse positions or hardcoded keyboard scancodes.
func poll_player_input_bitmask(prefix: String) -> int:
	var bits := 0
	if _action_pressed(prefix + "_up"): bits |= (1 << 0)
	if _action_pressed(prefix + "_down"): bits |= (1 << 1)
	if _action_pressed(prefix + "_left"): bits |= (1 << 2)
	if _action_pressed(prefix + "_right"): bits |= (1 << 3)
	if _action_pressed(prefix + "_lp"): bits |= (1 << 4)
	if _action_pressed(prefix + "_mp"): bits |= (1 << 5)
	if _action_pressed(prefix + "_hp"): bits |= (1 << 6)
	if _action_pressed(prefix + "_lk"): bits |= (1 << 7)
	if _action_pressed(prefix + "_mk"): bits |= (1 << 8)
	if _action_pressed(prefix + "_hk"): bits |= (1 << 9)
	if _action_pressed(prefix + "_macro_throw"): bits |= (1 << 10)
	if _action_pressed(prefix + "_macro_parry"): bits |= (1 << 11)
	if _action_pressed(prefix + "_macro_breach"): bits |= (1 << 12)
	if _action_pressed(prefix + "_macro_dash"): bits |= (1 << 13)
	return bits

func poll_p1_input_bitmask() -> int:
	return poll_player_input_bitmask("p1")

func poll_p2_input_bitmask() -> int:
	return poll_player_input_bitmask("p2")

static func _action_pressed(action_name: String) -> bool:
	return InputMap.has_action(action_name) and Input.is_action_pressed(action_name)

static func _extract_world_pos(fighter: Dictionary) -> Vector2:
	if fighter.has("position_world") and fighter["position_world"] is Vector2:
		return fighter["position_world"]
	var pos: Dictionary = fighter.get("position", {"x": 0, "y": 0})
	return Vector2(float(pos.get("x", 0)) / FIXED_ONE, float(pos.get("y", 0)) / FIXED_ONE)

static func _extract_facing_sign(fighter: Dictionary) -> float:
	if fighter.has("facing_sign"):
		return -1.0 if int(fighter.get("facing_sign", 1)) < 0 else 1.0
	var facing_str := str(fighter.get("facing", "FacingRight"))
	return -1.0 if facing_str == "FacingLeft" else 1.0

func _rebuild_fighter_rigs_from_snapshot(snapshot: Dictionary) -> void:
	var fighters: Array = snapshot.get("fighters", [])
	var roots: Array[Node3D] = [fighter_p1_root, fighter_p2_root]
	for idx in range(mini(fighters.size(), 2)):
		var f: Dictionary = fighters[idx]
		var slug := str(f.get("fighter_slug", ""))
		if slug.is_empty():
			slug = AssetManifestScript.slug_for_fighter_id(int(f.get("fighter_id", 1)))
		var resolved := asset_manifest.resolve("fighter:%s" % slug)
		resolved_rigs[idx] = resolved
		if not bool(resolved.get("use_parametric_fallback", true)):
			if _build_gltf_articulated_rig(idx, roots[idx], resolved):
				continue
		_build_l0_parametric_rig(idx, roots[idx], resolved)

func _build_gltf_articulated_rig(slot_index: int, root: Node3D, resolved: Dictionary) -> bool:
	if root == null:
		return false
	var abs_path := str(resolved.get("resolved_asset_path", ""))
	if abs_path.is_empty() or not FileAccess.file_exists(abs_path):
		return false

	var gltf_doc := GLTFDocument.new()
	var gltf_state := GLTFState.new()
	var err := gltf_doc.append_from_file(abs_path, gltf_state)
	if err != OK:
		push_warning("Failed to parse glTF rig '%s' (err=%d); falling back to L0_GREYBOX." % [abs_path, err])
		return false

	var rig_scene: Node = gltf_doc.generate_scene(gltf_state)
	if not (rig_scene is Node3D):
		if rig_scene != null:
			rig_scene.queue_free()
		return false

	for child in root.get_children():
		child.queue_free()

	var profile: Dictionary = resolved.get("parametric", {})
	var radius := float(profile.get("capsule_radius", 0.36))
	var height := float(profile.get("capsule_height", 1.82))
	var base_color: Color = profile.get("base_color", Color(0.84, 0.85, 0.84, 1.0))
	var accent_color: Color = profile.get("accent_color", Color(1.0, 0.23, 0.04, 1.0))
	var rim_color: Color = profile.get("rim_color", Color(0.0, 0.94, 1.0, 1.0))

	var rig_pivot := Node3D.new()
	rig_pivot.name = "RigPivot"
	root.add_child(rig_pivot)

	rig_scene.name = "ArticulatedGltfRig"
	rig_pivot.add_child(rig_scene)

	# Bind Master Graphic Redline Cel/PBR Shader across all opaque glTF mesh surfaces
	# while preserving translucent smoked-polymer casings and neon smear meshes.
	var shader_mats: Array[ShaderMaterial] = []
	var mesh_nodes: Array[MeshInstance3D] = []
	var smear_nodes: Dictionary = {}
	_bind_graphic_redline_to_gltf(rig_scene, accent_color, rim_color, shader_mats, mesh_nodes, smear_nodes)

	var anim_player := _find_animation_player(rig_scene)
	if anim_player != null and anim_player.has_animation("idle"):
		anim_player.play("idle")
		anim_player.seek(0.0, true)
		anim_player.pause()

	if kinetic_vfx != null:
		kinetic_vfx.bind_fighter_rig(slot_index, rig_pivot, radius, height, accent_color, rim_color)

	var primary_body_mat: ShaderMaterial = shader_mats[0] if not shader_mats.is_empty() else null
	var accent_mat := StandardMaterial3D.new()
	accent_mat.albedo_color = accent_color
	accent_mat.emission_enabled = true
	accent_mat.emission = accent_color
	accent_mat.emission_energy_multiplier = 2.0

	_fighter_visuals[slot_index] = {
		"pivot": rig_pivot,
		"gltf_root": rig_scene,
		"is_articulated": true,
		"anim_player": anim_player,
		"shader_mats": shader_mats,
		"mesh_nodes": mesh_nodes,
		"smear_nodes": smear_nodes,
		"body_mat": primary_body_mat,
		"accent_mat": accent_mat,
		"base_color": base_color,
		"base_accent": accent_color,
		"base_rim": rim_color,
		"height": height,
		"radius": radius,
	}
	return true

func _bind_graphic_redline_to_gltf(
	node: Node,
	accent_color: Color,
	rim_color: Color,
	out_shader_mats: Array[ShaderMaterial],
	out_mesh_nodes: Array[MeshInstance3D],
	out_smear_nodes: Dictionary
) -> void:
	if node is MeshInstance3D:
		var mi := node as MeshInstance3D
		out_mesh_nodes.append(mi)
		var lower_name := mi.name.to_lower()
		if lower_name.contains("smearmesh_5hp"):
			out_smear_nodes["5_hp"] = mi
		elif lower_name.contains("smearmesh_pistonupper"):
			out_smear_nodes["piston_upper"] = mi

		if mi.mesh != null:
			for surf_idx in range(mi.mesh.get_surface_count()):
				var orig_mat: Material = mi.get_active_material(surf_idx)
				# Preserve translucent smoked-polymer forearm casing & velocity smear meshes
				if lower_name.contains("polymer") or lower_name.contains("smear"):
					continue
				var std_mat := orig_mat as StandardMaterial3D
				if std_mat != null and std_mat.transparency != BaseMaterial3D.TRANSPARENCY_DISABLED:
					continue

				var sm := ShaderMaterial.new()
				sm.shader = GraphicRedlineFighterShader
				var col := std_mat.albedo_color if std_mat != null else Color(0.84, 0.85, 0.84, 1.0)
				var has_albedo_tex := (std_mat != null and std_mat.albedo_texture != null)
				var has_emission_tex := (std_mat != null and std_mat.emission_texture != null)
				var mr_tex: Texture2D = null
				if std_mat != null:
					mr_tex = std_mat.roughness_texture if std_mat.roughness_texture != null else std_mat.metallic_texture
				var has_mr_tex := (mr_tex != null)
				# glTF sets scalar metallic=1.0 & roughness=1.0 as multipliers when packed textures are present;
				# clamp textured L3 meshes to matte techwear/ceramic so baked obsidian & white plates never wash out.
				var met := (0.14 if has_albedo_tex else (0.18 if has_mr_tex else (std_mat.metallic if std_mat != null else 0.22)))
				var rough := (0.58 if has_albedo_tex else (0.48 if has_mr_tex else (std_mat.roughness if std_mat != null else 0.42)))
				sm.set_shader_parameter("albedo_color", col)
				if has_albedo_tex:
					sm.set_shader_parameter("albedo_texture", std_mat.albedo_texture)
					sm.set_shader_parameter("use_albedo_texture", true)
				else:
					sm.set_shader_parameter("use_albedo_texture", false)
				if has_emission_tex:
					sm.set_shader_parameter("emission_texture", std_mat.emission_texture)
					sm.set_shader_parameter("use_emission_texture", true)
					sm.set_shader_parameter("emission_texture_energy", maxf(std_mat.emission_energy_multiplier, 2.4))
				else:
					sm.set_shader_parameter("use_emission_texture", false)
				if has_mr_tex:
					sm.set_shader_parameter("metallic_roughness_texture", mr_tex)
					sm.set_shader_parameter("use_metallic_roughness_texture", true)
				else:
					sm.set_shader_parameter("use_metallic_roughness_texture", false)
				sm.set_shader_parameter("accent_color", accent_color)
				if std_mat != null and std_mat.emission_enabled and not has_emission_tex:
					sm.set_shader_parameter("base_emission_color", std_mat.emission)
					sm.set_shader_parameter("base_emission_energy", maxf(std_mat.emission_energy_multiplier, 1.8))
				else:
					sm.set_shader_parameter("base_emission_color", Color(0.0, 0.0, 0.0, 1.0))
					sm.set_shader_parameter("base_emission_energy", 0.0)
				sm.set_shader_parameter("metallic_value", met)
				sm.set_shader_parameter("roughness_value", rough)
				# Keep obsidian techwear deep & ceramic plates crisp (tight outer Fresnel rim instead of
				# interior cyan washout) while guaranteeing >= 3.0:1 silhouette contrast + anime ink edges.
				var luma := col.r * 0.2126 + col.g * 0.7152 + col.b * 0.0722
				sm.set_shader_parameter("emissive_base_boost", 0.26 if has_albedo_tex else (0.24 if luma > 0.35 else 0.18))
				sm.set_shader_parameter("fresnel_rim_color", Vector3(rim_color.r, rim_color.g, rim_color.b))
				sm.set_shader_parameter("fresnel_rim_power", 2.25 if has_albedo_tex else 2.15)
				sm.set_shader_parameter("fresnel_rim_strength", 2.70 if has_albedo_tex else 2.15)
				sm.set_shader_parameter("edge_ink_strength", 0.36 if has_albedo_tex else 0.42)
				sm.set_shader_parameter("wetness", stage_surface_wetness * 0.45 if has_albedo_tex else stage_surface_wetness)
				sm.set_shader_parameter("tell_overclock", 0.0)
				sm.set_shader_parameter("tell_breach_arc", 0.0)
				sm.set_shader_parameter("tell_meltdown", 0.0)
				sm.set_shader_parameter("tell_unblockable", 0.0)

				# Inverted-hull Graphic Redline ink outline pass on socket-attached hard-surface hero geometry
				# (welded decimated L3 meshes use the shader's interior ink_band + unobstructed Fresnel rim
				# to avoid close-up crease artifacts and guarantee >= 3.0:1 silhouette separation).
				if not has_albedo_tex:
					var outline_mat := ShaderMaterial.new()
					outline_mat.shader = GraphicRedlineOutlineShader
					outline_mat.set_shader_parameter("outline_color", Color(0.022, 0.028, 0.040, 1.0))
					outline_mat.set_shader_parameter("outline_width", 0.0045)
					sm.next_pass = outline_mat

				mi.set_surface_override_material(surf_idx, sm)
				out_shader_mats.append(sm)

	for child in node.get_children():
		_bind_graphic_redline_to_gltf(child, accent_color, rim_color, out_shader_mats, out_mesh_nodes, out_smear_nodes)

func _find_animation_player(node: Node) -> AnimationPlayer:
	if node is AnimationPlayer:
		return node as AnimationPlayer
	for child in node.get_children():
		var found := _find_animation_player(child)
		if found != null:
			return found
	return null

func _resolve_clip_name_for_fighter(fighter: Dictionary) -> String:
	var explicit := str(fighter.get("action_name", "")).strip_edges().to_lower()
	if not explicit.is_empty():
		if explicit == "walk_f":
			return "walk_forward"
		return explicit
	var action_id := int(fighter.get("action_id", 0))
	return str(ACTION_ID_TO_CLIP.get(action_id, "idle"))

func _build_l0_parametric_rig(slot_index: int, root: Node3D, resolved: Dictionary) -> void:
	if root == null:
		return
	for child in root.get_children():
		child.queue_free()

	var profile: Dictionary = resolved.get("parametric", {})
	var radius := float(profile.get("capsule_radius", 0.38))
	var height := float(profile.get("capsule_height", 1.85))
	var base_color: Color = profile.get("base_color", Color(0.20, 0.23, 0.28, 1.0))
	var accent_color: Color = profile.get("accent_color", Color(0.95, 0.56, 0.14, 1.0))
	var rim_color: Color = profile.get("rim_color", Color(0.32, 0.86, 1.0, 1.0))
	var silhouette_style := str(profile.get("silhouette_style", "piston_arm"))

	var rig_pivot := Node3D.new()
	rig_pivot.name = "RigPivot"
	root.add_child(rig_pivot)

	var body_mat := ShaderMaterial.new()
	body_mat.shader = GraphicRedlineFighterShader
	body_mat.set_shader_parameter("albedo_color", base_color)
	body_mat.set_shader_parameter("accent_color", accent_color)
	body_mat.set_shader_parameter("metallic_value", 0.34)
	body_mat.set_shader_parameter("roughness_value", 0.36)
	body_mat.set_shader_parameter("emissive_base_boost", 0.20)
	body_mat.set_shader_parameter("fresnel_rim_color", Vector3(rim_color.r, rim_color.g, rim_color.b))
	body_mat.set_shader_parameter("fresnel_rim_power", 2.35)
	body_mat.set_shader_parameter("fresnel_rim_strength", 1.70)
	body_mat.set_shader_parameter("edge_ink_strength", 0.44)
	body_mat.set_shader_parameter("wetness", stage_surface_wetness)
	body_mat.set_shader_parameter("tell_overclock", 0.0)
	body_mat.set_shader_parameter("tell_breach_arc", 0.0)
	body_mat.set_shader_parameter("tell_meltdown", 0.0)
	body_mat.set_shader_parameter("tell_unblockable", 0.0)
	var l0_outline := ShaderMaterial.new()
	l0_outline.shader = GraphicRedlineOutlineShader
	l0_outline.set_shader_parameter("outline_color", Color(0.022, 0.028, 0.040, 1.0))
	l0_outline.set_shader_parameter("outline_width", 0.008)
	body_mat.next_pass = l0_outline

	var accent_mat := StandardMaterial3D.new()
	accent_mat.albedo_color = accent_color
	accent_mat.metallic = 0.35
	accent_mat.roughness = 0.20
	accent_mat.emission_enabled = true
	accent_mat.emission = accent_color
	accent_mat.emission_energy_multiplier = 2.0

	# Core L0/L2 Graphic Redline silhouette capsule centered so feet rest on y = 0.
	var body_mesh := CapsuleMesh.new()
	body_mesh.radius = radius
	body_mesh.height = height
	body_mesh.radial_segments = 24
	body_mesh.rings = 8

	var body_node := MeshInstance3D.new()
	body_node.name = "ParametricCapsule"
	body_node.mesh = body_mesh
	body_node.material_override = body_mat
	body_node.position = Vector3(0.0, height * 0.5, 0.0)
	rig_pivot.add_child(body_node)

	# Forward-facing emissive visor bar to guarantee instant facing readability.
	var visor_mesh := BoxMesh.new()
	visor_mesh.size = Vector3(radius * 0.85, 0.11, radius * 1.1)
	var visor_node := MeshInstance3D.new()
	visor_node.name = "FacingVisor"
	visor_node.mesh = visor_mesh
	visor_node.material_override = accent_mat
	visor_node.position = Vector3(radius * 0.58, height * 0.79, 0.0)
	rig_pivot.add_child(visor_node)

	# Asymmetric silhouette landmarks per docs/04-aaa-art-pipeline.md Rule 3.
	if silhouette_style == "piston_arm":
		# VEX-09 Golden Fighter benchmark: ceramic shoulder pauldron + oversized siege arm.
		var pauldron_mesh := BoxMesh.new()
		pauldron_mesh.size = Vector3(0.42, 0.26, 0.44)
		var pauldron_node := MeshInstance3D.new()
		pauldron_node.name = "CeramicShoulderPauldron"
		pauldron_node.mesh = pauldron_mesh
		pauldron_node.material_override = body_mat
		pauldron_node.position = Vector3(radius * 0.35, height * 0.73, 0.18)
		rig_pivot.add_child(pauldron_node)

		var arm_mesh := BoxMesh.new()
		arm_mesh.size = Vector3(0.64, 0.26, 0.28)
		var arm_node := MeshInstance3D.new()
		arm_node.name = "HydraulicPistonArm"
		arm_node.mesh = arm_mesh
		arm_node.material_override = accent_mat
		arm_node.position = Vector3(radius * 0.96, height * 0.56, 0.22)
		rig_pivot.add_child(arm_node)
	elif silhouette_style == "thermal_vents":
		for side in [-1.0, 1.0]:
			var stack_mesh := CylinderMesh.new()
			stack_mesh.top_radius = 0.09
			stack_mesh.bottom_radius = 0.12
			stack_mesh.height = 0.55
			var stack_node := MeshInstance3D.new()
			stack_node.name = "DorsalThermalVent_%d" % int(side + 2.0)
			stack_node.mesh = stack_mesh
			stack_node.material_override = accent_mat
			stack_node.position = Vector3(-radius * 0.55, height * 0.92, side * 0.22)
			stack_node.rotation_degrees = Vector3(0.0, 0.0, 14.0)
			rig_pivot.add_child(stack_node)
	elif silhouette_style == "twin_blades":
		for side in [-1.0, 1.0]:
			var blade_mesh := BoxMesh.new()
			blade_mesh.size = Vector3(0.72, 0.08, 0.05)
			var blade_node := MeshInstance3D.new()
			blade_node.name = "MonofilamentBlade_%d" % int(side + 2.0)
			blade_node.mesh = blade_mesh
			blade_node.material_override = accent_mat
			blade_node.position = Vector3(radius * 0.88, height * 0.50, side * 0.28)
			rig_pivot.add_child(blade_node)
	elif silhouette_style == "survey_drones":
		var drone_offsets := [
			Vector3(-radius * 1.15, height * 0.98, 0.26),
			Vector3(-radius * 0.72, height * 1.10, -0.26),
			Vector3(radius * 0.92, height * 0.90, 0.28),
		]
		for i in range(drone_offsets.size()):
			var drone_mesh := BoxMesh.new()
			drone_mesh.size = Vector3(0.24, 0.16, 0.24)
			var drone_node := MeshInstance3D.new()
			drone_node.name = "SurveyDrone_%d" % i
			drone_node.mesh = drone_mesh
			drone_node.material_override = accent_mat
			drone_node.position = drone_offsets[i]
			rig_pivot.add_child(drone_node)

	if kinetic_vfx != null:
		kinetic_vfx.bind_fighter_rig(slot_index, rig_pivot, radius, height, accent_color, rim_color)

	_fighter_visuals[slot_index] = {
		"pivot": rig_pivot,
		"body_mat": body_mat,
		"accent_mat": accent_mat,
		"base_color": base_color,
		"base_accent": accent_color,
		"base_rim": rim_color,
		"height": height,
		"radius": radius,
	}

func _apply_fighter_visual(slot_index: int, root: Node3D, fighter: Dictionary, world_pos: Vector2) -> void:
	if root == null:
		return

	var facing_sign := _extract_facing_sign(fighter)
	var action_id := int(fighter.get("action_id", 0))
	var hitstop := int(fighter.get("hitstop_remaining", 0))
	var in_meltdown := int(fighter.get("in_meltdown", 0)) != 0
	var in_lockout := bool(fighter.get("in_system_lockout", action_id == ACT_SYSTEM_LOCKOUT))

	# Decoupled hit-stop visual micro-vibration (never modifies sim-core position).
	var vib_x := 0.0
	if hitstop > 0:
		vib_x = (0.045 if (hitstop % 2) == 0 else -0.045) * facing_sign

	root.position = Vector3(world_pos.x + vib_x, world_pos.y, 0.0)

	var vis: Dictionary = _fighter_visuals[slot_index]
	if vis.is_empty():
		return

	var pivot: Node3D = vis["pivot"]
	var is_articulated := bool(vis.get("is_articulated", false))
	if is_articulated:
		# Rotate Y cleanly for facing without inverting triangle winding on hard-surface armor
		pivot.scale = Vector3.ONE
		pivot.rotation_degrees = Vector3(0.0, 0.0 if facing_sign >= 0.0 else 180.0, 0.0)
		var anim_player: AnimationPlayer = vis.get("anim_player", null)
		if anim_player != null:
			var clip_name := _resolve_clip_name_for_fighter(fighter)
			if not anim_player.has_animation(clip_name):
				clip_name = "idle"
			if anim_player.has_animation(clip_name):
				var anim_len := anim_player.get_animation(clip_name).length
				var action_frame := maxi(0, int(fighter.get("action_frame", 0)))
				var t_sec := fmod(float(action_frame) / 60.0, maxf(anim_len, 0.016)) if clip_name in ["idle", "walk_forward", "crouch"] else clampf(float(action_frame) / 60.0, 0.0, anim_len)
				anim_player.play(clip_name)
				anim_player.seek(t_sec, true)
				anim_player.pause()
	else:
		var crouch_scale_y := 0.68 if action_id == ACT_CROUCH else 1.0
		pivot.scale = Vector3(facing_sign, crouch_scale_y, 1.0)

	# Emissive Cyber-Tells per docs/04-aaa-art-pipeline.md Rule 2 driven on Master Fighter Shader.
	var accent_mat: StandardMaterial3D = vis["accent_mat"]
	var body_mat: ShaderMaterial = vis["body_mat"]
	var shader_mats: Array = vis.get("shader_mats", [])
	var base_accent: Color = vis["base_accent"]

	var tell_overclock := 0.0
	var tell_breach_arc := 0.0
	var tell_meltdown := 0.0
	var tell_unblockable := 0.0
	var action_name_lower := str(fighter.get("action_name", "")).to_lower()

	if in_lockout or in_meltdown:
		tell_meltdown = 1.0
		var flicker := 0.65 + 0.35 * sin(_visual_time * 32.0)
		var crimson := Color(1.0, 0.12, 0.14, 1.0)
		accent_mat.albedo_color = crimson
		accent_mat.emission = crimson
		accent_mat.emission_energy_multiplier = 2.6 * flicker
	elif action_id == ACT_BREACH_IMPACT:
		tell_breach_arc = 1.0
		var white_gold := Color(1.0, 0.94, 0.62, 1.0)
		accent_mat.albedo_color = white_gold
		accent_mat.emission = white_gold
		accent_mat.emission_energy_multiplier = 3.2
	elif action_id == ACT_SURGE_DASH or action_id == 1021 or action_id == 1024 or action_name_lower.contains("piston_upper") or bool(fighter.get("force_overclock_tell", false)):
		tell_overclock = 1.0
		var sodium := Color(1.0, 0.42, 0.04, 1.0)
		accent_mat.albedo_color = sodium
		accent_mat.emission = sodium
		accent_mat.emission_energy_multiplier = 2.8
	elif action_id == ACT_KINETIC_GUARD or action_id == ACT_PERFECT_DEFLECT or action_id == ACT_THROW_STARTUP:
		tell_unblockable = 1.0
		var cyan := Color(0.0, 0.94, 1.0, 1.0)
		accent_mat.albedo_color = cyan
		accent_mat.emission = cyan
		accent_mat.emission_energy_multiplier = 2.6
	else:
		accent_mat.albedo_color = base_accent
		accent_mat.emission = base_accent
		accent_mat.emission_energy_multiplier = 2.0

	if not shader_mats.is_empty():
		for sm_var in shader_mats:
			if sm_var is ShaderMaterial:
				var sm := sm_var as ShaderMaterial
				sm.set_shader_parameter("wetness", stage_surface_wetness)
				sm.set_shader_parameter("tell_overclock", tell_overclock)
				sm.set_shader_parameter("tell_breach_arc", tell_breach_arc)
				sm.set_shader_parameter("tell_meltdown", tell_meltdown)
				sm.set_shader_parameter("tell_unblockable", tell_unblockable)
	elif body_mat != null:
		body_mat.set_shader_parameter("wetness", stage_surface_wetness)
		body_mat.set_shader_parameter("tell_overclock", tell_overclock)
		body_mat.set_shader_parameter("tell_breach_arc", tell_breach_arc)
		body_mat.set_shader_parameter("tell_meltdown", tell_meltdown)
		body_mat.set_shader_parameter("tell_unblockable", tell_unblockable)

	if kinetic_vfx != null:
		var hitboxes: Array = fighter.get("active_hitboxes", [])
		var radius := float(vis.get("radius", 0.36))
		var height := float(vis.get("height", 1.80))
		kinetic_vfx.update_fighter_kinetics(
			slot_index,
			world_pos,
			facing_sign,
			radius,
			height,
			action_id,
			not hitboxes.is_empty(),
			in_lockout or in_meltdown,
			tell_overclock > 0.5
		)

func _spawn_vfx_events(vfx_events: Array) -> void:
	if kinetic_vfx != null:
		kinetic_vfx.dispatch_vfx_events(vfx_events)
		return
	if vfx_layer == null:
		return
	for evt_var in vfx_events:
		if not (evt_var is Dictionary):
			continue
		var evt: Dictionary = evt_var
		var effect_name := str(evt.get("effect_id", "None"))
		if effect_name == "None":
			continue

		var loc_world := Vector2.ZERO
		if evt.has("location_world") and evt["location_world"] is Vector2:
			loc_world = evt["location_world"]
		elif evt.has("location") and evt["location"] is Dictionary:
			var l: Dictionary = evt["location"]
			loc_world = Vector2(float(l.get("x", 0)) / FIXED_ONE, float(l.get("y", 0)) / FIXED_ONE)

		var color := _vfx_color(effect_name)
		var mesh := SphereMesh.new()
		mesh.radius = 0.18
		mesh.height = 0.36
		var mat := StandardMaterial3D.new()
		mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		mat.albedo_color = color
		mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA

		var node := MeshInstance3D.new()
		node.mesh = mesh
		node.material_override = mat
		node.position = Vector3(loc_world.x, loc_world.y, 0.35)
		vfx_layer.add_child(node)
		_active_vfx_bursts.append({
			"node": node,
			"mat": mat,
			"age": 0.0,
			"lifetime": 0.24,
			"base_color": color,
		})

func _step_vfx_bursts(delta: float) -> void:
	var idx := _active_vfx_bursts.size() - 1
	while idx >= 0:
		var burst: Dictionary = _active_vfx_bursts[idx]
		burst["age"] = float(burst["age"]) + delta
		var t := float(burst["age"]) / float(burst["lifetime"])
		var node: MeshInstance3D = burst["node"]
		if t >= 1.0 or not is_instance_valid(node):
			if is_instance_valid(node):
				node.queue_free()
			_active_vfx_bursts.remove_at(idx)
		else:
			var s := lerpf(0.6, 2.4, t)
			node.scale = Vector3(s, s, s)
			var mat: StandardMaterial3D = burst["mat"]
			var c: Color = burst["base_color"]
			mat.albedo_color = Color(c.r, c.g, c.b, 1.0 - t)
		idx -= 1

static func _vfx_color(effect_name: String) -> Color:
	match effect_name:
		"HitSparkHeavy", "MeltdownSteamVent":
			return Color(1.0, 0.22, 0.16, 0.9)
		"HitSparkMedium", "OverclockFlash":
			return Color(1.0, 0.68, 0.18, 0.9)
		"BreachImpactArc":
			return Color(1.0, 0.96, 0.65, 0.95)
		"KineticGuardBarrier", "PerfectDeflectBurst", "BlockSpark":
			return Color(0.24, 0.92, 1.0, 0.9)
		_:
			return Color(1.0, 0.85, 0.55, 0.85)

func _resolve_super_camera_hook(snapshot: Dictionary, p1_pos: Vector2, p2_pos: Vector2) -> Dictionary:
	var bridge_hook: Variant = snapshot.get("super_camera_hook", null)
	if bridge_hook is Dictionary and bool(bridge_hook.get("active", false)):
		return bridge_hook

	var super_level := 0
	var cue_pos := Vector2.ZERO
	var has_cue_pos := false
	var sfx_events: Array = snapshot.get("sfx_events", [])
	for evt_var in sfx_events:
		if not (evt_var is Dictionary):
			continue
		var cue := str(evt_var.get("sound_cue_id", "None"))
		var lvl := 0
		if cue == "SuperActivateL3":
			lvl = 3
		elif cue == "SuperActivateL2":
			lvl = 2
		elif cue == "SuperActivateL1":
			lvl = 1
		if lvl > super_level:
			super_level = lvl
			if evt_var.has("location_world") and evt_var["location_world"] is Vector2:
				cue_pos = evt_var["location_world"]
				has_cue_pos = true
			elif evt_var.has("location") and evt_var["location"] is Dictionary:
				var loc: Dictionary = evt_var["location"]
				cue_pos = Vector2(float(loc.get("x", 0)) / FIXED_ONE, float(loc.get("y", 0)) / FIXED_ONE)
				has_cue_pos = true

	if super_level <= 0:
		return {"active": false, "super_level": 0}

	var fighters: Array = snapshot.get("fighters", [])
	var slot := 0
	if has_cue_pos and p2_pos.distance_squared_to(cue_pos) + 0.001 < p1_pos.distance_squared_to(cue_pos):
		slot = 1
	var attacker: Dictionary = fighters[slot] if slot < fighters.size() else {}
	var hp := int(attacker.get("hp", 10000))
	var max_hp := int(attacker.get("max_hp", 10000))
	var is_crit := super_level >= 3 and hp > 0 and max_hp > 0 and (hp * 4) <= max_hp
	return {
		"active": true,
		"super_level": super_level,
		"is_flatline": super_level >= 3,
		"is_critical_flatline": is_crit,
		"attacker_slot": slot,
		"attacker_position_world": p1_pos if slot == 0 else p2_pos,
		"defender_position_world": p2_pos if slot == 0 else p1_pos,
		"facing_sign": _extract_facing_sign(attacker),
	}
