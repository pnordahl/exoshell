shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, specular_schlick_ggx;

// EXOSHELL — Master "Graphic Redline" Forward+ Cel/PBR Hybrid Fighter Shader (WS4 / L3 Look-Dev)
// Implements docs/04-aaa-art-pipeline.md budgets (<= 180 base-pass instructions):
// - Tight 2-band cel termination matching keyframe-deck09-rainfall-v1.jpg graphic readability
// - Razor-sharp interior anime ink accent + camera-facing Fresnel rim-lighting (>= 3.0:1 contrast)
//   (paired with `graphic_redline_outline.gdshader` inverted-hull `next_pass` silhouette ink)
// - Packed albedo texture & base emissive support for L2.5/L3 glTF rigs (09 stencils & thermal coils)
// - Controlled Overclock / L3 Flatline tell energy preserving obsidian jacket & ceramic plate detail
// - Four standardized emissive cyber-tells driven from immutable FrameSnapshot state:
//     1. tell_overclock    -> Molten Sodium-Amber (#FF5A08)
//     2. tell_breach_arc   -> White-Gold Arc Lattice (#FFF4A8)
//     3. tell_meltdown     -> Flickering Crimson Warning Diodes (#FF161E)
//     4. tell_unblockable  -> Sharp Electric-Cyan Neural-Lock Ring (#00F0FF)

group_uniforms BaseMaterial;
uniform vec4 albedo_color : source_color = vec4(0.86, 0.87, 0.86, 1.0);
uniform sampler2D albedo_texture : source_color, hint_default_white;
uniform bool use_albedo_texture = false;
uniform sampler2D emission_texture : source_color, hint_default_black;
uniform bool use_emission_texture = false;
uniform float emission_texture_energy : hint_range(0.0, 8.0) = 2.6;
uniform sampler2D metallic_roughness_texture : hint_default_white;
uniform bool use_metallic_roughness_texture = false;
uniform vec4 accent_color : source_color = vec4(1.0, 0.23, 0.04, 1.0);
uniform vec4 base_emission_color : source_color = vec4(0.0, 0.0, 0.0, 1.0);
uniform float base_emission_energy : hint_range(0.0, 8.0) = 0.0;
uniform float metallic_value : hint_range(0.0, 1.0) = 0.32;
uniform float roughness_value : hint_range(0.05, 1.0) = 0.38;
uniform float emissive_base_boost : hint_range(0.0, 2.0) = 0.20;

group_uniforms DualShadowRamp;
uniform float shadow_ramp_primary_threshold : hint_range(0.0, 1.0) = 0.42;
uniform float shadow_ramp_secondary_threshold : hint_range(0.0, 1.0) = 0.14;
uniform float shadow_ramp_softness : hint_range(0.005, 0.2) = 0.018;
uniform vec3 shadow_tint_primary : source_color = vec3(0.42, 0.47, 0.56);
uniform vec3 shadow_tint_secondary : source_color = vec3(0.16, 0.20, 0.27);

group_uniforms SilhouetteRim;
uniform vec3 fresnel_rim_color : source_color = vec3(0.25, 0.94, 1.0);
uniform float fresnel_rim_power : hint_range(0.5, 6.0) = 2.45;
uniform float fresnel_rim_strength : hint_range(0.0, 4.0) = 1.65;
uniform float edge_ink_strength : hint_range(0.0, 1.0) = 0.48;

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
	vec3 sampled_col = use_albedo_texture ? texture(albedo_texture, UV).rgb : albedo_color.rgb;
	vec3 mr_sample = use_metallic_roughness_texture ? texture(metallic_roughness_texture, UV).rgb : vec3(1.0, 1.0, 0.0);
	float mat_rough = use_metallic_roughness_texture ? clamp(mr_sample.g * roughness_value, 0.10, 0.92) : roughness_value;
	float mat_metal = use_metallic_roughness_texture ? clamp(mr_sample.b * 0.55, metallic_value, 0.62) : metallic_value;
	float eff_rough = mix(mat_rough, wet_roughness, wetness);
	float ndv = clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0);
	float fresnel = pow(1.0 - ndv, fresnel_rim_power);

	// Crisp hand-drawn anime ink band just inside the silhouette rim.
	float ink_band = smoothstep(0.16, 0.24, ndv) * (1.0 - smoothstep(0.24, 0.36, ndv));
	vec3 base_albedo = sampled_col * (1.0 - ink_band * edge_ink_strength);

	ALBEDO = base_albedo;
	METALLIC = mat_metal;
	ROUGHNESS = eff_rough;
	SPECULAR = clamp(0.5 + wetness * wet_specular_boost * 0.45, 0.0, 1.0);

	// Base silhouette separation rim + auto-extracted HDR emissive mask (or chroma fallback) + part emissives.
	vec3 rim_glow = fresnel_rim_color * fresnel * fresnel_rim_strength;
	vec3 mask_glow = use_emission_texture ? texture(emission_texture, UV).rgb * emission_texture_energy : vec3(0.0);
	float chroma = max(sampled_col.r, max(sampled_col.g, sampled_col.b)) - min(sampled_col.r, min(sampled_col.g, sampled_col.b));
	vec3 baked_neon = (use_albedo_texture && !use_emission_texture) ? sampled_col * smoothstep(0.18, 0.45, chroma) * 1.45 : vec3(0.0);
	vec3 emission_accum = base_albedo * emissive_base_boost + mask_glow + baked_neon + rim_glow + base_emission_color.rgb * base_emission_energy;

	// Tell 1: Overclock / EX / L3 Flatline — Focused Molten Sodium-Amber rim & coil pulse
	// (avoids washing out obsidian techwear & bone-white ceramic plates into overexposed white).
	if (tell_overclock > 0.001) {
		float coil_band = 0.35 + 0.35 * sin(v_local_pos.y * 16.0 - TIME * 14.0);
		vec3 sodium_amber = vec3(1.0, 0.32, 0.02);
		emission_accum += sodium_amber * tell_overclock * (0.14 + coil_band * 0.22 + fresnel * 0.82);
	}

	// Tell 2: Breach Impact (Armored Heavy) — White-Gold electrical arc lattice.
	if (tell_breach_arc > 0.001) {
		float diag_a = abs(fract((v_local_pos.x + v_local_pos.y) * 5.0 + TIME * 2.8) - 0.5);
		float diag_b = abs(fract((v_local_pos.x - v_local_pos.y) * 5.0 - TIME * 2.4) - 0.5);
		float lattice = max(1.0 - smoothstep(0.0, 0.08, diag_a), 1.0 - smoothstep(0.0, 0.08, diag_b));
		vec3 white_gold = vec3(1.0, 0.94, 0.62);
		emission_accum += white_gold * tell_breach_arc * (0.35 + lattice * 2.0 + fresnel * 0.85);
	}

	// Tell 3: Thermal Meltdown (Burnout) — Flickering Crimson warning diodes.
	if (tell_meltdown > 0.001) {
		float flicker = 0.55 + 0.45 * sin(TIME * 34.0);
		float diode_grid = step(0.68, fract(v_local_pos.y * 6.0 + TIME * 1.5));
		vec3 crimson = vec3(1.0, 0.09, 0.12);
		emission_accum += crimson * tell_meltdown * flicker * (0.55 + diode_grid * 1.35 + fresnel * 1.0);
	}

	// Tell 4: Unblockable / Command Grab — Sharp Electric-Cyan neural-lock ring.
	if (tell_unblockable > 0.001) {
		float scan_y = fract(TIME * 2.2) * 1.9 - 0.95;
		float ring = 1.0 - smoothstep(0.0, 0.09, abs(v_local_pos.y - scan_y));
		vec3 electric_cyan = vec3(0.0, 0.94, 1.0);
		emission_accum += electric_cyan * tell_unblockable * (0.35 + ring * 2.4 + fresnel * 1.25);
	}

	EMISSION = emission_accum;
}

void light() {
	// Tight 2-band Graphic Redline cel termination (normalize Godot 4 LIGHT_COLOR by PI to preserve obsidian & white albedo).
	vec3 norm_light = LIGHT_COLOR * 0.31831;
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
	DIFFUSE_LIGHT += ALBEDO * norm_light * ramp_col * 0.95;

	// Controlled wet-surface cel specular highlight (matte fabric stays deep obsidian; metal plates catch crisp highlights).
	vec3 half_vec = normalize(VIEW + LIGHT);
	float ndh = max(dot(NORMAL, half_vec), 0.0);
	float spec_pow = mix(36.0, 112.0, wetness);
	float spec_lobe = smoothstep(0.52, 0.74, pow(ndh, spec_pow));
	float spec_strength = mix(0.14, 0.14 + wet_specular_boost * 0.42, wetness) * mix(0.28, 1.0, metallic_value);
	SPECULAR_LIGHT += norm_light * spec_lobe * spec_strength * ATTENUATION * band_secondary;
}
