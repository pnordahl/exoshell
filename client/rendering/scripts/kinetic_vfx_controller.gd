extends Node3D
class_name ExoshellKineticVfxController

## WS4 Phase 3 Kinetic Impact, Coolant Burst, Trail3D Ribbon & Stepped Afterimage Controller.
## Drives Graphic Redline presentation cues strictly from immutable `FrameSnapshot` events:
## - `GPUParticles3D` directional hit-sparks, white nitrogen coolant bursts & cyan-teal biopolymer sprays
## - Continuous Meltdown coolant vent steam `GPUParticles3D` per fighter
## - Native Godot 4.8 `Trail3D` combat ribbons anchored to each fighter's strike limb
## - Stepped-pose *Edgerunners*-style Overclock afterimages (translucent orange -> cyan ghosts)

const FIXED_ONE := 65536.0
const AFTERIMAGE_LIFETIME := 0.26
const MAX_AFTERIMAGES := 14

var _afterimage_root: Node3D
var _particle_root: Node3D
var _active_afterimages: Array[Dictionary] = []
var _transient_particles: Array[Dictionary] = []
var _fighter_trails: Array[Node3D] = [null, null]
var _fighter_steam_vents: Array[GPUParticles3D] = [null, null]
var _afterimage_cooldown: Array[int] = [0, 0]

func _ready() -> void:
	_afterimage_root = Node3D.new()
	_afterimage_root.name = "SteppedAfterimages"
	add_child(_afterimage_root)

	_particle_root = Node3D.new()
	_particle_root.name = "KineticGpuParticles"
	add_child(_particle_root)

func _process(delta: float) -> void:
	_step_afterimages(delta)
	_step_transient_particles(delta)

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

	var puff_mesh := SphereMesh.new()
	puff_mesh.radius = 0.10
	puff_mesh.height = 0.20
	var puff_mat := StandardMaterial3D.new()
	puff_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	puff_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	puff_mat.albedo_color = Color(0.88, 0.94, 0.98, 0.52)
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

## Spawn a single stepped *Edgerunners*-style translucent afterimage silhouette (or multi-step trail for look-dev).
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

## Spawn directional GPUParticles3D hit-sparks, white nitrogen coolant bursts, and cyan-teal
## biopolymer coolant sprays from immutable `FrameSnapshot.vfx_events`.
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
		_spawn_gpu_burst(effect_name, Vector3(loc_world.x, loc_world.y, 0.35), dir_x)

func _spawn_gpu_burst(effect_name: String, pos: Vector3, dir_x: float) -> void:
	var burst := GPUParticles3D.new()
	burst.position = pos
	burst.one_shot = true
	burst.explosiveness = 0.92
	burst.local_coords = false

	var proc := ParticleProcessMaterial.new()
	var color := Color(1.0, 0.72, 0.22, 1.0)
	var count := 16
	var life := 0.26
	var speed_min := 3.5
	var speed_max := 8.5

	match effect_name:
		"HitSparkHeavy":
			color = Color(1.0, 0.28, 0.06, 1.0)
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
	proc.spread = 42.0
	proc.initial_velocity_min = speed_min
	proc.initial_velocity_max = speed_max
	proc.gravity = Vector3(0.0, -4.5 if effect_name != "MeltdownSteamVent" else 2.2, 0.0)
	proc.scale_min = 0.05
	proc.scale_max = 0.14
	proc.color = color
	burst.process_material = proc

	var spark_mesh := BoxMesh.new()
	spark_mesh.size = Vector3(0.18, 0.05, 0.05) if effect_name != "MeltdownSteamVent" else Vector3(0.16, 0.16, 0.16)
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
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
