shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, specular_schlick_ggx;

// EXOSHELL — DECK 09 // RAINFALL Wet Steel Mesh Grating Shader (WS4 / Track A)
// Dark wet steel mesh grating (#0E1116), metallic 0.75, puddle roughness 0.12-0.22
// for Forward+ SSR reflections, and animated raindrop ripple normal perturbation.

uniform vec3 base_steel_color : source_color = vec3(0.055, 0.067, 0.086); // #0E1116
uniform vec3 grate_void_color : source_color = vec3(0.018, 0.025, 0.036);
uniform vec3 subdeck_glow_color : source_color = vec3(0.0, 0.72, 0.88);
uniform float subdeck_glow_strength : hint_range(0.0, 2.0) = 0.22;
uniform float metallic_value : hint_range(0.0, 1.0) = 0.75;
uniform float puddle_roughness_min : hint_range(0.05, 0.30) = 0.12;
uniform float puddle_roughness_max : hint_range(0.10, 0.45) = 0.22;
uniform float grate_scale : hint_range(2.0, 40.0) = 18.0;
uniform float ripple_strength : hint_range(0.0, 1.5) = 0.55;
uniform float ripple_speed : hint_range(0.2, 6.0) = 2.6;

varying vec3 v_world_pos;

float hash21(vec2 p) {
	p = fract(p * vec2(123.34, 456.21));
	p += dot(p, p + 45.32);
	return fract(p.x * p.y);
}

float value_noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	float a = hash21(i);
	float b = hash21(i + vec2(1.0, 0.0));
	float c = hash21(i + vec2(0.0, 1.0));
	float d = hash21(i + vec2(1.0, 1.0));
	return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

vec2 rain_ripple_grad(vec2 uv, float t) {
	vec2 cell = floor(uv);
	vec2 local = fract(uv) - 0.5;
	vec2 grad = vec2(0.0);
	for (int dy = -1; dy <= 1; dy++) {
		for (int dx = -1; dx <= 1; dx++) {
			vec2 nb = cell + vec2(float(dx), float(dy));
			float rnd = hash21(nb);
			vec2 center = vec2(hash21(nb + 17.3), hash21(nb + 41.9)) - 0.5;
			vec2 diff = local - vec2(float(dx), float(dy)) - center * 0.65;
			float dist = length(diff);
			float phase = fract(t * 0.55 + rnd);
			float radius = phase * 0.68;
			float ring = exp(-abs(dist - radius) * 26.0) * (1.0 - phase);
			float wave = sin((dist - radius) * 52.0) * ring;
			grad += normalize(diff + vec2(0.0001)) * wave;
		}
	}
	return grad;
}

void vertex() {
	v_world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	// Interlocking rectangular industrial steel mesh grating
	vec2 g_uv = v_world_pos.xz * vec2(grate_scale * 0.55, grate_scale * 1.15);
	vec2 cell_f = abs(fract(g_uv) - 0.5);
	float bar_x = smoothstep(0.30, 0.37, cell_f.x);
	float bar_z = smoothstep(0.28, 0.36, cell_f.y);
	float is_steel = clamp(max(bar_x, bar_z), 0.0, 1.0);

	// Broad structural panel seams every 3.0 meters
	vec2 seam_f = abs(fract(v_world_pos.xz * 0.3333) - 0.5);
	float structural_beam = clamp(max(smoothstep(0.45, 0.48, seam_f.x), smoothstep(0.45, 0.48, seam_f.y)), 0.0, 1.0);
	is_steel = max(is_steel, structural_beam);

	// Organic rain puddle distribution across the deck
	float puddle_n = value_noise(v_world_pos.xz * 0.55) * 0.65 + value_noise(v_world_pos.xz * 1.45) * 0.35;
	float puddle_mask = smoothstep(0.32, 0.72, puddle_n);

	// Animated concentric raindrop ripples across wet surfaces & puddles
	vec2 r_grad = rain_ripple_grad(v_world_pos.xz * 1.85, TIME * ripple_speed);
	vec2 grate_grad = vec2(
		(smoothstep(0.28, 0.34, cell_f.x) - smoothstep(0.34, 0.40, cell_f.x)) * sign(fract(g_uv.x) - 0.5),
		(smoothstep(0.26, 0.33, cell_f.y) - smoothstep(0.33, 0.40, cell_f.y)) * sign(fract(g_uv.y) - 0.5)
	);
	vec2 combined_n = grate_grad * 0.25 + r_grad * ripple_strength * (0.35 + 0.65 * puddle_mask);
	vec3 tangent_n = normalize(vec3(combined_n.x, combined_n.y, 1.0));
	NORMAL_MAP = tangent_n * 0.5 + 0.5;
	NORMAL_MAP_DEPTH = 0.85;

	vec3 steel_col = mix(base_steel_color * 0.82, base_steel_color * 1.18, structural_beam);
	ALBEDO = mix(grate_void_color, steel_col, is_steel);
	METALLIC = mix(metallic_value * 0.55, metallic_value, is_steel);
	// Puddles sit in [0.12, 0.22] roughness for crisp Forward+ SSR reflections
	ROUGHNESS = mix(puddle_roughness_max, puddle_roughness_min, puddle_mask);
	SPECULAR = 0.85;

	// Subtle sub-deck cyan/orange telemetry glow peeking through grating slots
	float hole_mask = 1.0 - is_steel;
	float center_fade = exp(-abs(v_world_pos.z) * 0.35);
	EMISSION = subdeck_glow_color * hole_mask * subdeck_glow_strength * center_fade;
}
