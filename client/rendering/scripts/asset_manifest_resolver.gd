extends RefCounted
class_name PenanceAssetManifest

## WS4 Asset Pipeline Abstraction (`AssetManifest` Indirection).
## Resolves fighter rigs and combat actions through `asset_manifest.json`
## supporting tiers `L0_GREYBOX` through `L4_FINAL` with `glTF 2.0` defaults.
## Guarantees mandatory `L0_GREYBOX` parametric capsule fallback whenever
## higher-tier art assets are absent — never hardcoding asset paths in combat code.

const TIER_ORDER := {
	"L0_GREYBOX": 0,
	"L1_PROXY_2D": 1,
	"L2_3D_BLOCKOUT": 2,
	"L3_AAA_RIG": 3,
	"L4_FINAL": 4,
}

const DEFAULT_MANIFEST_ROOT_REL := "../../data/fighters"
const DEFAULT_ASSET_ROOT_REL := "../.."

const FIGHTER_ID_TO_SLUG := {
	1: "vex-09",
	2: "sister-null",
	3: "kiln-4",
	4: "archivist-kane",
}

## Parametric L0_GREYBOX silhouette descriptors per fighter archetype
## (follows docs/04-aaa-art-pipeline.md Rule 3: Asymmetric Iconic Silhouettes).
const L0_PARAMETRIC_PROFILES := {
	"vex-09": {
		"display_name": "VEX-09",
		"capsule_radius": 0.36,
		"capsule_height": 1.80,
		"base_color": Color(0.20, 0.23, 0.29, 1.0),
		"accent_color": Color(0.98, 0.58, 0.14, 1.0),
		"rim_color": Color(0.32, 0.86, 1.0, 1.0),
		"silhouette_style": "piston_arm",
	},
	"sister-null": {
		"display_name": "SISTER NULL",
		"capsule_radius": 0.33,
		"capsule_height": 1.76,
		"base_color": Color(0.16, 0.17, 0.24, 1.0),
		"accent_color": Color(0.30, 0.90, 1.0, 1.0),
		"rim_color": Color(0.85, 0.92, 1.0, 1.0),
		"silhouette_style": "twin_blades",
	},
	"kiln-4": {
		"display_name": "KILN-4",
		"capsule_radius": 0.45,
		"capsule_height": 2.02,
		"base_color": Color(0.26, 0.20, 0.18, 1.0),
		"accent_color": Color(0.95, 0.36, 0.10, 1.0),
		"rim_color": Color(1.0, 0.68, 0.26, 1.0),
		"silhouette_style": "smokestacks",
	},
	"archivist-kane": {
		"display_name": "ARCHIVIST KANE",
		"capsule_radius": 0.35,
		"capsule_height": 1.88,
		"base_color": Color(0.20, 0.19, 0.26, 1.0),
		"accent_color": Color(0.76, 0.88, 1.0, 1.0),
		"rim_color": Color(0.55, 0.82, 1.0, 1.0),
		"silhouette_style": "servo_skulls",
	},
}

var _manifest_root_dir: String
var _asset_root_dir: String
var _manifest_cache: Dictionary = {}

func _init(manifest_root_rel: String = DEFAULT_MANIFEST_ROOT_REL, asset_root_rel: String = DEFAULT_ASSET_ROOT_REL) -> void:
	var project_root := ProjectSettings.globalize_path("res://")
	_manifest_root_dir = project_root.path_join(manifest_root_rel).simplify_path()
	_asset_root_dir = project_root.path_join(asset_root_rel).simplify_path()

static func slug_for_fighter_id(fighter_id: int) -> String:
	return str(FIGHTER_ID_TO_SLUG.get(fighter_id, "vex-09"))

## Canonical `AssetManifest::resolve(asset_id)` entry point.
## Accepted forms:
## - `"fighter:<slug>"` or `"<slug>"` -> resolves fighter rig asset
## - `"fighter:<slug>/action:<action_name>"` -> resolves action animation asset
func resolve(asset_id: String) -> Dictionary:
	var normalized := asset_id.strip_edges().to_lower()
	if normalized.contains("/action:"):
		var parts := normalized.split("/action:", false, 1)
		var fighter_part := parts[0].trim_prefix("fighter:")
		var action_part := parts[1]
		return resolve_action(fighter_part, action_part)
	var fighter_slug := normalized.trim_prefix("fighter:")
	return resolve_fighter_rig(fighter_slug)

func resolve_fighter_rig(fighter_slug: String) -> Dictionary:
	var slug := fighter_slug if L0_PARAMETRIC_PROFILES.has(fighter_slug) else "vex-09"
	var manifest := _load_manifest(slug)
	var declared_tier := str(manifest.get("tier", "L0_GREYBOX"))
	var fallback_tier := str(manifest.get("fallback_tier", "L0_GREYBOX"))
	var primary_format := str(manifest.get("primary_format", "glTF 2.0"))
	var declared_path := str(manifest.get("rig_mesh_path", ""))
	var absolute_path := _resolve_declared_asset_path(declared_path)

	var higher_tier_available := (
		int(TIER_ORDER.get(declared_tier, 0)) > 0
		and not absolute_path.is_empty()
		and FileAccess.file_exists(absolute_path)
	)
	var resolved_tier := declared_tier if higher_tier_available else fallback_tier
	var parametric: Dictionary = L0_PARAMETRIC_PROFILES.get(slug, L0_PARAMETRIC_PROFILES["vex-09"]).duplicate(true)

	return {
		"asset_id": "fighter:%s" % slug,
		"fighter_slug": slug,
		"manifest_loaded": not manifest.is_empty(),
		"manifest_tier": declared_tier,
		"resolved_tier": resolved_tier,
		"fallback_tier": fallback_tier,
		"primary_format": primary_format,
		"declared_asset_path": declared_path,
		"resolved_asset_path": absolute_path if higher_tier_available else "",
		"use_parametric_fallback": not higher_tier_available,
		"required_sockets": manifest.get("required_sockets", ["head_socket", "l_hand_socket", "r_hand_socket", "root_motion"]),
		"budgets": manifest.get("budgets", {}),
		"parametric": parametric,
	}

func resolve_action(fighter_slug: String, action_name: String) -> Dictionary:
	var slug := fighter_slug if L0_PARAMETRIC_PROFILES.has(fighter_slug) else "vex-09"
	var manifest := _load_manifest(slug)
	var declared_tier := str(manifest.get("tier", "L0_GREYBOX"))
	var fallback_tier := str(manifest.get("fallback_tier", "L0_GREYBOX"))
	var actions: Dictionary = manifest.get("actions", {})
	var action_entry: Dictionary = actions.get(action_name, {})
	var declared_path := str(action_entry.get("asset_path", ""))
	var absolute_path := _resolve_declared_asset_path(declared_path)

	var asset_ready := (
		int(TIER_ORDER.get(declared_tier, 0)) > 0
		and not absolute_path.is_empty()
		and FileAccess.file_exists(absolute_path)
	)

	return {
		"asset_id": "fighter:%s/action:%s" % [slug, action_name],
		"fighter_slug": slug,
		"action_name": action_name,
		"resolved_tier": declared_tier if asset_ready else fallback_tier,
		"declared_asset_path": declared_path,
		"resolved_asset_path": absolute_path if asset_ready else "",
		"use_parametric_fallback": not asset_ready,
		"blend_time": float(action_entry.get("blend_time", 0.0)),
		"root_motion": bool(action_entry.get("root_motion", false)),
		"stepped_fps": int(action_entry.get("stepped_fps", 60)),
	}

func _load_manifest(fighter_slug: String) -> Dictionary:
	if _manifest_cache.has(fighter_slug):
		return _manifest_cache[fighter_slug]

	var manifest_path := _manifest_root_dir.path_join(fighter_slug).path_join("asset_manifest.json")
	if not FileAccess.file_exists(manifest_path):
		_manifest_cache[fighter_slug] = {}
		return {}

	var raw := FileAccess.get_file_as_string(manifest_path)
	var parsed: Variant = JSON.parse_string(raw)
	if parsed is Dictionary:
		_manifest_cache[fighter_slug] = parsed
		return parsed

	_manifest_cache[fighter_slug] = {}
	return {}

func _resolve_declared_asset_path(declared_rel_path: String) -> String:
	if declared_rel_path.is_empty():
		return ""
	return _asset_root_dir.path_join(declared_rel_path).simplify_path()
