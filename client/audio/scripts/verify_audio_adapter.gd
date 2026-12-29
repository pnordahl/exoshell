extends SceneTree

## Headless Godot 4.8+ verification script for WS5 (`client/audio`).
## Run via:
##   godot --headless --path client --script res://audio/scripts/verify_audio_adapter.gd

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
	for expected_bus in ["Combat", "System", "Ambience", "Voice"]:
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

	# 3. Verify 100% SfxCueId coverage (0..=23) by both numeric ID and string name,
	#    basis-point scaling, AssetManifest L0_GREYBOX fallback, and non-silent bounded PCM.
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
				String(asset["mode"]) == "procedural_fallback",
				"L0_GREYBOX must resolve to procedural_fallback for %s" % cue_name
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

	# 4. Verify cooldown gating and rollback reconciliation.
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

	# 5. Verify AssetManifest indirection respects L0_GREYBOX fallback even with registered URI.
	adapter.set_asset_tier("L0_GREYBOX")
	adapter.register_manifest_cue("sfx.combat.hit_heavy", "res://audio/buses/exoshell_bus_layout.tres")
	var l0_res: Dictionary = adapter.resolve_cue_asset("HitHeavy")
	_assert(String(l0_res["mode"]) == "procedural_fallback", "L0_GREYBOX must force procedural fallback")

	# 6. Verify mock FrameSnapshot JSON dispatch.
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
		print("[PASS] WS5 Godot 4.8+ audio adapter verification succeeded (24/24 SfxCueId, 4/4 buses, PCM synthesis, L0_GREYBOX manifest, cooldown/rollback, snapshot dispatch).")
		quit(0)
	else:
		printerr("[FAIL] WS5 verification failed with %d errors." % _failures.size())
		quit(1)
	return true
