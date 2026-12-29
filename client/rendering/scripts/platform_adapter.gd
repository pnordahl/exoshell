extends RefCounted
class_name ExoshellPlatformAdapter

## Day-1 Console-Readiness Platform Adapter Interface (`WS4`).
## Isolates profiles, cloud saves, achievements, and online lobbies so PS5,
## Xbox Series X|S, Switch 2, and Steam/EGS backends swap without touching
## gameplay or UI code.

func get_platform_name() -> String:
	return "local_stub"

func get_active_player_id() -> String:
	return "local-player-0"

func save_profile_blob(_slot: String, _payload: PackedByteArray) -> Error:
	return OK

func load_profile_blob(_slot: String) -> PackedByteArray:
	return PackedByteArray()

func unlock_achievement(_achievement_id: String) -> void:
	pass
