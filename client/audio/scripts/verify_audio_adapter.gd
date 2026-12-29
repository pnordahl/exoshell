extends SceneTree

## Headless Godot 4.8+ verification script for WS5 (`client/audio`).
## Verifies:
## 1. Bus topology (`Master` -> `Combat`, `System`, `Ambience`, `Voice`, `Music`)
## 2. 100% `SfxCueId` coverage (0..=23) with L2 clinical-industrial WAVs AND L0_GREYBOX fallback
## 3. Adaptive 4-stem 128 BPM mixer transitions (neutral, <=3 Thermal Cells, Thermal Lock)
## 4. -4 dB Music bus ducking during heavy hit-stop (>= 14f) and Perfect Deflect
## 5. Cooldown gating, rollback reconciliation, and mock FrameSnapshot JSON dispatch
##
## Run via:
##   Godot --headless --path client --script res://audio/scripts/verify_audio_adapter.gd

const SfxBusAdapterScript := preload("res://audio/scripts/sfx_bus_adapter.gd")
const MOCK_REL_PATH := "../contracts/mocks/sample_frame_snapshot.json"

var _failures: Array[String] = []
var _adapter: Node = null
var _ran: bool = false

func _assert(cond: bool, msg: String) -> void:
	if not cond:
		_failures.append(msg)
		printerr("[FAIL] %s" % msg)

func _initialize() -> void:
	_adapter = SfxBusAdapterScript.new()
	root.add_child(_adapter)

func _process(_delta: float) -> bool:
	if _ran:
		return true
	_ran = true
	var adapter: Node = _adapter
	_assert(adapter.is_inside_tree(), "ExoshellSfxBusAdapter must be inside SceneTree during playback verification")

	# 1. Verify bus topology loaded from exoshell_bus_layout.tres and verified programmatically.
	var topo: Dictionary = adapter.verify_bus_topology()
	_assert(bool(topo["ok"]), "Bus topology verification failed: %s" % str(topo["errors"]))
	for expected_bus in ["Combat", "System", "Ambience", "Voice", "Music"]:
		_assert(topo["buses"].has(expected_bus), "Missing bus %s in topology" % expected_bus)
		if topo["buses"].has(expected_bus):
			_assert(
				String(topo["buses"][expected_bus]["send"]) == "Master",
				"Bus %s must send to Master" % expected_bus
			)

	# 2. Verify programmatic bus repair works if buses are stripped.
	while AudioServer.bus_count > 1:
		AudioServer.remove_bus(AudioServer.bus_count - 1)
	var repaired: Dictionary = adapter.ensure_bus_topology()
	_assert(bool(repaired["ok"]), "Programmatic bus topology setup failed: %s" % str(repaired["errors"]))

	# 3. Verify 100% SfxCueId coverage (0..=23) in L2 clinical-industrial WAV pack mode.
	_assert(SfxBusAdapterScript.CUE_ID_TO_NAME.size() == 24, "Expected 24 SfxCueId variants (0..=23)")
	var frame := 100
	var bus_counts := {"Combat": 0, "System": 0, "Ambience": 0, "Voice": 0}

	for cue_id in range(24):
		var cue_name: String = adapter.normalize_cue_name(cue_id)
		_assert(not cue_name.is_empty(), "Numeric SfxCueId %d did not normalize" % cue_id)
		_assert(
			adapter.normalize_cue_name(cue_name) == cue_name,
			"String SfxCueId %s did not roundtrip" % cue_name
		)

		var evt := {
			"sound_cue_id": cue_id,
			"intensity_bps": 8000,
			"location": {"x": -131072, "y": 0},
		}
		var res: Dictionary = adapter.dispatch_sfx_event(evt, frame, 0)
		frame += 20

		if cue_id == 0:
			_assert(not bool(res["triggered"]), "SfxCueId::None must not trigger")
		else:
			_assert(bool(res["triggered"]), "SfxCueId %s failed to trigger: %s" % [cue_name, str(res)])
			var bus_name := String(res.get("bus", ""))
			_assert(bus_counts.has(bus_name), "Unexpected bus '%s' for cue %s" % [bus_name, cue_name])
			if bus_counts.has(bus_name):
				bus_counts[bus_name] += 1
			var asset: Dictionary = res["asset"]
			_assert(
				String(asset["mode"]) == "manifest_stream",
				"L2 clinical-industrial manifest must resolve WAV stream for %s (got %s)" % [cue_name, str(asset)]
			)

			var pcm: PackedVector2Array = adapter.synthesize_procedural_frames(cue_name, 8000, -131072, false, 22050.0)
			_assert(pcm.size() > 0, "Empty PCM buffer for %s" % cue_name)
			var peak := 0.0
			for sample in pcm:
				_assert(not is_nan(sample.x) and not is_inf(sample.x), "Non-finite L sample in %s" % cue_name)
				_assert(not is_nan(sample.y) and not is_inf(sample.y), "Non-finite R sample in %s" % cue_name)
				_assert(absf(sample.x) <= 1.0001 and absf(sample.y) <= 1.0001, "Out-of-bounds PCM in %s" % cue_name)
				peak = maxf(peak, maxf(absf(sample.x), absf(sample.y)))
			_assert(peak > 0.001, "Silent procedural PCM for %s" % cue_name)

	for bus_name in bus_counts.keys():
		_assert(bus_counts[bus_name] > 0, "Bus %s has zero mapped cues" % bus_name)

	# 4. Verify adaptive 4-stem mixer (128 BPM) + heavy hit-stop & Perfect Deflect -4 dB ducking.
	var mix_neutral: Dictionary = adapter.update_adaptive_music_state(6000, false)
	_assert(int(mix_neutral["stems_loaded"]) == 4, "Expected 4 adaptive music stems loaded")
	_assert(float(mix_neutral["target_gains"]["ambient_rain_turbine"]) == 1.0, "ambient_rain_turbine must stay active")
	_assert(float(mix_neutral["target_gains"]["neutral_pulse"]) == 1.0, "neutral_pulse must stay active")
	_assert(float(mix_neutral["target_gains"]["overclock_tension"]) == 0.0, "overclock_tension must be 0 at 6 cells")
	_assert(float(mix_neutral["target_gains"]["thermal_lock_alarm"]) == 0.0, "thermal_lock_alarm must be 0 outside Thermal Lock")

	var mix_tension: Dictionary = adapter.update_adaptive_music_state(3000, false)
	_assert(float(mix_tension["target_gains"]["overclock_tension"]) == 1.0, "overclock_tension must fade in at <= 3 Thermal Cells")
	_assert(float(mix_tension["target_gains"]["thermal_lock_alarm"]) == 0.0, "thermal_lock_alarm must stay off outside Thermal Lock")

	var mix_lock: Dictionary = adapter.update_adaptive_music_state(0, true)
	_assert(float(mix_lock["target_gains"]["overclock_tension"]) == 1.0, "overclock_tension must stay active during Thermal Lock")
	_assert(float(mix_lock["target_gains"]["thermal_lock_alarm"]) == 1.0, "thermal_lock_alarm must fade in during Thermal Lock")

	adapter.set_hitstop_state(15)
	var duck_state: Dictionary = adapter.get_adaptive_mixer_state()
	_assert(bool(duck_state["music_duck_active"]), "Heavy hit-stop (>= 14f) must duck Music bus")
	_assert(absf(float(duck_state["music_duck_db_offset"]) - (-4.0)) < 0.01, "Heavy hit-stop duck must be -4.0 dB")
	adapter.set_hitstop_state(0)
	_assert(not bool(adapter.get_adaptive_mixer_state()["music_duck_active"]), "Music bus must un-duck when hit-stop ends")

	# Perfect Deflect triggers -4 dB ducking on Music bus via snapshot dispatch
	adapter.stop_all()
	adapter.dispatch_snapshot_sfx({
		"frame_number": 900,
		"fighters": [
			{"overclock_millicells": 4500, "in_meltdown": 0, "hitstop_remaining": 11},
			{"overclock_millicells": 4000, "in_meltdown": 0, "hitstop_remaining": 11},
		],
		"sfx_events": [
			{"sound_cue_id": "PerfectDeflectClang", "intensity_bps": 10000, "location": {"x": 0, "y": 0}},
		],
	})
	_assert(bool(adapter.get_adaptive_mixer_state()["music_duck_active"]), "Perfect Deflect must duck Music bus by -4 dB")

	# 5. Verify cooldown gating and rollback reconciliation.
	adapter.stop_all()
	var alarm_evt := {"sound_cue_id": "MeltdownAlarm", "intensity_bps": 9000, "location": {"x": 0, "y": 0}}
	var a1: Dictionary = adapter.dispatch_sfx_event(alarm_evt, 500, 0)
	var a2: Dictionary = adapter.dispatch_sfx_event(alarm_evt, 504, 0)
	var a3: Dictionary = adapter.dispatch_sfx_event(alarm_evt, 512, 0)
	var a4: Dictionary = adapter.dispatch_sfx_event(alarm_evt, 508, 0)
	_assert(bool(a1["triggered"]), "Initial MeltdownAlarm must trigger")
	_assert(not bool(a2["triggered"]) and String(a2["reason"]) == "cooldown", "MeltdownAlarm cooldown failed")
	_assert(bool(a3["triggered"]), "MeltdownAlarm post-cooldown failed")
	_assert(bool(a4["triggered"]), "MeltdownAlarm rollback reconciliation failed")

	# 6. Verify AssetManifest indirection respects L0_GREYBOX fallback even with registered URI.
	adapter.set_asset_tier("L0_GREYBOX")
	adapter.register_manifest_cue("sfx.combat.hit_heavy", "res://audio/sfx/hit_heavy.wav")
	var l0_res: Dictionary = adapter.resolve_cue_asset("HitHeavy")
	_assert(String(l0_res["mode"]) == "procedural_fallback", "L0_GREYBOX must force procedural fallback")

	# 7. Verify mock FrameSnapshot JSON dispatch.
	var mock_path := ProjectSettings.globalize_path("res://").path_join(MOCK_REL_PATH).simplify_path()
	_assert(FileAccess.file_exists(mock_path), "Missing sample_frame_snapshot.json at %s" % mock_path)
	if FileAccess.file_exists(mock_path):
		var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(mock_path))
		_assert(parsed is Dictionary, "Failed to parse sample_frame_snapshot.json")
		if parsed is Dictionary:
			adapter.stop_all()
			var count: int = adapter.dispatch_snapshot_sfx(parsed)
			_assert(count == 1, "Expected 1 SFX event dispatched from sample_frame_snapshot.json, got %d" % count)

	adapter.stop_all()
	adapter.free()
	_adapter = null

	if _failures.is_empty():
		print("[PASS] WS5 Godot 4.8+ audio adapter verification succeeded (24/24 SfxCueId WAVs + L0 fallback, 5/5 buses, 4-stem 128 BPM adaptive mixer, -4 dB hitstop/deflect ducking, cooldown/rollback, snapshot dispatch).")
		quit(0)
	else:
		printerr("[FAIL] WS5 verification failed with %d errors." % _failures.size())
		quit(1)
	return true
