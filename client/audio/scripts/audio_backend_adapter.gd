extends Node
class_name ExoshellAudioBackendAdapter

## Swap-ready thin audio backend adapter interface for WS5 (`client/audio`).
## Wave 1 implementation: `ExoshellSfxBusAdapter` (Godot 4.8+ native AudioServer).
## Phase 2/3 swap targets: FMOD Studio or Wwise subclasses overriding trigger hooks
## with zero changes to `sim-core`, `FrameSnapshot`, or arena scripts.

func get_backend_id() -> String:
	return "abstract"

func ensure_bus_topology() -> Dictionary:
	return {"ok": false, "errors": ["ensure_bus_topology not implemented"]}

func verify_bus_topology() -> Dictionary:
	return {"ok": false, "errors": ["verify_bus_topology not implemented"]}

func set_asset_tier(_tier_name: String) -> void:
	pass

func load_audio_manifest(_manifest_path: String) -> bool:
	return false

func dispatch_snapshot_sfx(_snapshot: Dictionary) -> int:
	return 0

func dispatch_sfx_event(_evt: Dictionary, _frame_number: int = 0, _hitstop_remaining: int = 0) -> Dictionary:
	return {"triggered": false, "reason": "not_implemented"}

func set_hitstop_state(_hitstop_remaining: int) -> void:
	pass

func stop_all() -> void:
	pass
