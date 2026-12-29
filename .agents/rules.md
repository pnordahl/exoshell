# EXOSHELL — Antigravity Control Plane Rules

These rules govern every autonomous agent, `/swarm` worker, and human contributor operating inside the **EXOSHELL** monorepo.

---

## 1. Absolute Determinism Enforcement (`/packages/sim-core/` & `/contracts/exoshell-contracts/`)

- **Zero Floating-Point Arithmetic:**
  - Every crate inside `/packages/sim-core/` and `/contracts/exoshell-contracts/` MUST declare `#![deny(clippy::float_arithmetic)]` and `#![deny(clippy::float_cmp)]`.
  - Never use `f32` or `f64` types, casts, or intrinsics anywhere in simulation logic or frozen contracts.
  - Use Q16.16 signed fixed-point integers (`Vec2Fixed` / `FixedQ16`) for all spatial coordinates, velocities, and bounding boxes.
  - Use integer milli-cells (`0..=6000`) for Overclock, integer milli-stocks (`0..=3000`) for Override, and integer basis points (`0..=10000`) for intensity/trauma.
- **Zero Heap Allocations Inside the 60 FPS Tick Loop:**
  - No `malloc`, `Box::new`, `Vec::push`, `String::from`, or dynamic container resizing inside `step(...)` or snapshot extraction.
  - `GameState` MUST remain a flat `Copy + #[repr(C)]` POD struct with compile-time assertion `size_of::<GameState>() <= 65_536`.
- **No Non-Deterministic Containers or Entropy:**
  - `std::collections::HashMap` and `std::collections::HashSet` are strictly banned in `/packages/sim-core/` and `/packages/netcode/` state paths. Use fixed-size arrays or ordered `BTreeMap`/`BTreeSet` (outside the hot tick).
  - Never call system wall-clock time (`SystemTime`, `Instant`), OS randomness (`getrandom`, `rand::thread_rng`), or thread-local mutable state in simulation logic.

---

## 2. Zero-Conflict Workstream Directory Boundaries

Agents MUST ONLY edit files inside their assigned workstream directory:

| Workstream | Exclusive Directory | Permitted Read Dependencies |
| :--- | :--- | :--- |
| **WS0 (Frozen Contracts)** | `/contracts/` | **LOCKED.** Any edit requires explicit human Technical Director approval via Agent Manager Inbox. |
| **WS1 (Sim Core)** | `/packages/sim-core/` | `/contracts/exoshell-contracts/` only. Never imports Godot, rendering, audio, or networking crates. |
| **WS2 (Rollback Netcode)** | `/packages/netcode/` | `/contracts/exoshell-contracts/`, `/packages/sim-core/`. |
| **WS3 (Fighter Data)** | `/data/fighters/<fighter-id>/` | `/contracts/schemas/`. Parallel fighter workers touch strictly distinct `<fighter-id>/` folders. |
| **WS4 (Rendering & GDExt)** | `/client/rendering/` | `/contracts/`, `/packages/sim-core/` (via C-ABI / GDExtension bridge only; never mutates sim state directly). |
| **WS5 (Audio Experience)** | `/client/audio/` | `/contracts/` (`SfxEvent`, `SfxCueId`). Wave 1 targets Godot native audio buses behind a thin adapter (FMOD/Wwise swap-ready). |
| **WS6 (UI & Frame Meter)** | `/client/ui/` | `/contracts/` (`FrameSnapshot`, `contracts/mocks/sample_frame_snapshot.json`). |
| **WS7 (Automated QA)** | `/tools/qa-sim/` | Read-only execution of `sim-core` / `netcode` and `/data/fighters/*`. |
| **WS8 (Art Pipeline)** | `/tools/art-pipeline/` | `/contracts/schemas/asset_manifest.json` and art source exports. |
| **Control Plane** | `/.agents/` | Architect/Director governance only. |

---

## 3. Asset Pipeline Abstraction (`AssetManifest` Indirection)

- Never hardcode file paths to meshes, textures, animations, VFX shaders, or audio stems inside combat code or game logic.
- All presentation asset lookups MUST resolve through `AssetManifest::resolve(asset_id)` supporting tiers `L0_GREYBOX` through `L4_FINAL` with `glTF 2.0` as the primary 3D format.
- Fallback to `L0_GREYBOX` parametric capsules and color-coded bounding boxes is mandatory whenever higher-tier assets are absent.

---

## 4. Godot 4.8+ Day-1 Console-Readiness Rules (`/client/*`)

- **Unified Input Abstraction:** Route 100% of gameplay and menu inputs through Godot's `InputMap`. Never poll raw mouse positions or hardcoded keyboard scancodes in gameplay or HUD scripts.
- **100% Gamepad Focus Navigation:** Every `Control` menu, button, and overlay in `/client/ui/` MUST define explicit focus neighbors (`focus_neighbor_*`) and default initial focus (`grab_focus()`) for pure D-pad/stick navigation without pointer simulation.
- **Isolated Platform Adapters:** Profiles, cloud saves, achievements, and online lobbies MUST sit behind platform-agnostic adapter interfaces so native PS5 / Xbox Series X|S / Switch 2 SDK backends swap cleanly.
- **Cross-Compilation Discipline:** Keep the Rust `gdext-bridge` crate free of OS-specific assumptions, host-only paths, or desktop-only syscalls.
- **Zero Node/npm Tooling:** Canonical stack is Rust + Godot 4.8+ Forward+ (`godot-rust`) + Python. Do not introduce Node.js/npm dependencies.

---

## 5. Automated Verification & Escalation Gates

- Every PR touching `/packages/sim-core/` or `/packages/netcode/` MUST pass:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - Headless `sim-runner` 1,000-tick dual-run checksum parity and zero-allocation proof.
- Every PR touching `/data/fighters/*` MUST pass schema validation and `frame-data-auditor` invariant linting.
- Escalate subtle rollback desyncs or state-hash divergences directly to `/boost` rather than iterating blindly.
