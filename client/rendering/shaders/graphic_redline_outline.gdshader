shader_type spatial;
render_mode unshaded, cull_front, depth_draw_opaque, fog_disabled;

// EXOSHELL — Graphic Redline Inverted-Hull Anime Ink Outline Pass (L3 Look-Dev)
// Attached as `next_pass` on opaque fighter surfaces for crisp, keyframe-faithful
// black anime ink edge silhouettes with screen-consistent thickness.

uniform vec4 outline_color : source_color = vec4(0.025, 0.030, 0.042, 1.0);
uniform float outline_width : hint_range(0.001, 0.03) = 0.0065;
uniform float distance_scale : hint_range(0.0, 0.004) = 0.00085;
uniform float max_outline_width : hint_range(0.002, 0.04) = 0.015;

void vertex() {
	vec3 world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float cam_dist = length(CAMERA_POSITION_WORLD - world_pos);
	float extrude = clamp(outline_width + cam_dist * distance_scale, outline_width, max_outline_width);
	VERTEX += normalize(NORMAL) * extrude;
}

void fragment() {
	ALBEDO = outline_color.rgb;
}
