shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, specular_schlick_ggx;

// EXOSHELL — Master "Graphic Redline" Forward+ Cel/PBR Hybrid Fighter Shader (WS4 / Phase 3)
// Implements docs/04-aaa-art-pipeline.md budgets (<= 180 base-pass instructions):
// - Dual shadow-ramp cel termination with crisp graphic readability
// - Camera-facing Fresnel rim-lighting for >= 3.0:1 silhouette separation
// - Rain-slicked wet specular response for DECK 09 // RAINFALL
// - Four standardized emissive cyber-tells driven from immutable FrameSnapshot state:
//     1. tell_overclock    -> Molten Sodium-Amber (#FF5A08)
//     2. tell_breach_arc   -> White-Gold Arc Lattice (#FFF4A8)
//     3. tell_meltdown     -> Flickering Crimson Warning Diodes (#FF161E)
//     4. tell_unblockable  -> Sharp Electric-Cyan Neural-Lock Ring (#00F0FF)

group_uniforms BaseMaterial;
uniform vec4 albedo_color : source_color = vec4(0.86, 0.87, 0.86, 1.0);
uniform vec4 accent_color : source_color = vec4(1.0, 0.23, 0.04, 1.0);
uniform float metallic_value : hint_range(0.0, 1.0) = 0.32;
uniform float roughness_value : hint_range(0.05, 1.0) = 0.38;
uniform float emissive_base_boost : hint_range(0.0, 2.0) = 0.24;

group_uniforms DualShadowRamp;
uniform float shadow_ramp_primary_threshold : hint_range(0.0, 1.0) = 0.46;
uniform float shadow_ramp_secondary_threshold : hint_range(0.0, 1.0) = 0.16;
uniform float shadow_ramp_softness : hint_range(0.005, 0.2) = 0.045;
uniform vec3 shadow_tint_primary : source_color = vec3(0.46, 0.50, 0.58);
uniform vec3 shadow_tint_secondary : source_color = vec3(0.18, 0.21, 0.28);

group_uniforms SilhouetteRim;
uniform vec3 fresnel_rim_color : source_color = vec3(0.25, 0.94, 1.0);
uniform float fresnel_rim_power : hint_range(0.5, 6.0) = 2.4;
uniform float fresnel_rim_strength : hint_range(0.0, 4.0) = 1.65;
uniform float edge_ink_strength : hint_range(0.0, 1.0) = 0.22;

group_uniforms WetSpecular;
uniform float wetness : hint_range(0.0, 1.0) = 0.65;
uniform float wet_roughness : hint_range(0.04, 0.4) = 0.12;
uniform float wet_specular_boost : hint_range(0.0, 1.0) = 0.85;

group_uniforms CyberTells;
uniform float tell_overclock : hint_range(0.0, 1.0) = 0.0;
uniform float tell_breach_arc : hint_range(0.0, 1.0) = 0.0;
uniform float tell_meltdown : hint_range(0.0, 1.0) = 0.0;
uniform float tell_unblockable : hint_range(0.0, 1.0) = 0.0;

varying vec3 v_local_pos;

void vertex() {
	v_local_pos = VERTEX;
}

void fragment() {
	// Graphic Redline surface response: wet polymer / ceramic bone-white contrast.
	float eff_rough = mix(roughness_value, wet_roughness, wetness);
	float ndv = clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0);
	float fresnel = pow(1.0 - ndv, fresnel_rim_power);

	// Crisp hand-drawn edge-ink band just inside the bright silhouette rim.
	float ink_band = smoothstep(0.24, 0.34, ndv) * (1.0 - smoothstep(0.34, 0.48, ndv));
	vec3 base_albedo = albedo_color.rgb * (1.0 - ink_band * edge_ink_strength);

	ALBEDO = base_albedo;
	METALLIC = metallic_value;
	ROUGHNESS = eff_rough;
	SPECULAR = clamp(0.5 + wetness * wet_specular_boost * 0.45, 0.0, 1.0);

	// Base silhouette separation rim + subtle self-illumination floor (Rule 1 >= 3.0:1).
	vec3 rim_glow = fresnel_rim_color * fresnel * fresnel_rim_strength;
	vec3 emission_accum = base_albedo * emissive_base_boost + rim_glow;

	// Tell 1: Overclock / EX Startup — Molten Sodium-Amber pulsing thermal coils.
	if (tell_overclock > 0.001) {
		float coil_band = 0.55 + 0.45 * sin(v_local_pos.y * 16.0 - TIME * 14.0);
		vec3 sodium_amber = vec3(1.0, 0.40, 0.04);
		emission_accum += sodium_amber * tell_overclock * (0.95 + coil_band * 1.15 + fresnel * 1.2);
	}

	// Tell 2: Breach Impact (Armored Heavy) — White-Gold electrical arc lattice.
	if (tell_breach_arc > 0.001) {
		float diag_a = abs(fract((v_local_pos.x + v_local_pos.y) * 5.0 + TIME * 2.8) - 0.5);
		float diag_b = abs(fract((v_local_pos.x - v_local_pos.y) * 5.0 - TIME * 2.4) - 0.5);
		float lattice = max(1.0 - smoothstep(0.0, 0.08, diag_a), 1.0 - smoothstep(0.0, 0.08, diag_b));
		vec3 white_gold = vec3(1.0, 0.94, 0.62);
		emission_accum += white_gold * tell_breach_arc * (0.45 + lattice * 2.4 + fresnel * 0.9);
	}

	// Tell 3: Thermal Meltdown (Burnout) — Flickering Crimson warning diodes.
	if (tell_meltdown > 0.001) {
		float flicker = 0.55 + 0.45 * sin(TIME * 34.0);
		float diode_grid = step(0.68, fract(v_local_pos.y * 6.0 + TIME * 1.5));
		vec3 crimson = vec3(1.0, 0.09, 0.12);
		emission_accum += crimson * tell_meltdown * flicker * (0.75 + diode_grid * 1.45 + fresnel * 1.1);
	}

	// Tell 4: Unblockable / Command Grab — Sharp Electric-Cyan neural-lock ring.
	if (tell_unblockable > 0.001) {
		float scan_y = fract(TIME * 2.2) * 1.9 - 0.95;
		float ring = 1.0 - smoothstep(0.0, 0.09, abs(v_local_pos.y - scan_y));
		vec3 electric_cyan = vec3(0.0, 0.94, 1.0);
		emission_accum += electric_cyan * tell_unblockable * (0.4 + ring * 2.8 + fresnel * 1.4);
	}

	EMISSION = emission_accum;
}

void light() {
	// Dual shadow-ramp cel termination (lit -> primary shadow band -> deep shadow band).
	float ndl = dot(NORMAL, LIGHT);
	float atten_ndl = ndl * ATTENUATION;
	float band_primary = smoothstep(
		shadow_ramp_primary_threshold - shadow_ramp_softness,
		shadow_ramp_primary_threshold + shadow_ramp_softness,
		atten_ndl
	);
	float band_secondary = smoothstep(
		shadow_ramp_secondary_threshold - shadow_ramp_softness,
		shadow_ramp_secondary_threshold + shadow_ramp_softness,
		atten_ndl
	);

	vec3 ramp_col = mix(shadow_tint_secondary, shadow_tint_primary, band_secondary);
	ramp_col = mix(ramp_col, vec3(1.0), band_primary);
	DIFFUSE_LIGHT += ALBEDO * LIGHT_COLOR * ramp_col * 0.92;

	// Crisp wet-surface specular highlight (GGX-inspired tight cel lobe).
	vec3 half_vec = normalize(VIEW + LIGHT);
	float ndh = max(dot(NORMAL, half_vec), 0.0);
	float spec_pow = mix(24.0, 96.0, wetness);
	float spec_lobe = smoothstep(0.35, 0.65, pow(ndh, spec_pow));
	float spec_strength = mix(0.22, 0.22 + wet_specular_boost * 0.65, wetness);
	SPECULAR_LIGHT += LIGHT_COLOR * spec_lobe * spec_strength * ATTENUATION * band_secondary;
}
