extends Node
class_name PenanceSfxBusAdapter

## Wave 1 Godot 4.8+ native AudioServer bus adapter for WS5 (`client/audio`).
## Consumes immutable `sfx_events` arrays from `FrameSnapshot` dictionaries.
## Swap-ready for FMOD/Wwise in Phase 2/3 without changing combat or snapshot code.

const BUS_ROUTES := {
	"WhooshLight": "Combat",
	"WhooshMedium": "Combat",
	"WhooshHeavy": "Combat",
	"HitLight": "Combat",
	"HitMedium": "Combat",
	"HitHeavy": "Combat",
	"CounterHit": "System",
	"BlockLight": "Combat",
	"BlockHeavy": "Combat",
	"ThrowConnect": "Combat",
	"ThrowTech": "System",
	"KineticGuardHum": "System",
	"PerfectDeflectClang": "System",
	"SurgeDashBurst": "Combat",
	"BreachImpactCharge": "System",
	"BreachImpactConnect": "System",
	"MeltdownAlarm": "System",
	"MeltdownSteamLoop": "Ambience",
	"SuperActivateL1": "System",
	"SuperActivateL2": "System",
	"SuperActivateL3": "System",
	"FootstepMetal": "Combat",
	"RoundAnnounce": "Voice",
}

func dispatch_snapshot_sfx(snapshot: Dictionary) -> int:
	var events: Array = snapshot.get("sfx_events", [])
	var count := 0
	for evt in events:
		var cue_name := str(evt.get("sound_cue_id", "None"))
		if BUS_ROUTES.has(cue_name):
			count += 1
	return count
