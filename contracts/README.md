# EXOSHELL — Immutable Interface Contracts (`WS0`)

> **FROZEN AT PHASE 0.** Any modification to files in `/contracts/` requires explicit human Technical Director approval via the Agent Manager Inbox and cross-workstream audit.

## Source-of-Truth Format Decisions (Phase 0 Freeze)

1. **Simulation & C-ABI Hot Path (`contracts/exoshell-contracts/`):**
   - Pure Rust `#![no_std]`, zero-float (`#![deny(clippy::float_arithmetic)]`), zero-allocation `#[repr(C)]` POD types.
   - `FrameSnapshot` holds a fixed 2-fighter array `[FighterSnapshot; 2]` and fixed-capacity event/box buffers.
   - All continuous quantities use deterministic integers:
     - World space & velocity: **Q16.16 signed fixed-point (`i32`, `65536 = 1.0`)**.
     - Overclock Thermal Core: **`u16` milli-cells (`0..=6000`, `1000 = 1 cell`)**.
     - Override Super Gauge: **`u16` milli-stocks (`0..=3000`, `1000 = 1 stock`)**.
     - `SfxEvent.intensity_bps` & `CameraImpulse.trauma_bps`: **`u16` basis points (`0..=10000`, `10000 = 1.0`)**.
2. **Declarative Authoring Schemas (`contracts/schemas/`):**
   - `move_definition.json` — JSON Schema (Draft 2020-12) for 6-button normals, universal macros, specials, supers, keyframes, cancel windows, hit-stop, and milli-cell/milli-stock costs.
   - `fighter_definition.json` — JSON Schema (Draft 2020-12) for per-fighter `fighter.yaml` files.
   - `asset_manifest.json` — JSON Schema (Draft 2020-12) for `L0_GREYBOX` through `L4_FINAL` indirection with `glTF 2.0` primary defaults and `04-aaa-art-pipeline.md` budgets.
3. **Deterministic Front-End Fixture (`contracts/mocks/`):**
   - `sample_frame_snapshot.json` — Day-1 mock fixture enabling WS4 (`client/rendering`), WS5 (`client/audio`), and WS6 (`client/ui`) to build independently of `sim-core`.
