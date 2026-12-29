# AGENTS.md — EXOSHELL

60.0 FPS deterministic 2.5D fighting game (Street Fighter grounded footsies).
**Stack:** Headless Rust `sim-core` + **Godot 4.8+ Forward+** client via `godot-rust` GDExtension + Python QA/art tooling.

## 1. Global Guardrails (Always Enforced)
- **Theme (Anti-Regression):** Canonical IP is **EXOSHELL** (high-kinetic neo-noir cyberpunk: *Edgerunners* + *Blade Runner*—carbon fiber, matte alloys, subdermal chrome, rain-slicked brutalism, neon holograms). **Never** reintroduce legacy pre-rebrand branding, monastic/debt-liturgy names, or steampunk motifs (brass, gears, boilers, rivets, cathedrals, foundries).
- **Frozen `/contracts/`:** Read-only. Never edit `/contracts/` without explicit human approval; if a legacy identifier exists there, leave it untouched and flag it in your summary.
- **Strict Separation:** `/packages/sim-core/` has zero engine/graphics/audio/OS deps. `/client/` is a read-only output sink consuming `FrameSnapshot` and forwarding `InputMap` inputs—never mutate sim state from presentation.
- **No Gate Weakening:** Never silence Clippy lints, relax determinism/fuzz assertions, or lower the `3.0:1` silhouette contrast gate to make a check pass. Fix the root cause.
- **Asset Indirection:** Always resolve meshes, animations, VFX, and SFX through `AssetManifest` with `L0_GREYBOX` fallback; never hardcode asset paths in combat code.

## 2. Repo Map & On-Demand Context (Read Before Editing)
Only edit files inside your task's subsystem. Load deeper specs on demand:

- `/contracts/` — Frozen ABI/schemas (**read-only**).
- `/packages/sim-core/` — Q16.16 fixed-point `#![no_std]` combat core. Zero floats, zero tick allocs, no `HashMap`/`HashSet`/clock/entropy, POD `GameState <= 64 KB`. Read `docs/02-tech-architecture.md`.
- `/packages/netcode/` — GGRS/GGPO rollback & replays (0 desyncs under 4–7f forced rollback). Read `docs/02-tech-architecture.md`.
- `/data/fighters/<id>/` — Self-contained fighter YAML + `asset_manifest.json`. Read `docs/01-gdd.md` and run fighter linters.
- `/client/rendering/`, `/client/audio/`, `/client/ui/` — Godot 4.8+ Forward+ presentation, `SfxEvent` adapter, HUD/Frame Meter. Day-1 console rules: `InputMap` only, 100% gamepad UI focus navigation, isolated platform adapters. Read `docs/02-tech-architecture.md` & `docs/04-aaa-art-pipeline.md`.
- `/tools/qa-sim/` — Headless AI, fuzzers, 16-matchup balance sweeps.
- `/tools/art-pipeline/` — Blender/glTF linters, 1:1 frame-sync & contrast QA. Read `docs/04-aaa-art-pipeline.md`.

## 3. Verification Gate (Run Before Finishing)
Report exact pass/fail results for every applicable check:

```bash
git diff -- contracts/                                      # Must be empty
cargo fmt --all -- --check && \
cargo clippy --workspace --all-targets -- -D warnings && \
cargo test --workspace                                      # Any Rust/sim/netcode/bridge/QA change
python tools/qa-sim/lint_fighter.py --all && \
python tools/art-pipeline/verify_manifest.py --all          # Any fighter/data/asset change
python -m unittest tools/art-pipeline/test_art_pipeline.py  # Any art-pipeline/client change
# For /client/ changes, also run the Godot 4.8 headless verification & contrast capture scripts
# (consolidate into ./scripts/verify-client.sh once created and replace this comment).

