extends "res://audio/scripts/audio_backend_adapter.gd"
class_name ExoshellSfxBusAdapter

## Wave 1 Godot 4.8+ native AudioServer bus adapter for WS5 (`client/audio`).
## Consumes immutable `sfx_events` arrays from `FrameSnapshot` dictionaries.
## Swap-ready for FMOD/Wwise in Phase 2/3 via `ExoshellAudioBackendAdapter` without
## modifying combat or snapshot code.
##
## Features:
## - Bus topology: `Master` -> `Combat`, `System`, `Ambience`, `Voice`
## - 100% `SfxCueId` parity with `exoshell-contracts` & `exoshell-audio` (Rust)
## - `AssetManifest` indirection with zero-file `L0_GREYBOX` procedural PCM fallback
## - Priority, per-cue/per-bus polyphony, cooldown gating, rollback-safe frame reset
## - `AudioStreamGenerator` procedural placeholder waveform synthesis

const FIXED_ONE := 65536.0
const BASIS_POINTS_ONE := 10000
const TICK_RATE_HZ := 60
const ARENA_PAN_HALF_WIDTH_UNITS := 8.0
const MIN_PITCH_SCALE_BPS := 5000
const MAX_PITCH_SCALE_BPS := 20000
const HITSTOP_PITCH_SCALE_BPS := 9200
const SILENT_VOLUME_DB := -80.0
const DEFAULT_SAMPLE_RATE := 22050.0
const VOICE_POOL_SIZE := 26

const MASTER_BUS_NAME := "Master"
const MUSIC_BUS_NAME := "Music"
const DEFAULT_BUS_LAYOUT_PATH := "res://audio/buses/exoshell_bus_layout.tres"
const DEFAULT_MANIFEST_PATH := "res://audio/manifests/audio_manifest_l2.json"
const FALLBACK_L0_MANIFEST_PATH := "res://audio/manifests/audio_manifest_l0.json"

const HEAVY_HITSTOP_DUCK_FRAMES := 14
const MUSIC_BASE_VOLUME_DB := -6.0
const MUSIC_DUCK_DELTA_DB := -4.0
const PERFECT_DEFLECT_DUCK_FRAMES := 16
const OVERCLOCK_TENSION_THRESHOLD_MILLICELLS := 3000

const ADAPTIVE_STEM_ORDER := [
	"ambient_rain_turbine",
	"neutral_pulse",
	"overclock_tension",
	"thermal_lock_alarm",
]

const PRIORITY_LOW := 1
const PRIORITY_NORMAL := 2
const PRIORITY_HIGH := 3
const PRIORITY_CRITICAL := 4

const BUS_TOPOLOGY := {
	"Combat": {"send": "Master", "volume_db": 0.0, "max_polyphony": 12},
	"System": {"send": "Master", "volume_db": -1.0, "max_polyphony": 8},
	"Ambience": {"send": "Master", "volume_db": -8.0, "max_polyphony": 4},
	"Voice": {"send": "Master", "volume_db": 1.0, "max_polyphony": 2},
	"Music": {"send": "Master", "volume_db": MUSIC_BASE_VOLUME_DB, "max_polyphony": 4},
}

## Exhaustive numeric `SfxCueId` -> canonical variant name mapping (`0..=23`).
const CUE_ID_TO_NAME := {
	0: "None",
	1: "WhooshLight",
	2: "WhooshMedium",
	3: "WhooshHeavy",
	4: "HitLight",
	5: "HitMedium",
	6: "HitHeavy",
	7: "CounterHit",
	8: "BlockLight",
	9: "BlockHeavy",
	10: "ThrowConnect",
	11: "ThrowTech",
	12: "KineticGuardHum",
	13: "PerfectDeflectClang",
	14: "SurgeDashBurst",
	15: "BreachImpactCharge",
	16: "BreachImpactConnect",
	17: "MeltdownAlarm",
	18: "MeltdownSteamLoop",
	19: "SuperActivateL1",
	20: "SuperActivateL2",
	21: "SuperActivateL3",
	22: "FootstepMetal",
	23: "RoundAnnounce",
}

## Legacy-compatible bus lookup table (exact 1:1 parity with `route_for_cue` in Rust).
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

## Complete per-cue routing, priority/polyphony/cooldown, and procedural synth profiles.
## Mirrors `client/audio/src/lib.rs::route_for_cue` for 100% Rust/GDScript parity.
const CUE_PROFILES := {
	"WhooshLight": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.whoosh_light",
		"hitstop_sensitive": false,
		"priority": PRIORITY_LOW,
		"max_polyphony": 3,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "noise", "base_freq_hz": 1900, "end_freq_hz": 620,
			"mod_freq_hz": 400, "mod_depth_bps": 2500, "duration_ms": 85,
			"attack_ms": 8, "decay_ms": 40, "sustain_bps": 3000, "release_ms": 35,
			"base_gain_bps": 5500, "pitch_intensity_span_bps": 1400, "looping": false,
		},
	},
	"WhooshMedium": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.whoosh_medium",
		"hitstop_sensitive": false,
		"priority": PRIORITY_NORMAL,
		"max_polyphony": 3,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "noise", "base_freq_hz": 1350, "end_freq_hz": 380,
			"mod_freq_hz": 300, "mod_depth_bps": 3000, "duration_ms": 125,
			"attack_ms": 10, "decay_ms": 55, "sustain_bps": 3500, "release_ms": 50,
			"base_gain_bps": 6500, "pitch_intensity_span_bps": 1200, "looping": false,
		},
	},
	"WhooshHeavy": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.whoosh_heavy",
		"hitstop_sensitive": false,
		"priority": PRIORITY_NORMAL,
		"max_polyphony": 2,
		"cooldown_frames": 3,
		"synth": {
			"waveform": "noise", "base_freq_hz": 900, "end_freq_hz": 210,
			"mod_freq_hz": 180, "mod_depth_bps": 3500, "duration_ms": 180,
			"attack_ms": 14, "decay_ms": 75, "sustain_bps": 4000, "release_ms": 70,
			"base_gain_bps": 7500, "pitch_intensity_span_bps": 1000, "looping": false,
		},
	},
	"HitLight": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.hit_light",
		"hitstop_sensitive": true,
		"priority": PRIORITY_NORMAL,
		"max_polyphony": 4,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "sine", "base_freq_hz": 260, "end_freq_hz": 95,
			"mod_freq_hz": 120, "mod_depth_bps": 1500, "duration_ms": 95,
			"attack_ms": 2, "decay_ms": 45, "sustain_bps": 2500, "release_ms": 40,
			"base_gain_bps": 7500, "pitch_intensity_span_bps": 1200, "looping": false,
		},
	},
	"HitMedium": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.hit_medium",
		"hitstop_sensitive": true,
		"priority": PRIORITY_NORMAL,
		"max_polyphony": 3,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "triangle", "base_freq_hz": 200, "end_freq_hz": 68,
			"mod_freq_hz": 95, "mod_depth_bps": 2200, "duration_ms": 145,
			"attack_ms": 2, "decay_ms": 65, "sustain_bps": 3000, "release_ms": 60,
			"base_gain_bps": 8500, "pitch_intensity_span_bps": 1000, "looping": false,
		},
	},
	"HitHeavy": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.hit_heavy",
		"hitstop_sensitive": true,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 3,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "sawtooth", "base_freq_hz": 155, "end_freq_hz": 44,
			"mod_freq_hz": 70, "mod_depth_bps": 3500, "duration_ms": 230,
			"attack_ms": 3, "decay_ms": 95, "sustain_bps": 3500, "release_ms": 95,
			"base_gain_bps": 9500, "pitch_intensity_span_bps": 900, "looping": false,
		},
	},
	"CounterHit": {
		"bus": "System",
		"manifest_key": "sfx.system.counter_hit",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 2,
		"cooldown_frames": 3,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 680, "end_freq_hz": 190,
			"mod_freq_hz": 1040, "mod_depth_bps": 6500, "duration_ms": 280,
			"attack_ms": 2, "decay_ms": 110, "sustain_bps": 4000, "release_ms": 120,
			"base_gain_bps": 9500, "pitch_intensity_span_bps": 800, "looping": false,
		},
	},
	"BlockLight": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.block_light",
		"hitstop_sensitive": true,
		"priority": PRIORITY_NORMAL,
		"max_polyphony": 4,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 520, "end_freq_hz": 310,
			"mod_freq_hz": 860, "mod_depth_bps": 4200, "duration_ms": 100,
			"attack_ms": 2, "decay_ms": 48, "sustain_bps": 2500, "release_ms": 40,
			"base_gain_bps": 7200, "pitch_intensity_span_bps": 1200, "looping": false,
		},
	},
	"BlockHeavy": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.block_heavy",
		"hitstop_sensitive": true,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 3,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 360, "end_freq_hz": 145,
			"mod_freq_hz": 640, "mod_depth_bps": 5500, "duration_ms": 175,
			"attack_ms": 2, "decay_ms": 80, "sustain_bps": 3200, "release_ms": 70,
			"base_gain_bps": 8600, "pitch_intensity_span_bps": 1000, "looping": false,
		},
	},
	"ThrowConnect": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.throw_connect",
		"hitstop_sensitive": true,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "square", "base_freq_hz": 220, "end_freq_hz": 75,
			"mod_freq_hz": 110, "mod_depth_bps": 3000, "duration_ms": 190,
			"attack_ms": 3, "decay_ms": 80, "sustain_bps": 3500, "release_ms": 75,
			"base_gain_bps": 8800, "pitch_intensity_span_bps": 800, "looping": false,
		},
	},
	"ThrowTech": {
		"bus": "System",
		"manifest_key": "sfx.system.throw_tech",
		"hitstop_sensitive": true,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "square", "base_freq_hz": 760, "end_freq_hz": 420,
			"mod_freq_hz": 380, "mod_depth_bps": 4000, "duration_ms": 165,
			"attack_ms": 2, "decay_ms": 60, "sustain_bps": 3500, "release_ms": 70,
			"base_gain_bps": 8500, "pitch_intensity_span_bps": 800, "looping": false,
		},
	},
	"KineticGuardHum": {
		"bus": "System",
		"manifest_key": "sfx.system.kinetic_guard_hum",
		"hitstop_sensitive": false,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 1,
		"cooldown_frames": 6,
		"synth": {
			"waveform": "triangle", "base_freq_hz": 135, "end_freq_hz": 142,
			"mod_freq_hz": 270, "mod_depth_bps": 3200, "duration_ms": 320,
			"attack_ms": 25, "decay_ms": 60, "sustain_bps": 7000, "release_ms": 80,
			"base_gain_bps": 6800, "pitch_intensity_span_bps": 600, "looping": true,
		},
	},
	"PerfectDeflectClang": {
		"bus": "System",
		"manifest_key": "sfx.system.perfect_deflect_clang",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 2,
		"cooldown_frames": 2,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 1120, "end_freq_hz": 780,
			"mod_freq_hz": 1760, "mod_depth_bps": 8200, "duration_ms": 360,
			"attack_ms": 2, "decay_ms": 130, "sustain_bps": 4500, "release_ms": 160,
			"base_gain_bps": 10000, "pitch_intensity_span_bps": 600, "looping": false,
		},
	},
	"SurgeDashBurst": {
		"bus": "Combat",
		"manifest_key": "sfx.combat.surge_dash_burst",
		"hitstop_sensitive": false,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "noise", "base_freq_hz": 1600, "end_freq_hz": 240,
			"mod_freq_hz": 520, "mod_depth_bps": 5000, "duration_ms": 210,
			"attack_ms": 5, "decay_ms": 90, "sustain_bps": 3500, "release_ms": 85,
			"base_gain_bps": 8600, "pitch_intensity_span_bps": 1000, "looping": false,
		},
	},
	"BreachImpactCharge": {
		"bus": "System",
		"manifest_key": "sfx.system.breach_impact_charge",
		"hitstop_sensitive": false,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "sawtooth", "base_freq_hz": 180, "end_freq_hz": 620,
			"mod_freq_hz": 360, "mod_depth_bps": 5000, "duration_ms": 340,
			"attack_ms": 20, "decay_ms": 100, "sustain_bps": 6500, "release_ms": 90,
			"base_gain_bps": 8400, "pitch_intensity_span_bps": 700, "looping": false,
		},
	},
	"BreachImpactConnect": {
		"bus": "System",
		"manifest_key": "sfx.system.breach_impact_connect",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 310, "end_freq_hz": 52,
			"mod_freq_hz": 590, "mod_depth_bps": 8500, "duration_ms": 420,
			"attack_ms": 2, "decay_ms": 160, "sustain_bps": 4500, "release_ms": 180,
			"base_gain_bps": 10000, "pitch_intensity_span_bps": 600, "looping": false,
		},
	},
	"MeltdownAlarm": {
		"bus": "System",
		"manifest_key": "sfx.system.meltdown_alarm",
		"hitstop_sensitive": false,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 1,
		"cooldown_frames": 12,
		"synth": {
			"waveform": "sawtooth", "base_freq_hz": 880, "end_freq_hz": 440,
			"mod_freq_hz": 1320, "mod_depth_bps": 6000, "duration_ms": 440,
			"attack_ms": 12, "decay_ms": 140, "sustain_bps": 7000, "release_ms": 130,
			"base_gain_bps": 9200, "pitch_intensity_span_bps": 500, "looping": false,
		},
	},
	"MeltdownSteamLoop": {
		"bus": "Ambience",
		"manifest_key": "sfx.ambience.meltdown_steam_loop",
		"hitstop_sensitive": false,
		"priority": PRIORITY_HIGH,
		"max_polyphony": 1,
		"cooldown_frames": 10,
		"synth": {
			"waveform": "noise", "base_freq_hz": 2400, "end_freq_hz": 1900,
			"mod_freq_hz": 800, "mod_depth_bps": 6500, "duration_ms": 500,
			"attack_ms": 40, "decay_ms": 100, "sustain_bps": 7500, "release_ms": 120,
			"base_gain_bps": 6200, "pitch_intensity_span_bps": 600, "looping": true,
		},
	},
	"SuperActivateL1": {
		"bus": "System",
		"manifest_key": "sfx.system.super_l1",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 1,
		"cooldown_frames": 8,
		"synth": {
			"waveform": "sawtooth", "base_freq_hz": 220, "end_freq_hz": 660,
			"mod_freq_hz": 440, "mod_depth_bps": 5500, "duration_ms": 450,
			"attack_ms": 15, "decay_ms": 140, "sustain_bps": 6500, "release_ms": 160,
			"base_gain_bps": 9500, "pitch_intensity_span_bps": 500, "looping": false,
		},
	},
	"SuperActivateL2": {
		"bus": "System",
		"manifest_key": "sfx.system.super_l2",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 1,
		"cooldown_frames": 8,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 196, "end_freq_hz": 784,
			"mod_freq_hz": 588, "mod_depth_bps": 7200, "duration_ms": 560,
			"attack_ms": 18, "decay_ms": 160, "sustain_bps": 7000, "release_ms": 190,
			"base_gain_bps": 9800, "pitch_intensity_span_bps": 500, "looping": false,
		},
	},
	"SuperActivateL3": {
		"bus": "System",
		"manifest_key": "sfx.system.super_l3",
		"hitstop_sensitive": true,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 1,
		"cooldown_frames": 10,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 110, "end_freq_hz": 880,
			"mod_freq_hz": 440, "mod_depth_bps": 9000, "duration_ms": 720,
			"attack_ms": 20, "decay_ms": 220, "sustain_bps": 7800, "release_ms": 240,
			"base_gain_bps": 10000, "pitch_intensity_span_bps": 400, "looping": false,
		},
	},
	"FootstepMetal": {
		"bus": "Combat",
		"manifest_key": "sfx.foley.footstep_metal",
		"hitstop_sensitive": false,
		"priority": PRIORITY_LOW,
		"max_polyphony": 2,
		"cooldown_frames": 4,
		"synth": {
			"waveform": "metallic_fm", "base_freq_hz": 390, "end_freq_hz": 150,
			"mod_freq_hz": 740, "mod_depth_bps": 4800, "duration_ms": 70,
			"attack_ms": 2, "decay_ms": 30, "sustain_bps": 2000, "release_ms": 28,
			"base_gain_bps": 4800, "pitch_intensity_span_bps": 1500, "looping": false,
		},
	},
	"RoundAnnounce": {
		"bus": "Voice",
		"manifest_key": "sfx.voice.round_announce",
		"hitstop_sensitive": false,
		"priority": PRIORITY_CRITICAL,
		"max_polyphony": 1,
		"cooldown_frames": 12,
		"synth": {
			"waveform": "triangle", "base_freq_hz": 330, "end_freq_hz": 495,
			"mod_freq_hz": 660, "mod_depth_bps": 3000, "duration_ms": 520,
			"attack_ms": 15, "decay_ms": 140, "sustain_bps": 7200, "release_ms": 180,
			"base_gain_bps": 9500, "pitch_intensity_span_bps": 400, "looping": false,
		},
	},
}

@export var bus_layout_path: String = DEFAULT_BUS_LAYOUT_PATH
@export var audio_manifest_path: String = DEFAULT_MANIFEST_PATH
@export var procedural_sample_rate: float = DEFAULT_SAMPLE_RATE

var active_tier: String = "L0_GREYBOX"
var manifest_cues: Dictionary = {}
var manifest_stems: Dictionary = {}
var last_hitstop_frames: int = 0
var music_duck_active: bool = false
var music_duck_db_offset: float = 0.0

var _voice_pool: Array[AudioStreamPlayer] = []
var _active_voices: Array[Dictionary] = []
var _last_trigger_frame: Dictionary = {}
var _next_voice_id: int = 1
var _initialized: bool = false
var _stem_players: Dictionary = {}
var _stem_target_gains: Dictionary = {
	"ambient_rain_turbine": 1.0,
	"neutral_pulse": 1.0,
	"overclock_tension": 0.0,
	"thermal_lock_alarm": 0.0,
}
var _stem_current_gains: Dictionary = {
	"ambient_rain_turbine": 1.0,
	"neutral_pulse": 1.0,
	"overclock_tension": 0.0,
	"thermal_lock_alarm": 0.0,
}
var _deflect_duck_remaining: int = 0
var _wav_cache: Dictionary = {}

func _ready() -> void:
	initialize_adapter()

func _process(delta: float) -> void:
	if not _initialized:
		return
	_step_adaptive_stem_fades(delta)

func initialize_adapter() -> void:
	if _initialized:
		return
	ensure_bus_topology()
	if not load_audio_manifest(audio_manifest_path):
		load_audio_manifest(FALLBACK_L0_MANIFEST_PATH)
	_ensure_voice_pool()
	_ensure_adaptive_stem_players()
	_initialized = true

func get_backend_id() -> String:
	return "godot-native-bus"

## Load `exoshell_bus_layout.tres` when present and programmatically guarantee
## `Master` -> `Combat`, `System`, `Ambience`, `Voice` exists in `AudioServer`.
func ensure_bus_topology() -> Dictionary:
	if not bus_layout_path.is_empty() and ResourceLoader.exists(bus_layout_path):
		var layout := ResourceLoader.load(bus_layout_path)
		if layout is AudioBusLayout:
			AudioServer.set_bus_layout(layout)

	var master_idx := AudioServer.get_bus_index(MASTER_BUS_NAME)
	if master_idx == -1:
		AudioServer.add_bus(0)
		AudioServer.set_bus_name(0, MASTER_BUS_NAME)
		master_idx = 0

	var has_limiter := false
	for fx_idx in range(AudioServer.get_bus_effect_count(master_idx)):
		if AudioServer.get_bus_effect(master_idx, fx_idx) is AudioEffectLimiter:
			has_limiter = true
			break
	if not has_limiter:
		var limiter := AudioEffectLimiter.new()
		limiter.ceiling_db = -0.5
		limiter.threshold_db = -3.0
		AudioServer.add_bus_effect(master_idx, limiter)

	for bus_name in BUS_TOPOLOGY.keys():
		var spec: Dictionary = BUS_TOPOLOGY[bus_name]
		var idx := AudioServer.get_bus_index(bus_name)
		if idx == -1:
			idx = AudioServer.bus_count
			AudioServer.add_bus(idx)
			AudioServer.set_bus_name(idx, bus_name)
		AudioServer.set_bus_send(idx, StringName(spec["send"]))
		AudioServer.set_bus_volume_db(idx, float(spec["volume_db"]))

	return verify_bus_topology()

## Verify that `AudioServer` exposes the required `Master` -> `Combat`/`System`/`Ambience`/`Voice` graph.
func verify_bus_topology() -> Dictionary:
	var errors: Array[String] = []
	var buses: Dictionary = {}
	var master_idx := AudioServer.get_bus_index(MASTER_BUS_NAME)
	if master_idx == -1:
		errors.append("Missing Master bus in AudioServer")

	for bus_name in BUS_TOPOLOGY.keys():
		var spec: Dictionary = BUS_TOPOLOGY[bus_name]
		var idx := AudioServer.get_bus_index(bus_name)
		if idx == -1:
			errors.append("Missing required bus: %s" % bus_name)
			continue
		var send_target := String(AudioServer.get_bus_send(idx))
		var vol_db := AudioServer.get_bus_volume_db(idx)
		buses[bus_name] = {
			"index": idx,
			"send": send_target,
			"volume_db": vol_db,
		}
		if send_target != String(spec["send"]):
			errors.append("Bus %s send is %s (expected %s)" % [bus_name, send_target, spec["send"]])

	return {
		"ok": errors.is_empty(),
		"master_idx": master_idx,
		"buses": buses,
		"errors": errors,
	}

func set_asset_tier(tier_name: String) -> void:
	active_tier = tier_name

## Load declarative `AssetManifest` audio cue entries (never hardcode audio paths in combat code).
func load_audio_manifest(manifest_path: String) -> bool:
	manifest_cues.clear()
	manifest_stems.clear()
	if manifest_path.is_empty() or not FileAccess.file_exists(manifest_path):
		active_tier = "L0_GREYBOX"
		return false
	var raw := FileAccess.get_file_as_string(manifest_path)
	var parsed: Variant = JSON.parse_string(raw)
	if not (parsed is Dictionary):
		active_tier = "L0_GREYBOX"
		return false
	var doc: Dictionary = parsed
	active_tier = String(doc.get("tier", "L0_GREYBOX"))
	var cues: Variant = doc.get("cues", {})
	if cues is Dictionary:
		manifest_cues = cues.duplicate(true)
	var stems: Variant = doc.get("adaptive_stems", {})
	if stems is Dictionary:
		manifest_stems = stems.duplicate(true)
	return true

## Register a higher-tier (`L1`..`L4`) logical asset URI for a `manifest_key`.
func register_manifest_cue(manifest_key: String, asset_uri: String) -> void:
	if manifest_key.is_empty() or asset_uri.is_empty():
		return
	manifest_cues[manifest_key] = {
		"asset_uri": asset_uri,
		"fallback": "procedural_pcm",
	}

## Resolve a cue through `AssetManifest` indirection with mandatory `L0_GREYBOX` procedural fallback.
func resolve_cue_asset(cue_name: String) -> Dictionary:
	if not CUE_PROFILES.has(cue_name):
		return {"mode": "none", "tier": active_tier, "manifest_key": "", "asset_uri": ""}
	var profile: Dictionary = CUE_PROFILES[cue_name]
	var manifest_key: String = profile["manifest_key"]
	if active_tier != "L0_GREYBOX" and manifest_cues.has(manifest_key):
		var entry: Variant = manifest_cues[manifest_key]
		if entry is Dictionary:
			var uri_val: Variant = entry.get("asset_uri", null)
			if uri_val is String and not String(uri_val).is_empty():
				var uri := String(uri_val)
				if ResourceLoader.exists(uri) or FileAccess.file_exists(uri):
					return {
						"mode": "manifest_stream",
						"tier": active_tier,
						"manifest_key": manifest_key,
						"asset_uri": uri,
					}
	return {
		"mode": "procedural_fallback",
		"tier": active_tier,
		"manifest_key": manifest_key,
		"asset_uri": "",
	}

## Normalize either string cue name (`"HitMedium"`) or numeric `SfxCueId` (`5`) to canonical name.
func normalize_cue_name(raw_cue: Variant) -> String:
	if raw_cue is int:
		return String(CUE_ID_TO_NAME.get(raw_cue, ""))
	if raw_cue is float:
		var as_int := int(raw_cue)
		return String(CUE_ID_TO_NAME.get(as_int, ""))
	var text := String(raw_cue)
	if text == "None" or CUE_PROFILES.has(text):
		return text
	if text.is_valid_int():
		return String(CUE_ID_TO_NAME.get(text.to_int(), ""))
	return ""

## Compute basis-point scaled gain, pitch, stereo pan, and hit-stop modulation.
func resolve_playback_params(
	cue_name: String,
	intensity_bps: int,
	world_x_fixed: int,
	hitstop_active: bool
) -> Dictionary:
	var profile: Dictionary = CUE_PROFILES[cue_name]
	var synth: Dictionary = profile["synth"]
	var clamped_intensity := clampi(intensity_bps, 0, BASIS_POINTS_ONE)
	var base_gain_bps := int(synth["base_gain_bps"])
	var effective_gain_bps := int((base_gain_bps * clamped_intensity + 5000) / BASIS_POINTS_ONE)
	var gain_linear := float(effective_gain_bps) / float(BASIS_POINTS_ONE)
	var volume_db := _linear_gain_to_db(gain_linear)

	var centered := clamped_intensity - 5000
	var span := int(synth["pitch_intensity_span_bps"])
	var delta_bps := int((centered * span) / BASIS_POINTS_ONE)
	var pitch_bps := clampi(BASIS_POINTS_ONE + delta_bps, MIN_PITCH_SCALE_BPS, MAX_PITCH_SCALE_BPS)

	var hitstop_modulated := hitstop_active and bool(profile["hitstop_sensitive"])
	if hitstop_modulated:
		pitch_bps = clampi(
			int((pitch_bps * HITSTOP_PITCH_SCALE_BPS) / BASIS_POINTS_ONE),
			MIN_PITCH_SCALE_BPS,
			MAX_PITCH_SCALE_BPS
		)
	var pitch_scale := float(pitch_bps) / float(BASIS_POINTS_ONE)

	var world_x_units := float(world_x_fixed) / FIXED_ONE
	var pan := clampf(world_x_units / ARENA_PAN_HALF_WIDTH_UNITS, -1.0, 1.0)
	var pan_bps := int(round(pan * float(BASIS_POINTS_ONE)))

	return {
		"clamped_intensity_bps": clamped_intensity,
		"effective_gain_bps": effective_gain_bps,
		"gain_linear": gain_linear,
		"volume_db": volume_db,
		"pitch_scale_bps": pitch_bps,
		"pitch_scale": pitch_scale,
		"pan_bps": pan_bps,
		"pan": pan,
		"hitstop_modulated": hitstop_modulated,
	}

## Dispatch all `sfx_events` from an immutable `FrameSnapshot` dictionary.
func dispatch_snapshot_sfx(snapshot: Dictionary) -> int:
	if not _initialized:
		initialize_adapter()

	var frame_number := int(snapshot.get("frame_number", 0))
	var hitstop_remaining := 0
	var min_overclock_millicells := 6000
	var any_thermal_lock := false
	var fighters: Variant = snapshot.get("fighters", [])
	if fighters is Array:
		for fighter in fighters:
			if fighter is Dictionary:
				hitstop_remaining = maxi(hitstop_remaining, int(fighter.get("hitstop_remaining", 0)))
				min_overclock_millicells = mini(
					min_overclock_millicells,
					int(fighter.get("overclock_millicells", 6000))
				)
				if int(fighter.get("in_meltdown", 0)) != 0 or int(fighter.get("meltdown_timer", 0)) > 0:
					any_thermal_lock = true

	update_adaptive_music_state(min_overclock_millicells, any_thermal_lock)

	var events: Variant = snapshot.get("sfx_events", [])
	var saw_perfect_deflect := false
	if events is Array:
		for evt in events:
			if evt is Dictionary and normalize_cue_name(evt.get("sound_cue_id", "None")) == "PerfectDeflectClang":
				saw_perfect_deflect = true
				break

	if saw_perfect_deflect:
		_deflect_duck_remaining = PERFECT_DEFLECT_DUCK_FRAMES
	elif _deflect_duck_remaining > 0:
		_deflect_duck_remaining -= 1

	set_hitstop_state(hitstop_remaining)

	if not (events is Array):
		return 0

	var triggered_count := 0
	for evt in events:
		if evt is Dictionary:
			var res := dispatch_sfx_event(evt, frame_number, hitstop_remaining)
			if bool(res.get("triggered", false)):
				triggered_count += 1
	return triggered_count

## Dispatch a single `SfxEvent` dictionary with cooldown, polyphony, priority stealing,
## `AssetManifest` indirection, and procedural `AudioStreamGenerator` playback.
func dispatch_sfx_event(evt: Dictionary, frame_number: int = 0, hitstop_remaining: int = 0) -> Dictionary:
	if not _initialized:
		initialize_adapter()

	_expire_finished_voices(frame_number)
	_reconcile_rollback_timers(frame_number)

	var cue_name := normalize_cue_name(evt.get("sound_cue_id", "None"))
	if cue_name.is_empty() or cue_name == "None" or not CUE_PROFILES.has(cue_name):
		return {"triggered": false, "reason": "ignored", "cue": cue_name}

	var profile: Dictionary = CUE_PROFILES[cue_name]
	var cooldown_frames := int(profile["cooldown_frames"])
	if _last_trigger_frame.has(cue_name):
		var last_frame := int(_last_trigger_frame[cue_name])
		if frame_number >= last_frame and (frame_number - last_frame) < cooldown_frames:
			return {"triggered": false, "reason": "cooldown", "cue": cue_name}

	var bus_name: String = profile["bus"]
	var priority := int(profile["priority"])
	var cue_cap := int(profile["max_polyphony"])
	var bus_cap := int(BUS_TOPOLOGY[bus_name]["max_polyphony"])
	var stolen_count := 0

	if _count_active_for_cue(cue_name) >= cue_cap:
		if _steal_oldest_for_cue(cue_name):
			stolen_count += 1

	if _count_active_on_bus(bus_name) >= bus_cap:
		if _steal_on_bus(bus_name, priority):
			stolen_count += 1
		else:
			return {"triggered": false, "reason": "polyphony_suppressed", "cue": cue_name}

	var intensity_bps := int(evt.get("intensity_bps", BASIS_POINTS_ONE))
	var loc: Variant = evt.get("location", {})
	var world_x_fixed := 0
	if loc is Dictionary:
		world_x_fixed = int(loc.get("x", 0))

	var playback := resolve_playback_params(
		cue_name,
		intensity_bps,
		world_x_fixed,
		hitstop_remaining > 0
	)
	var asset := resolve_cue_asset(cue_name)
	var synth: Dictionary = profile["synth"]
	var duration_frames := _duration_ms_to_frames(int(synth["duration_ms"]))

	var voice_id := _next_voice_id
	_next_voice_id += 1

	var player := _acquire_voice_player(priority)
	var synth_frame_count := 0
	if player != null:
		synth_frame_count = _play_on_player(player, cue_name, profile, asset, playback)

	_active_voices.append({
		"voice_id": voice_id,
		"cue": cue_name,
		"bus": bus_name,
		"priority": priority,
		"hitstop_sensitive": bool(profile["hitstop_sensitive"]),
		"base_pitch_scale": float(playback["pitch_scale"]),
		"started_frame": frame_number,
		"end_frame": frame_number + duration_frames,
		"player": player,
	})
	_last_trigger_frame[cue_name] = frame_number

	return {
		"triggered": true,
		"voice_id": voice_id,
		"cue": cue_name,
		"bus": bus_name,
		"manifest_key": profile["manifest_key"],
		"asset": asset,
		"playback": playback,
		"stolen_voices": stolen_count,
		"synth_frames": synth_frame_count,
	}

## Modulate active hitstop-sensitive voices' pitch during logical hit-stop freezes
## and duck the Music bus by -4 dB during heavy hit-stop (>= 14f) or Perfect Deflect.
func set_hitstop_state(hitstop_remaining: int) -> void:
	last_hitstop_frames = hitstop_remaining
	var factor := float(HITSTOP_PITCH_SCALE_BPS) / float(BASIS_POINTS_ONE) if hitstop_remaining > 0 else 1.0
	for voice in _active_voices:
		if bool(voice["hitstop_sensitive"]) and voice["player"] is AudioStreamPlayer:
			var player: AudioStreamPlayer = voice["player"]
			var nominal := float(voice["base_pitch_scale"])
			player.pitch_scale = clampf(nominal * factor, 0.5, 2.0)

	var should_duck := (hitstop_remaining >= HEAVY_HITSTOP_DUCK_FRAMES) or (_deflect_duck_remaining > 0)
	_apply_music_bus_duck(should_duck)

## Update target stem levels for the 4-layer 128 BPM adaptive industrial mixer:
## - `ambient_rain_turbine`: always on (1.0)
## - `neutral_pulse`: always on (1.0)
## - `overclock_tension`: fades in when either fighter drops <= 3 Thermal Cells
## - `thermal_lock_alarm`: fades in during Thermal Lock / Meltdown
func update_adaptive_music_state(min_overclock_millicells: int, any_thermal_lock: bool) -> Dictionary:
	_stem_target_gains["ambient_rain_turbine"] = 1.0
	_stem_target_gains["neutral_pulse"] = 1.0
	_stem_target_gains["overclock_tension"] = 1.0 if (min_overclock_millicells <= OVERCLOCK_TENSION_THRESHOLD_MILLICELLS or any_thermal_lock) else 0.0
	_stem_target_gains["thermal_lock_alarm"] = 1.0 if any_thermal_lock else 0.0
	return get_adaptive_mixer_state()

func get_adaptive_mixer_state() -> Dictionary:
	var music_idx := AudioServer.get_bus_index(MUSIC_BUS_NAME)
	var bus_db := AudioServer.get_bus_volume_db(music_idx) if music_idx != -1 else MUSIC_BASE_VOLUME_DB
	return {
		"bpm": 128,
		"stems_loaded": _stem_players.size(),
		"target_gains": _stem_target_gains.duplicate(true),
		"current_gains": _stem_current_gains.duplicate(true),
		"music_duck_active": music_duck_active,
		"music_duck_db_offset": music_duck_db_offset,
		"music_bus_volume_db": bus_db,
	}

func _apply_music_bus_duck(duck: bool) -> void:
	music_duck_active = duck
	music_duck_db_offset = MUSIC_DUCK_DELTA_DB if duck else 0.0
	var music_idx := AudioServer.get_bus_index(MUSIC_BUS_NAME)
	if music_idx != -1:
		AudioServer.set_bus_volume_db(music_idx, MUSIC_BASE_VOLUME_DB + music_duck_db_offset)
		if AudioServer.get_bus_effect_count(music_idx) > 0:
			var fx := AudioServer.get_bus_effect(music_idx, 0)
			if fx is AudioEffectLowPassFilter:
				(fx as AudioEffectLowPassFilter).cutoff_hz = 2200.0 if duck else 18000.0

func _ensure_adaptive_stem_players() -> void:
	for stem_name in ADAPTIVE_STEM_ORDER:
		if _stem_players.has(stem_name):
			continue
		var p := AudioStreamPlayer.new()
		p.name = "AdaptiveStem_%s" % stem_name
		p.bus = StringName(MUSIC_BUS_NAME)
		var g := float(_stem_current_gains.get(stem_name, 0.0))
		p.volume_db = _linear_gain_to_db(g)
		if manifest_stems.has(stem_name):
			var uri := String(manifest_stems[stem_name].get("asset_uri", ""))
			var stream := _load_audio_stream_safe(uri, true)
			if stream != null:
				p.stream = stream
		add_child(p)
		_stem_players[stem_name] = p

func _step_adaptive_stem_fades(delta: float) -> void:
	var rate := 1.0 - exp(-5.0 * maxf(delta, 0.0))
	for stem_name in ADAPTIVE_STEM_ORDER:
		var cur := float(_stem_current_gains.get(stem_name, 0.0))
		var tgt := float(_stem_target_gains.get(stem_name, 0.0))
		var nxt := lerpf(cur, tgt, rate)
		_stem_current_gains[stem_name] = nxt
		if _stem_players.has(stem_name):
			var p: AudioStreamPlayer = _stem_players[stem_name]
			p.volume_db = _linear_gain_to_db(nxt)

func _load_audio_stream_safe(uri: String, loop_wav: bool = false) -> AudioStream:
	if uri.is_empty():
		return null
	var cache_key := "%s|%s" % [uri, str(loop_wav)]
	if _wav_cache.has(cache_key):
		return _wav_cache[cache_key]
	var loaded: AudioStream = null
	if ResourceLoader.exists(uri):
		var res := ResourceLoader.load(uri)
		if res is AudioStream:
			loaded = res
	if loaded == null and uri.ends_with(".wav") and FileAccess.file_exists(uri):
		var wav := AudioStreamWAV.load_from_file(uri)
		if wav != null:
			loaded = wav
	if loaded is AudioStreamWAV and loop_wav:
		var wav_stream: AudioStreamWAV = loaded
		wav_stream.loop_mode = AudioStreamWAV.LOOP_FORWARD
		wav_stream.loop_begin = 0
		wav_stream.loop_end = wav_stream.data.size() / 4
	if loaded != null:
		_wav_cache[cache_key] = loaded
	return loaded

func stop_all() -> void:
	for player in _voice_pool:
		player.stop()
	_active_voices.clear()
	_last_trigger_frame.clear()
	last_hitstop_frames = 0
	_deflect_duck_remaining = 0
	_apply_music_bus_duck(false)

func get_active_voice_count(bus_name: String = "") -> int:
	if bus_name.is_empty():
		return _active_voices.size()
	return _count_active_on_bus(bus_name)

## Pure deterministic procedural stereo PCM synthesizer (`PackedVector2Array` in `[-1.0, 1.0]`).
## Used both for `AudioStreamGeneratorPlayback.push_buffer()` and headless verification.
func synthesize_procedural_frames(
	cue_name: String,
	intensity_bps: int,
	world_x_fixed: int,
	hitstop_active: bool,
	sample_rate: float = DEFAULT_SAMPLE_RATE
) -> PackedVector2Array:
	var frames := PackedVector2Array()
	if not CUE_PROFILES.has(cue_name):
		return frames

	var profile: Dictionary = CUE_PROFILES[cue_name]
	var synth: Dictionary = profile["synth"]
	var playback := resolve_playback_params(cue_name, intensity_bps, world_x_fixed, hitstop_active)

	var rate := clampf(sample_rate, 8000.0, 96000.0)
	var total_samples := maxi(1, int((float(synth["duration_ms"]) * rate) / 1000.0))
	frames.resize(total_samples)

	var inv_rate := 1.0 / rate
	var pitch_scale := float(playback["pitch_scale"])
	var start_freq := float(synth["base_freq_hz"]) * pitch_scale
	var end_freq := float(synth["end_freq_hz"]) * pitch_scale
	var mod_freq := float(synth["mod_freq_hz"]) * pitch_scale
	var mod_depth := float(synth["mod_depth_bps"]) / float(BASIS_POINTS_ONE)
	var sustain_level := float(synth["sustain_bps"]) / float(BASIS_POINTS_ONE)
	var gain_linear := float(playback["gain_linear"])
	var waveform := String(synth["waveform"])

	var attack_samples := int((float(synth["attack_ms"]) * rate) / 1000.0)
	var decay_samples := int((float(synth["decay_ms"]) * rate) / 1000.0)
	var release_samples := mini(total_samples, int((float(synth["release_ms"]) * rate) / 1000.0))
	var release_start := maxi(0, total_samples - release_samples)

	var pan := clampf(float(playback["pan"]), -1.0, 1.0)
	var angle := (pan + 1.0) * 0.25 * PI
	var left_gain := cos(angle)
	var right_gain := sin(angle)

	var phase := 0.0
	var mod_phase := 0.0
	var lp_state := 0.0
	var prng_state: int = (
		0x9E3779B9
		^ ((int(synth["base_freq_hz"]) & 0xFFFF) << 16)
		^ (int(synth["end_freq_hz"]) & 0xFFFF)
		^ ((int(synth["mod_freq_hz"]) & 0xFFFF) << 8)
	) & 0xFFFFFFFF
	if prng_state == 0:
		prng_state = 0x6D2B79F5

	var denom := float(maxi(1, total_samples - 1))

	for i in range(total_samples):
		var progress := float(i) / denom
		var freq := start_freq + (end_freq - start_freq) * progress
		phase = fposmod(phase + freq * inv_rate, 1.0)
		mod_phase = fposmod(mod_phase + mod_freq * inv_rate, 1.0)

		var env := _evaluate_adsr(
			i,
			attack_samples,
			decay_samples,
			release_start,
			release_samples,
			sustain_level
		)

		var raw := 0.0
		match waveform:
			"sine":
				raw = sin(phase * TAU)
			"triangle":
				raw = 1.0 - 4.0 * absf(phase - 0.5)
			"sawtooth":
				raw = 2.0 * phase - 1.0
			"square":
				raw = 1.0 if phase < 0.5 else -1.0
			"noise":
				prng_state = _xorshift32(prng_state)
				var white := _u32_to_bipolar(prng_state)
				var alpha := clampf(freq / (rate * 0.5), 0.02, 0.95)
				lp_state += alpha * (white - lp_state)
				raw = lp_state * (1.0 - mod_depth) + white * mod_depth
			"metallic_fm":
				var modulator := sin(mod_phase * TAU) * (mod_depth * 6.0)
				var carrier := sin(phase * TAU + modulator)
				var overtone := sin(fposmod(phase * 2.756, 1.0) * TAU) * 0.35
				prng_state = _xorshift32(prng_state)
				var noise := _u32_to_bipolar(prng_state) * 0.12
				raw = (carrier + overtone + noise) * 0.72
			_:
				raw = sin(phase * TAU)

		var mono := clampf(raw * env * gain_linear, -1.0, 1.0)
		frames[i] = Vector2(
			clampf(mono * left_gain, -1.0, 1.0),
			clampf(mono * right_gain, -1.0, 1.0)
		)

	return frames

func _play_on_player(
	player: AudioStreamPlayer,
	cue_name: String,
	profile: Dictionary,
	asset: Dictionary,
	playback: Dictionary
) -> int:
	player.stop()
	player.bus = StringName(profile["bus"])
	player.volume_db = float(playback["volume_db"])
	player.pitch_scale = float(playback["pitch_scale"])

	if String(asset["mode"]) == "manifest_stream":
		var loaded := _load_audio_stream_safe(String(asset["asset_uri"]), bool(profile["synth"].get("looping", false)))
		if loaded is AudioStream:
			player.stream = loaded
			if player.is_inside_tree():
				player.play()
			return 0

	var synth: Dictionary = profile["synth"]
	var duration_sec := maxf(0.05, float(synth["duration_ms"]) / 1000.0)
	var generator := AudioStreamGenerator.new()
	generator.mix_rate = procedural_sample_rate
	generator.buffer_length = minf(duration_sec + 0.05, 1.0)
	player.stream = generator

	var pcm := synthesize_procedural_frames(
		cue_name,
		int(playback["clamped_intensity_bps"]),
		int(round(float(playback["pan"]) * ARENA_PAN_HALF_WIDTH_UNITS * FIXED_ONE)),
		bool(playback["hitstop_modulated"]),
		procedural_sample_rate
	)

	if player.is_inside_tree():
		player.play()
		var stream_playback := player.get_stream_playback()
		if stream_playback is AudioStreamGeneratorPlayback:
			var gen_playback: AudioStreamGeneratorPlayback = stream_playback
			var available := gen_playback.get_frames_available()
			if available > 0 and pcm.size() > 0:
				var push_len := mini(available, pcm.size())
				if push_len == pcm.size():
					gen_playback.push_buffer(pcm)
				else:
					gen_playback.push_buffer(pcm.slice(0, push_len))

	return pcm.size()

func _ensure_voice_pool() -> void:
	if not _voice_pool.is_empty():
		return
	for i in range(VOICE_POOL_SIZE):
		var p := AudioStreamPlayer.new()
		p.name = "VoicePool_%02d" % i
		p.bus = &"Combat"
		add_child(p)
		_voice_pool.append(p)

func _acquire_voice_player(incoming_priority: int) -> AudioStreamPlayer:
	for p in _voice_pool:
		var in_use := false
		for voice in _active_voices:
			if voice["player"] == p:
				in_use = true
				break
		if not in_use:
			return p

	var victim_idx := _find_steal_candidate(-1, "", incoming_priority)
	if victim_idx != -1:
		var victim: Dictionary = _active_voices[victim_idx]
		var player: AudioStreamPlayer = victim["player"]
		if player != null:
			player.stop()
		_active_voices.remove_at(victim_idx)
		return player
	return null

func _expire_finished_voices(frame_number: int) -> void:
	var kept: Array[Dictionary] = []
	for voice in _active_voices:
		if frame_number >= int(voice["end_frame"]) or frame_number < int(voice["started_frame"]):
			if voice["player"] is AudioStreamPlayer:
				(voice["player"] as AudioStreamPlayer).stop()
		else:
			kept.append(voice)
	_active_voices = kept

func _reconcile_rollback_timers(frame_number: int) -> void:
	var to_erase: Array[String] = []
	for cue_name in _last_trigger_frame.keys():
		if frame_number < int(_last_trigger_frame[cue_name]):
			to_erase.append(cue_name)
	for cue_name in to_erase:
		_last_trigger_frame.erase(cue_name)

func _count_active_for_cue(cue_name: String) -> int:
	var count := 0
	for voice in _active_voices:
		if String(voice["cue"]) == cue_name:
			count += 1
	return count

func _count_active_on_bus(bus_name: String) -> int:
	var count := 0
	for voice in _active_voices:
		if String(voice["bus"]) == bus_name:
			count += 1
	return count

func _steal_oldest_for_cue(cue_name: String) -> bool:
	var best_idx := -1
	var best_frame := 9223372036854775807
	for i in range(_active_voices.size()):
		var voice: Dictionary = _active_voices[i]
		if String(voice["cue"]) == cue_name and int(voice["started_frame"]) < best_frame:
			best_frame = int(voice["started_frame"])
			best_idx = i
	if best_idx == -1:
		return false
	var stolen: Dictionary = _active_voices[best_idx]
	if stolen["player"] is AudioStreamPlayer:
		(stolen["player"] as AudioStreamPlayer).stop()
	_active_voices.remove_at(best_idx)
	return true

func _steal_on_bus(bus_name: String, incoming_priority: int) -> bool:
	var idx := _find_steal_candidate(-1, bus_name, incoming_priority)
	if idx == -1:
		return false
	var stolen: Dictionary = _active_voices[idx]
	if stolen["player"] is AudioStreamPlayer:
		(stolen["player"] as AudioStreamPlayer).stop()
	_active_voices.remove_at(idx)
	return true

func _find_steal_candidate(_ignored: int, bus_filter: String, incoming_priority: int) -> int:
	var best_idx := -1
	var best_priority := 999
	var best_frame := 9223372036854775807
	for i in range(_active_voices.size()):
		var voice: Dictionary = _active_voices[i]
		if not bus_filter.is_empty() and String(voice["bus"]) != bus_filter:
			continue
		var p := int(voice["priority"])
		if p > incoming_priority:
			continue
		var started := int(voice["started_frame"])
		if p < best_priority or (p == best_priority and started < best_frame):
			best_priority = p
			best_frame = started
			best_idx = i
	return best_idx

static func _duration_ms_to_frames(duration_ms: int) -> int:
	return maxi(1, int(ceil(float(duration_ms * TICK_RATE_HZ) / 1000.0)))

static func _linear_gain_to_db(gain_linear: float) -> float:
	if is_nan(gain_linear) or is_inf(gain_linear) or gain_linear <= 0.0001:
		return SILENT_VOLUME_DB
	return clampf(20.0 * (log(clampf(gain_linear, 0.0001, 1.0)) / log(10.0)), SILENT_VOLUME_DB, 0.0)

static func _evaluate_adsr(
	sample_idx: int,
	attack_samples: int,
	decay_samples: int,
	release_start: int,
	release_samples: int,
	sustain_level: float
) -> float:
	var base_env := sustain_level
	if attack_samples > 0 and sample_idx < attack_samples:
		base_env = float(sample_idx) / float(attack_samples)
	elif decay_samples > 0 and sample_idx < attack_samples + decay_samples:
		var t := float(sample_idx - attack_samples) / float(decay_samples)
		base_env = 1.0 + (sustain_level - 1.0) * t
	if release_samples > 0 and sample_idx >= release_start:
		var rel_t := minf(1.0, float(sample_idx - release_start) / float(release_samples))
		return base_env * (1.0 - rel_t)
	return base_env

static func _xorshift32(state: int) -> int:
	var x := state & 0xFFFFFFFF
	x = (x ^ ((x << 13) & 0xFFFFFFFF)) & 0xFFFFFFFF
	x = (x ^ (x >> 17)) & 0xFFFFFFFF
	x = (x ^ ((x << 5) & 0xFFFFFFFF)) & 0xFFFFFFFF
	return x

static func _u32_to_bipolar(u32_val: int) -> float:
	var unit := float((u32_val >> 8) & 0xFFFFFF) / 16777216.0
	return unit * 2.0 - 1.0
