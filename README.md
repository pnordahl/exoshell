# EXOSHELL

**Graphic-Cyberpunk 2.5D Competitive Fighting Game** (*Marathon* × *Edgerunners* × *Blade Runner*) — deterministic 60.0 FPS Rust simulation core (`sim-core`) paired with a Godot 4.8+ Forward+ presentation engine (`godot-rust` GDExtension) and zero-conflict parallel Antigravity workstreams.

## Architecture & Workstream Ownership

| Directory | Workstream | Purpose |
| :--- | :--- | :--- |
| `contracts/` | **WS0 (Frozen)** | Zero-float, zero-alloc `#[repr(C)]` POD crate (`penance-contracts`, pending code rename), JSON Schemas (`move_definition.json`, `fighter_definition.json`, `asset_manifest.json`), and Day-1 mock snapshot (`sample_frame_snapshot.json`). |
| `packages/sim-core/` | **WS1** | Pure deterministic Q16.16 fixed-point simulation core, flat POD `GameState` (`<= 64 KB`), 6-Cell Thermal Core (`0..=6000` milli-cells), 3-Stock Override (`0..=3000` milli-stocks), and FNV-1a `u64` checksums. |
| `packages/netcode/` | **WS2** | GGPO/GGRS-compatible rollback checkpoint ring buffer + forced 7-frame rollback sync-test harness. |
| `data/fighters/<id>/` | **WS3** | Isolated declarative fighter data (`vex-09`, `null-0` / `sister-null`, `kiln-4`, `optic-kane` / `archivist-kane`), `asset_manifest.json`, and per-fighter lint hooks. |
| `client/rendering/` | **WS4** | Godot 4.8+ (`Forward+`) project, plain-text `.tscn` greybox arena, Day-1 console-ready `InputMap` & platform adapter, and `godot-rust` GDExtension bridge (`gdext-bridge`). |
| `client/audio/` | **WS5** | `SfxEvent` router (`penance-audio`, pending code rename) with 100% `SfxCueId` exhaustiveness testing + Godot native audio bus adapter (FMOD/Wwise swap-ready). |
| `client/ui/` | **WS6** | Godot `Control` Swiss-grid HUD (Health, 6-Cell Thermal Core, 3-Stock Override, Training Frame Meter) with 100% gamepad focus navigation consuming `contracts/mocks/sample_frame_snapshot.json`. |
| `tools/qa-sim/` | **WS7** | Headless `sim-runner` CLI (determinism & zero-allocation verifier), `lint_fighter.py`, and `workflows/nightly_balance_sweep.py`. |
| `tools/art-pipeline/` | **WS8** | `verify_manifest.py`, `audit_mesh.py` (glTF 2.0 / Blender CLI AAA budget auditor), `capture_visual_diff.py`, and `workflows/fighter_ingestion_pipeline.py`. |
| `.agents/` | **Control Plane** | Workspace determinism/boundary rules (`rules.md`) and custom auditor subagents (`frame-data-auditor`, `determinism-verifier`, `tech-art-gatekeeper`, `visual-diff-reviewer`). |
| `docs/` | **Design Source** | Local Markdown exports of the 5 source-of-truth EXOSHELL design documents and approved flagship keyframe (`docs/art/keyframe-deck09-rainfall-v1.jpg`). |

## Local Verification (Phase 0 Exit Gate)

```bash
# 1. Rust formatting, strict zero-float Clippy, and workspace unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Headless 1,000-tick bit-for-bit determinism & zero-allocation proof
cargo run -p sim-runner -- --frames 1000 --verify-determinism --verify-zero-alloc

# 3. Fighter YAML & AssetManifest schema / AAA budget validation
python3 tools/qa-sim/lint_fighter.py --all
python3 tools/art-pipeline/verify_manifest.py --all

# 4. Godot 4.8+ unified playable client (Arena + HUD + Audio + GDExtension)
/Applications/Godot.app/Contents/MacOS/Godot --path client

# 5. Live 2-window local UDP P2P rollback test (127.0.0.1:7000 <-> 7001)
./tools/launch_p2p_local.sh

# 6. Headless Godot 4.8+ runtime verification (WS4 + WS5 + WS6 + M1 integration)
python3 tools/art-pipeline/capture_visual_diff.py --check-only
```
