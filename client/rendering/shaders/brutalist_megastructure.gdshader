shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, specular_schlick_ggx;

// EXOSHELL — DECK 09 // RAINFALL Brutalist Megastructure Facade Shader (L3 Look-Dev)
// Procedural rain-streaked neo-noir tower architecture:
// - Brutalist concrete panel seams & structural floor slabs
// - Deterministic lit industrial window grids (cool cyan-slate & warm amber accents)
// - Animated vertical rain streaks & damp wet-concrete specular sheen
// - Atmospheric depth & base-mist fog gradient preserving >= 3.0:1 fighter separation

uniform vec3 concrete_base_color : source_color = vec3(0.055, 0.068, 0.088);
uniform vec3 concrete_seam_color : source_color = vec3(0.022, 0.028, 0.038);
uniform vec3 window_cool_color : source_color = vec3(0.32, 0.72, 0.86);
uniform vec3 window_warm_color : source_color = vec3(0.92, 0.46, 0.14);
uniform vec3 fog_tint_color : source_color = vec3(0.048, 0.068, 0.092);
uniform float window_emission_strength : hint_range(0.0, 2.0) = 0.58;
uniform float window_density : hint_range(0.0, 1.0) = 0.34;
uniform float rain_streak_strength : hint_range(0.0, 1.0) = 0.36;
uniform float panel_scale : hint_range(0.2, 4.0) = 0.72;
uniform float tower_seed : hint_range(0.0, 50.0) = 1.0;

varying vec3 v_world_pos;
varying vec3 v_world_normal;

float hash21(vec2 p) {
	p = fract(p * vec2(127.1, 311.7) + tower_seed * 0.17);
	p += dot(p, p + 34.23);
	return fract(p.x * p.y);
}

void vertex() {
	v_world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	v_world_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}

void fragment() {
	// Triplanar-style horizontal facade coordinate for clean box tower mapping
	float horiz = abs(v_world_normal.x) > 0.5 ? v_world_pos.z : v_world_pos.x;
	float vert = v_world_pos.y;
	vec2 f_uv = vec2(horiz, vert) * panel_scale;

	// Brutalist precast concrete panel seams & horizontal slab ledges
	vec2 panel_f = abs(fract(f_uv * vec2(0.55, 0.42)) - 0.5);
	float seam_x = smoothstep(0.45, 0.49, panel_f.x);
	float seam_y = smoothstep(0.43, 0.48, panel_f.y);
	float seam_mask = clamp(max(seam_x, seam_y), 0.0, 1.0);

	// Subtle per-panel concrete tonal variation
	vec2 panel_id = floor(f_uv * vec2(0.55, 0.42));
	float panel_tone = 0.86 + 0.28 * hash21(panel_id);

	// Industrial slit window grid recessed inside each concrete bay
	vec2 win_grid = f_uv * vec2(2.2, 1.25);
	vec2 win_id = floor(win_grid);
	vec2 win_local = fract(win_grid);
	float win_box = step(0.16, win_local.x) * step(win_local.x, 0.84)
		* step(0.28, win_local.y) * step(win_local.y, 0.72);
	float win_rnd = hash21(win_id + vec2(11.3, 5.7));
	float floor_band = step(0.15, hash21(vec2(0.0, win_id.y)));
	float is_lit = step(1.0 - window_density, win_rnd) * floor_band * win_box;
	// Suppress windows on top roof faces and near the ground-level mist
	float is_wall = 1.0 - smoothstep(0.6, 0.85, abs(v_world_normal.y));
	float height_mask = smoothstep(1.2, 4.2, v_world_pos.y);
	is_lit *= is_wall * height_mask;

	// Mix mostly cool industrial cyan-slate windows with sparse warm sodium-amber bays
	float is_warm = step(0.84, hash21(win_id + vec2(29.1, 3.3)));
	vec3 win_col = mix(window_cool_color, window_warm_color, is_warm);
	// Slight interior mullion shading inside lit windows
	float win_shade = 0.72 + 0.28 * smoothstep(0.25, 0.75, win_local.y);

	// Vertical rain streaks running down wet concrete facades
	float streak_col = floor(horiz * 6.5);
	float streak_speed = 2.6 + hash21(vec2(streak_col, 7.1)) * 2.4;
	float streak_wave = fract(vert * 0.22 + TIME * streak_speed * 0.18 + hash21(vec2(streak_col, 2.9)));
	float streak_mask = smoothstep(0.76, 0.98, streak_wave) * is_wall * rain_streak_strength;

	// Atmospheric depth & base-mist fog gradient
	float depth_fog = clamp((-v_world_pos.z - 12.0) * 0.045, 0.0, 0.62);
	float base_mist = (1.0 - smoothstep(-1.0, 8.5, v_world_pos.y)) * 0.45;
	float fog_amt = clamp(max(depth_fog, base_mist), 0.0, 0.72);

	vec3 concrete_col = mix(concrete_base_color * panel_tone, concrete_seam_color, seam_mask);
	concrete_col = mix(concrete_col, fog_tint_color, fog_amt);

	ALBEDO = concrete_col;
	METALLIC = 0.18;
	ROUGHNESS = clamp(0.84 - streak_mask * 0.42 - seam_mask * 0.06, 0.26, 0.92);
	SPECULAR = 0.42 + streak_mask * 0.38;

	// Subtle rain-muted window glow so background stays atmospheric & never competes with fighters
	EMISSION = win_col * is_lit * win_shade * window_emission_strength * (1.0 - fog_amt * 0.65);
}
