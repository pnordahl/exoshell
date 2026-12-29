extends Node3D
class_name ExoshellKineticVfxController

## WS4 Phase 3 / L3 Look-Dev Kinetic Impact, 2.5D Anime Starburst, Crescent Slash Arc,
## Coolant Burst, Trail3D Ribbon & Stepped Afterimage Controller.
## Drives Graphic Redline presentation cues strictly from immutable `FrameSnapshot` events:
## - Sharp 2.5D anime impact starbursts (white-core / cyan-volt or orange rimmed shockwave meshes)
## - Curved neon crescent slash arcs matching `docs/art/keyframe-deck09-rainfall-v1.jpg`
## - `GPUParticles3D` directional needle hit-sparks, white nitrogen coolant bursts & cyan-teal sprays
## - Continuous Meltdown coolant vent steam `GPUParticles3D` per fighter
## - Native Godot 4.8 `Trail3D` combat ribbons anchored to each fighter's strike limb
## - Stepped-pose *Edgerunners*-style Overclock afterimages (translucent orange -> cyan ghosts)

const FIXED_ONE := 65536.0
const AFTERIMAGE_LIFETIME := 0.26
const MAX_AFTERIMAGES := 14

var _afterimage_root: Node3D
var _particle_root: Node3D
var _impact_mesh_root: Node3D
var _active_afterimages: Array[Dictionary] = []
var _transient_particles: Array[Dictionary] = []
var _active_anime_impacts: Array[Dictionary] = []
var _fighter_trails: Array[Node3D] = [null, null]
var _fighter_steam_vents: Array[GPUParticles3D] = [null, null]
var _afterimage_cooldown: Array[int] = [0, 0]

var _cached_starburst_outer: ArrayMesh = null
var _cached_starburst_core: ArrayMesh = null
var _cached_crescent_outer: ArrayMesh = null
var _cached_crescent_core: ArrayMesh = null

func _ready() -> void:
	_afterimage_root = Node3D.new()
	_afterimage_root.name = "SteppedAfterimages"
	add_child(_afterimage_root)

	_particle_root = Node3D.new()
	_particle_root.name = "KineticGpuParticles"
	add_child(_particle_root)

	_impact_mesh_root = Node3D.new()
	_impact_mesh_root.name = "AnimeImpactMeshes"
	add_child(_impact_mesh_root)

	_cached_starburst_outer = _build_anime_starburst_mesh(12, 0.24, 0.92, 0.04)
	_cached_starburst_core = _build_anime_starburst_mesh(12, 0.14, 0.62, 0.08)
	_cached_crescent_outer = _build_crescent_slash_mesh(0.58, 0.92, -68.0, 68.0, 20)
	_cached_crescent_core = _build_crescent_slash_mesh(0.66, 0.82, -62.0, 62.0, 20)

func _process(delta: float) -> void:
	_step_afterimages(delta)
	_step_transient_particles(delta)
	_step_anime_impacts(delta)

## Attach native Godot 4.8 `Trail3D` combat ribbon and Meltdown coolant vent `GPUParticles3D`
## directly onto a fighter's rig pivot without modifying simulation state.
func bind_fighter_rig(slot_index: int, rig_pivot: Node3D, radius: float, height: float, accent_color: Color, rim_color: Color) -> void:
	var idx := clampi(slot_index, 0, 1)
	if rig_pivot == null:
		return

	# 1. Native Godot 4.8 Trail3D combat ribbon anchored at the fighter's striking limb.
	var trail_node: Node3D = null
	if ClassDB.class_exists(&"Trail3D"):
		var inst: Variant = ClassDB.instantiate(&"Trail3D")
		if inst is Node3D:
			trail_node = inst
			trail_node.name = "CombatRibbonTrail3D"
			trail_node.position = Vector3(radius * 1.15, height * 0.56, 0.22)
			trail_node.set("emitting", false)
			trail_node.set("lifetime", 0.18)
			trail_node.set("max_length", 3.2)
			trail_node.set("width", 0.26)
			trail_node.set("min_section_length", 0.04)
			trail_node.set("color", rim_color)

			var grad := Gradient.new()
			grad.offsets = PackedFloat32Array([0.0, 0.45, 1.0])
			grad.colors = PackedColorArray([
				Color(accent_color.r, accent_color.g, accent_color.b, 0.95),
				Color(rim_color.r, rim_color.g, rim_color.b, 0.80),
				Color(rim_color.r, rim_color.g, rim_color.b, 0.0),
			])
			trail_node.set("color_gradient", grad)

			var trail_mat := StandardMaterial3D.new()
			trail_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
			trail_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
			trail_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
			trail_mat.vertex_color_use_as_albedo = true
			trail_mat.emission_enabled = true
			trail_mat.emission = rim_color
			trail_mat.emission_energy_multiplier = 2.2
			trail_node.set("material", trail_mat)
			rig_pivot.add_child(trail_node)
	_fighter_trails[idx] = trail_node

	# 2. Continuous Thermal Meltdown white nitrogen coolant vent GPUParticles3D.
	var vent := GPUParticles3D.new()
	vent.name = "MeltdownCoolantVentParticles"
	vent.position = Vector3(-radius * 0.25, height * 0.72, 0.0)
	vent.amount = 24
	vent.lifetime = 0.55
	vent.emitting = false
	vent.one_shot = false
	vent.local_coords = false

	var vent_proc := ParticleProcessMaterial.new()
	vent_proc.direction = Vector3(-0.35, 1.0, 0.0)
	vent_proc.spread = 28.0
	vent_proc.initial_velocity_min = 1.4
	vent_proc.initial_velocity_max = 2.8
	vent_proc.gravity = Vector3(0.0, 1.6, 0.0)
	vent_proc.scale_min = 0.08
	vent_proc.scale_max = 0.22
	vent_proc.color = Color(0.88, 0.95, 1.0, 0.72)
	vent.process_material = vent_proc

	var puff_grad := Gradient.new()
	puff_grad.offsets = PackedFloat32Array([0.0, 0.45, 1.0])
	puff_grad.colors = PackedColorArray([
		Color(0.92, 0.96, 1.0, 0.45),
		Color(0.86, 0.93, 0.98, 0.22),
		Color(0.82, 0.90, 0.96, 0.0),
	])
	var puff_tex := GradientTexture2D.new()
	puff_tex.gradient = puff_grad
	puff_tex.width = 64
	puff_tex.height = 64
	puff_tex.fill = GradientTexture2D.FILL_RADIAL
	puff_tex.fill_from = Vector2(0.5, 0.5)
	puff_tex.fill_to = Vector2(1.0, 0.5)

	var puff_mesh := QuadMesh.new()
	puff_mesh.size = Vector2(0.32, 0.32)
	var puff_mat := StandardMaterial3D.new()
	puff_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	puff_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	puff_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	puff_mat.billboard_mode = BaseMaterial3D.BILLBOARD_PARTICLES
	puff_mat.billboard_keep_scale = true
	puff_mat.albedo_texture = puff_tex
	puff_mat.albedo_color = Color(0.90, 0.95, 1.0, 0.85)
	puff_mesh.material = puff_mat
	vent.draw_pass_1 = puff_mesh
	rig_pivot.add_child(vent)
	_fighter_steam_vents[idx] = vent

## Update continuous fighter combat ribbons, meltdown coolant vents, and stepped Overclock afterimages.
func update_fighter_kinetics(
	slot_index: int,
	world_pos: Vector2,
	facing_sign: float,
	radius: float,
	height: float,
	action_id: int,
	has_active_hitbox: bool,
	in_meltdown: bool,
	is_overclock_state: bool
) -> void:
	var idx := clampi(slot_index, 0, 1)

	var trail := _fighter_trails[idx]
	if trail != null and is_instance_valid(trail):
		var ribbon_on := has_active_hitbox or is_overclock_state or action_id >= 1000
		trail.set("emitting", ribbon_on)

	var vent := _fighter_steam_vents[idx]
	if vent != null and is_instance_valid(vent):
		vent.emitting = in_meltdown

	# Spawn stepped-pose Overclock afterimages every 3 ticks during Overclock / Surge Dash / Supers.
	if _afterimage_cooldown[idx] > 0:
		_afterimage_cooldown[idx] -= 1
	if is_overclock_state and _afterimage_cooldown[idx] == 0:
		spawn_stepped_afterimage(world_pos, facing_sign, radius, height, idx == 0)
		_afterimage_cooldown[idx] = 3

## Spawn a multi-step articulated *Edgerunners*-style Overclock afterimage trail by duplicating
## the fighter's live glTF rig at offset stepped positions/poses (Signal Orange -> Hyper Cyan).
func spawn_articulated_afterimage_trail(
	gltf_path: String,
	clip_name: String,
	step_frames: Array,
	world_pos: Vector2,
	facing_sign: float
) -> void:
	if _afterimage_root == null or gltf_path.is_empty() or not FileAccess.file_exists(gltf_path):
		return
	var colors: Array[Color] = [
		Color(1.0, 0.28, 0.04, 0.48),
		Color(1.0, 0.42, 0.08, 0.36),
		Color(0.0, 0.90, 1.0, 0.28),
	]
	for i in range(mini(step_frames.size(), colors.size())):
		var gltf_doc := GLTFDocument.new()
		var gltf_state := GLTFState.new()
		if gltf_doc.append_from_file(gltf_path, gltf_state) != OK:
			continue
		var ghost_scene: Node = gltf_doc.generate_scene(gltf_state)
		if not (ghost_scene is Node3D):
			if ghost_scene != null:
				ghost_scene.queue_free()
			continue
		var ghost_root := Node3D.new()
		var offset_x := -facing_sign * (0.42 + float(i) * 0.46)
		var offset_y := -0.08 * float(i + 1)
		ghost_root.position = Vector3(world_pos.x + offset_x, maxf(0.0, world_pos.y + offset_y), -0.09 * float(i + 1))
		ghost_root.rotation_degrees = Vector3(0.0, 0.0 if facing_sign >= 0.0 else 180.0, 0.0)
		ghost_root.add_child(ghost_scene)
		_afterimage_root.add_child(ghost_root)

		var ap := _find_anim_player_recursive(ghost_scene)
		if ap != null and ap.has_animation(clip_name):
			ap.play(clip_name)
			ap.seek(float(step_frames[i]) / 60.0, true)
			ap.pause()

		var ghost_col: Color = colors[i]
		var mat := StandardMaterial3D.new()
		mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
		mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
		mat.albedo_color = ghost_col
		_override_ghost_materials(ghost_scene, mat)

		_active_afterimages.append({
			"node": ghost_root,
			"mat": mat,
			"base_color": ghost_col,
			"age": 0.0,
			"lifetime": AFTERIMAGE_LIFETIME + 2.5,
		})

func _find_anim_player_recursive(node: Node) -> AnimationPlayer:
	if node is AnimationPlayer:
		return node as AnimationPlayer
	for child in node.get_children():
		var found := _find_anim_player_recursive(child)
		if found != null:
			return found
	return null

func _override_ghost_materials(node: Node, mat: Material) -> void:
	if node is MeshInstance3D:
		var mi := node as MeshInstance3D
		if mi.name.to_lower().contains("smear"):
			mi.visible = false
		else:
			mi.material_override = mat
	for child in node.get_children():
		_override_ghost_materials(child, mat)

## Spawn a single stepped *Edgerunners*-style translucent afterimage silhouette.
func spawn_stepped_afterimage(
	world_pos: Vector2,
	facing_sign: float,
	radius: float,
	height: float,
	is_p1_orange: bool = true,
	step_index: int = 0
) -> void:
	if _afterimage_root == null:
		return
	while _active_afterimages.size() >= MAX_AFTERIMAGES:
		var oldest: Dictionary = _active_afterimages.pop_front()
		var old_node: Node3D = oldest.get("node", null)
		if old_node != null and is_instance_valid(old_node):
			old_node.queue_free()

	var ghost_color := Color(1.0, 0.28, 0.05, 0.48) if (is_p1_orange and step_index == 0) else Color(0.0, 0.94, 1.0, 0.36)
	var ghost_root := Node3D.new()
	ghost_root.position = Vector3(world_pos.x - facing_sign * (0.28 + float(step_index) * 0.34), world_pos.y, -0.06 * float(step_index + 1))

	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.albedo_color = ghost_color
	mat.rim_enabled = true

	var cap := CapsuleMesh.new()
	cap.radius = radius * 0.96
	cap.height = height * 0.98
	cap.radial_segments = 16
	cap.rings = 6

	var mesh_node := MeshInstance3D.new()
	mesh_node.mesh = cap
	mesh_node.material_override = mat
	mesh_node.position = Vector3(0.0, height * 0.5, 0.0)
	ghost_root.add_child(mesh_node)

	_afterimage_root.add_child(ghost_root)
	_active_afterimages.append({
		"node": ghost_root,
		"mat": mat,
		"base_color": ghost_color,
		"age": 0.0,
		"lifetime": AFTERIMAGE_LIFETIME + float(step_index) * 0.06,
	})

## Spawn directional GPUParticles3D needle hit-sparks + 2.5D anime impact starbursts
## and curved neon crescent slash arcs from immutable `FrameSnapshot.vfx_events`.
func dispatch_vfx_events(vfx_events: Array) -> void:
	if _particle_root == null:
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

		var mirror := int(evt.get("mirror", 0)) != 0
		var dir_x := -1.0 if mirror else 1.0
		var world_pos3 := Vector3(loc_world.x, loc_world.y, 0.42)
		_spawn_gpu_burst(effect_name, world_pos3, dir_x)
		_spawn_anime_impact_mesh(effect_name, world_pos3, dir_x)

## Build a sharp 2.5D spiky anime impact starburst ArrayMesh (alternating long/short rays).
static func _build_anime_starburst_mesh(spikes: int, inner_r: float, outer_r: float, z_offset: float) -> ArrayMesh:
	var verts := PackedVector3Array()
	var total_pts := spikes * 2
	var center := Vector3(0.0, 0.0, z_offset)
	var ring: Array[Vector3] = []
	for i in range(total_pts):
		var ang := (float(i) / float(total_pts)) * TAU
		var r := inner_r
		if (i % 2) == 0:
			# Alternate major & minor anime impact spikes for kinetic asymmetry
			r = outer_r * (1.0 if (i % 4) == 0 else 0.72)
		ring.append(Vector3(cos(ang) * r, sin(ang) * r, z_offset))

	for i in range(total_pts):
		var a := ring[i]
		var b := ring[(i + 1) % total_pts]
		verts.append(center)
		verts.append(a)
		verts.append(b)

	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = verts
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh

## Build a curved neon crescent slash arc ArrayMesh (tapered ribbon matching keyframe center clash).
static func _build_crescent_slash_mesh(
	inner_r: float,
	outer_r: float,
	start_deg: float,
	end_deg: float,
	segments: int
) -> ArrayMesh:
	var verts := PackedVector3Array()
	var inner_pts: Array[Vector3] = []
	var outer_pts: Array[Vector3] = []
	for i in range(segments + 1):
		var u := float(i) / float(segments)
		var ang := deg_to_rad(lerpf(start_deg, end_deg, u))
		var taper := pow(sin(PI * u), 0.72)
		var r_in := lerpf(outer_r, inner_r, taper)
		var r_out := outer_r + 0.08 * taper
		inner_pts.append(Vector3(cos(ang) * r_in, sin(ang) * r_in, 0.0))
		outer_pts.append(Vector3(cos(ang) * r_out, sin(ang) * r_out, 0.0))

	for i in range(segments):
		var i0 := inner_pts[i]
		var i1 := inner_pts[i + 1]
		var o0 := outer_pts[i]
		var o1 := outer_pts[i + 1]
		verts.append(i0)
		verts.append(o0)
		verts.append(o1)
		verts.append(i0)
		verts.append(o1)
		verts.append(i1)

	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = verts
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh

func _make_unshaded_impact_mat(col: Color, additive: bool = true) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	m.blend_mode = BaseMaterial3D.BLEND_MODE_ADD if additive else BaseMaterial3D.BLEND_MODE_MIX
	m.cull_mode = BaseMaterial3D.CULL_DISABLED
	m.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	m.albedo_color = col
	return m

## Spawn sharp 2.5D anime impact starbursts & curved neon crescent slash arcs on impact events.
func _spawn_anime_impact_mesh(effect_name: String, pos: Vector3, dir_x: float) -> void:
	if _impact_mesh_root == null or _cached_starburst_outer == null:
		return

	var spawn_star := false
	var spawn_crescent := false
	var rim_col := Color(0.0, 0.94, 1.0, 0.95) # Hyper-cyan
	var core_col := Color(0.98, 1.0, 1.0, 0.98) # Crisp white anime core
	var slash_col := Color(0.83, 1.0, 0.0, 0.92) # Acid-volt accent
	var scale_mult := 1.0
	var life := 0.22

	match effect_name:
		"HitSparkHeavy":
			spawn_star = true
			spawn_crescent = true
			rim_col = Color(0.0, 0.94, 1.0, 0.95)
			slash_col = Color(0.83, 1.0, 0.0, 0.92)
			scale_mult = 1.25
			life = 0.26
		"HitSparkMedium":
			spawn_star = true
			spawn_crescent = true
			rim_col = Color(0.0, 0.92, 1.0, 0.90)
			slash_col = Color(0.0, 0.94, 1.0, 0.85)
			scale_mult = 0.92
			life = 0.20
		"BreachImpactArc":
			spawn_star = true
			spawn_crescent = true
			rim_col = Color(1.0, 0.92, 0.45, 0.96)
			slash_col = Color(1.0, 0.45, 0.05, 0.90)
			scale_mult = 1.32
			life = 0.28
		"OverclockFlash", "SuperFreezeFlare":
			spawn_star = true
			spawn_crescent = true
			rim_col = Color(1.0, 0.30, 0.04, 0.95)
			slash_col = Color(0.0, 0.94, 1.0, 0.92)
			scale_mult = 1.35
			life = 0.28
		"PerfectDeflectBurst", "KineticGuardBarrier", "BlockSpark":
			spawn_star = true
			spawn_crescent = false
			rim_col = Color(0.0, 0.94, 1.0, 0.95)
			scale_mult = 0.95
			life = 0.22
		_:
			return

	var root_fx := Node3D.new()
	root_fx.position = pos
	root_fx.scale = Vector3(dir_x * scale_mult, scale_mult, scale_mult)
	var mats: Array[Dictionary] = []

	if spawn_star:
		# Outer dark-ink backplate silhouette for keyframe graphic crispness
		var ink_mat := _make_unshaded_impact_mat(Color(0.02, 0.03, 0.05, 0.82), false)
		var ink_mi := MeshInstance3D.new()
		ink_mi.mesh = _cached_starburst_outer
		ink_mi.material_override = ink_mat
		ink_mi.scale = Vector3(1.10, 1.10, 1.0)
		ink_mi.position = Vector3(0.0, 0.0, -0.02)
		root_fx.add_child(ink_mi)
		mats.append({"mat": ink_mat, "base": Color(0.02, 0.03, 0.05, 0.82)})

		# Neon rim starburst
		var rim_mat := _make_unshaded_impact_mat(rim_col, true)
		var rim_mi := MeshInstance3D.new()
		rim_mi.mesh = _cached_starburst_outer
		rim_mi.material_override = rim_mat
		root_fx.add_child(rim_mi)
		mats.append({"mat": rim_mat, "base": rim_col})

		# Razor-sharp white anime core starburst
		var core_mat := _make_unshaded_impact_mat(core_col, false)
		var core_mi := MeshInstance3D.new()
		core_mi.mesh = _cached_starburst_core
		core_mi.material_override = core_mat
		core_mi.position = Vector3(0.0, 0.0, 0.03)
		root_fx.add_child(core_mi)
		mats.append({"mat": core_mat, "base": core_col})

	if spawn_crescent:
		# Outer neon crescent slash arc
		var arc_mat := _make_unshaded_impact_mat(slash_col, true)
		var arc_mi := MeshInstance3D.new()
		arc_mi.mesh = _cached_crescent_outer
		arc_mi.material_override = arc_mat
		arc_mi.position = Vector3(-0.18, 0.0, 0.05)
		arc_mi.rotation_degrees = Vector3(0.0, 0.0, 12.0)
		root_fx.add_child(arc_mi)
		mats.append({"mat": arc_mat, "base": slash_col})

		# Inner bright white-cyan crescent core
		var arc_core_mat := _make_unshaded_impact_mat(core_col, true)
		var arc_core_mi := MeshInstance3D.new()
		arc_core_mi.mesh = _cached_crescent_core
		arc_core_mi.material_override = arc_core_mat
		arc_core_mi.position = Vector3(-0.18, 0.0, 0.07)
		arc_core_mi.rotation_degrees = Vector3(0.0, 0.0, 12.0)
		root_fx.add_child(arc_core_mi)
		mats.append({"mat": arc_core_mat, "base": core_col})

	_impact_mesh_root.add_child(root_fx)
	_active_anime_impacts.append({
		"node": root_fx,
		"mats": mats,
		"base_scale": Vector3(dir_x * scale_mult, scale_mult, scale_mult),
		"age": 0.0,
		"lifetime": life,
	})

func _spawn_gpu_burst(effect_name: String, pos: Vector3, dir_x: float) -> void:
	var burst := GPUParticles3D.new()
	burst.position = pos
	burst.one_shot = true
	burst.explosiveness = 0.94
	burst.local_coords = false

	var proc := ParticleProcessMaterial.new()
	var color := Color(1.0, 0.72, 0.22, 1.0)
	var count := 16
	var life := 0.26
	var speed_min := 3.5
	var speed_max := 8.5

	match effect_name:
		"HitSparkHeavy":
			color = Color(0.0, 0.94, 1.0, 1.0) # Hyper-cyan/volt clash sparks
			count = 32
			life = 0.34
			speed_min = 5.5
			speed_max = 12.0
		"HitSparkMedium":
			color = Color(0.92, 0.96, 1.0, 0.95) # High-pressure white nitrogen coolant burst
			count = 22
			life = 0.30
			speed_min = 4.2
			speed_max = 9.2
		"HydraulicIchorSplatter":
			color = Color(0.0, 0.92, 0.88, 0.92) # Synthetic cyan-teal biopolymer coolant spray
			count = 28
			life = 0.38
			speed_min = 3.8
			speed_max = 9.5
		"BreachImpactArc":
			color = Color(1.0, 0.95, 0.62, 1.0) # White-gold electrical arc lattice burst
			count = 30
			life = 0.34
			speed_min = 5.0
			speed_max = 11.0
		"OverclockFlash", "SuperFreezeFlare":
			color = Color(1.0, 0.42, 0.04, 1.0) # Molten sodium-amber surge
			count = 36
			life = 0.38
			speed_min = 4.8
			speed_max = 11.5
		"PerfectDeflectBurst", "KineticGuardBarrier", "BlockSpark":
			color = Color(0.0, 0.94, 1.0, 1.0) # Electric-cyan deflect ring
			count = 24
			life = 0.28
			speed_min = 4.0
			speed_max = 9.0
		"MeltdownSteamVent":
			color = Color(0.90, 0.95, 1.0, 0.80) # Pressurized nitrogen vent
			count = 24
			life = 0.45
			speed_min = 2.0
			speed_max = 4.5
		_:
			color = Color(1.0, 0.84, 0.48, 0.95)

	burst.amount = count
	burst.lifetime = life
	proc.direction = Vector3(dir_x, 0.35, 0.1)
	proc.spread = 46.0
	proc.initial_velocity_min = speed_min
	proc.initial_velocity_max = speed_max
	proc.gravity = Vector3(0.0, -4.5 if effect_name != "MeltdownSteamVent" else 2.2, 0.0)
	proc.scale_min = 0.06
	proc.scale_max = 0.16
	proc.color = color
	burst.process_material = proc

	# Sharp tapered anime shard prism (replaces flat rectangular boxes)
	var spark_mesh: Mesh
	if effect_name == "MeltdownSteamVent":
		var quad := QuadMesh.new()
		quad.size = Vector2(0.24, 0.24)
		spark_mesh = quad
	else:
		var shard := PrismMesh.new()
		shard.size = Vector3(0.055, 0.32, 0.045)
		spark_mesh = shard
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD if effect_name != "MeltdownSteamVent" else BaseMaterial3D.BLEND_MODE_MIX
	mat.albedo_color = color
	spark_mesh.material = mat
	burst.draw_pass_1 = spark_mesh

	_particle_root.add_child(burst)
	burst.emitting = true
	_transient_particles.append({
		"node": burst,
		"age": 0.0,
		"lifetime": life + 0.18,
	})

func get_lookdev_status() -> Dictionary:
	return {
		"native_trail3d_available": ClassDB.class_exists(&"Trail3D"),
		"p1_trail_bound": _fighter_trails[0] != null and is_instance_valid(_fighter_trails[0]),
		"p2_trail_bound": _fighter_trails[1] != null and is_instance_valid(_fighter_trails[1]),
		"p1_coolant_vent_bound": _fighter_steam_vents[0] != null and is_instance_valid(_fighter_steam_vents[0]),
		"p2_coolant_vent_bound": _fighter_steam_vents[1] != null and is_instance_valid(_fighter_steam_vents[1]),
		"active_afterimages": _active_afterimages.size(),
		"active_gpu_bursts": _transient_particles.size(),
		"active_anime_impacts": _active_anime_impacts.size(),
	}

func _step_afterimages(delta: float) -> void:
	var i := _active_afterimages.size() - 1
	while i >= 0:
		var item: Dictionary = _active_afterimages[i]
		item["age"] = float(item["age"]) + delta
		var t := float(item["age"]) / float(item["lifetime"])
		var node: Node3D = item["node"]
		if t >= 1.0 or not is_instance_valid(node):
			if is_instance_valid(node):
				node.queue_free()
			_active_afterimages.remove_at(i)
		else:
			var mat: StandardMaterial3D = item["mat"]
			var c: Color = item["base_color"]
			mat.albedo_color = Color(c.r, c.g, c.b, c.a * (1.0 - t))
		i -= 1

func _step_transient_particles(delta: float) -> void:
	var i := _transient_particles.size() - 1
	while i >= 0:
		var item: Dictionary = _transient_particles[i]
		item["age"] = float(item["age"]) + delta
		var node: GPUParticles3D = item["node"]
		if float(item["age"]) >= float(item["lifetime"]) or not is_instance_valid(node):
			if is_instance_valid(node):
				node.queue_free()
			_transient_particles.remove_at(i)
		i -= 1

func _step_anime_impacts(delta: float) -> void:
	var i := _active_anime_impacts.size() - 1
	while i >= 0:
		var item: Dictionary = _active_anime_impacts[i]
		item["age"] = float(item["age"]) + delta
		var t := float(item["age"]) / float(item["lifetime"])
		var node: Node3D = item["node"]
		if t >= 1.0 or not is_instance_valid(node):
			if is_instance_valid(node):
				node.queue_free()
			_active_anime_impacts.remove_at(i)
		else:
			var pop := lerpf(0.88, 1.38, minf(1.0, t * 2.2))
			var bs: Vector3 = item["base_scale"]
			node.scale = Vector3(bs.x * pop, bs.y * pop, bs.z)
			var alpha_mul := clampf(1.0 - pow(t, 1.6), 0.0, 1.0)
			for entry_var in item["mats"]:
				var entry: Dictionary = entry_var
				var mat: StandardMaterial3D = entry["mat"]
				var c: Color = entry["base"]
				mat.albedo_color = Color(c.r, c.g, c.b, c.a * alpha_mul)
		i -= 1
