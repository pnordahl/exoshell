shader_type spatial;
render_mode blend_mix, depth_draw_never, cull_disabled, unshaded;

// EXOSHELL — Distant Translucent Swiss-Grid Holographic Telemetry Monolith Shader (WS4 / Track A)
// Clean Swiss-grid matrix, animated dual waveform graphs, stepped telemetry bars,
// and monospaced numeric readout blocks (zero gothic/religious iconography).
// Driven by round state: Round 1 (steady cyan), Round 2 (faster waveforms), Final Round (redline alert).

uniform vec3 primary_color : source_color = vec3(0.0, 0.86, 0.96);
uniform vec3 secondary_color : source_color = vec3(0.76, 0.95, 0.12);
uniform vec3 alert_color : source_color = vec3(1.0, 0.23, 0.04);
uniform float base_alpha : hint_range(0.05, 0.85) = 0.32;
uniform float waveform_speed : hint_range(0.2, 8.0) = 1.0;
uniform float alert_mode : hint_range(0.0, 1.0) = 0.0;
uniform float panel_seed : hint_range(0.0, 10.0) = 1.0;

float hash11(float p) {
	p = fract(p * 0.1031);
	p *= p + 33.33;
	return fract(p * (p + p));
}

void fragment() {
	vec2 uv = UV;
	float t = TIME * waveform_speed + panel_seed * 2.3;

	vec3 col_main = mix(primary_color, alert_color, alert_mode);
	vec3 col_accent = mix(secondary_color, vec3(1.0, 0.12, 0.14), alert_mode);

	// 1. Crisp Swiss coordinate grid (major + minor divisions)
	vec2 major_uv = abs(fract(uv * vec2(4.0, 6.0)) - 0.5);
	float major_grid = max(smoothstep(0.47, 0.495, major_uv.x), smoothstep(0.47, 0.495, major_uv.y));
	vec2 minor_uv = abs(fract(uv * vec2(16.0, 24.0)) - 0.5);
	float minor_grid = max(smoothstep(0.46, 0.495, minor_uv.x), smoothstep(0.46, 0.495, minor_uv.y)) * 0.30;

	// Outer Swiss frame border
	float frame_border = max(
		max(step(uv.x, 0.025), step(0.975, uv.x)),
		max(step(uv.y, 0.018), step(0.982, uv.y))
	);

	// 2. Dual animated waveform graph in upper telemetry pane (uv.y in 0.52..0.88)
	float wave_mask = step(0.52, uv.y) * step(uv.y, 0.88);
	float wy = (uv.y - 0.70) / 0.16;
	float w1 = 0.55 * sin(uv.x * 16.0 + t * 2.4) + 0.28 * cos(uv.x * 33.0 - t * 3.8);
	float w2 = 0.42 * cos(uv.x * 11.0 - t * 1.9 + 1.2) + 0.22 * sin(uv.x * 27.0 + t * 4.5);
	float line1 = (1.0 - smoothstep(0.03, 0.08, abs(wy - w1))) * wave_mask;
	float line2 = (1.0 - smoothstep(0.025, 0.07, abs(wy - w2))) * wave_mask;

	// 3. Stepped industrial telemetry bar graph in middle pane (uv.y in 0.24..0.48)
	float bar_pane = step(0.24, uv.y) * step(uv.y, 0.48);
	float col_idx = floor(uv.x * 12.0);
	float col_local = fract(uv.x * 12.0);
	float bar_h = 0.22 + 0.72 * fract(sin(col_idx * 12.7 + floor(t * 2.0) * 0.75 + panel_seed) * 437.5);
	float bar_fill = step(0.18, col_local) * step(col_local, 0.82) * step((uv.y - 0.24) / 0.24, bar_h) * bar_pane;

	// 4. Clean monospaced numeric readout / telemetry block strips at top & bottom
	float text_zone = step(0.90, uv.y) * step(uv.y, 0.96) + step(0.06, uv.y) * step(uv.y, 0.18);
	vec2 glyph_cell = floor(uv * vec2(28.0, 42.0));
	vec2 glyph_f = fract(uv * vec2(28.0, 42.0));
	float glyph_on = step(0.36, hash11(glyph_cell.x * 13.1 + glyph_cell.y * 7.7 + floor(t * 0.8)));
	float glyph_box = step(0.22, glyph_f.x) * step(glyph_f.x, 0.78) * step(0.24, glyph_f.y) * step(glyph_f.y, 0.76);
	float readouts = clamp(text_zone, 0.0, 1.0) * glyph_on * glyph_box;

	// Subtle horizontal CRT scanline modulation & Final Round alert pulse
	float scan = 0.84 + 0.16 * sin(uv.y * 240.0 + TIME * 6.0);
	float alert_pulse = mix(1.0, 0.72 + 0.38 * sin(TIME * 9.5), alert_mode);

	// 45-degree redline hazard header bar active in Final Round
	float hazard_band = step(0.89, uv.y) * step(uv.y, 0.96) * alert_mode;
	float hazard_stripe = step(0.5, fract((uv.x * 8.0 + uv.y * 4.0) + TIME * 0.5)) * hazard_band;

	float signal = clamp(frame_border * 0.85 + major_grid * 0.52 + minor_grid + line1 * 1.15 + bar_fill * 0.55 + readouts * 0.65, 0.0, 1.0);
	vec3 rgb = col_main * (0.14 + signal * 0.92) + col_accent * (line2 * 0.95 + hazard_stripe * 0.85);
	rgb *= scan * alert_pulse;

	// Vertical atmospheric fog attenuation toward bottom
	float fog_fade = smoothstep(0.0, 0.18, uv.y) * (1.0 - smoothstep(0.94, 1.0, uv.y) * 0.25);

	ALBEDO = rgb;
	ALPHA = clamp((base_alpha * 0.45 + signal * base_alpha * 1.25 + line1 * 0.35 + line2 * 0.30 + hazard_stripe * 0.35) * fog_fade, 0.0, 0.82);
}
