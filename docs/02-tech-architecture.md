# **EXOSHELL — Technical Architecture & Zero-Conflict Repo Spec**

Deterministic 60 FPS Fighting Game Core Architecture for Parallel Swarm Execution

# **1\. Architectural Mandate: Parallelism \+ Determinism First**

Executing development of a Street Fighter-grade fighting game at frontier speed via autonomous Google Antigravity agents requires eliminating shared mutable state at both the game loop level and the repository level.

* **Absolute Simulation Determinism:** Rollback netcode (GGPO/GGRS) mandates cross-platform, bit-for-bit identical combat logic running at precisely 60.0 FPS. A single single-precision IEEE 754 floating-point drift or unordered container iteration causes an immediate, unrecoverable desynchronization.  
* **Zero-Conflict File Ownership:** Swarm agents executing through `/swarm`, Agent Manager Workspaces, and `/run-workflow` run unhindered only when boundaries are rigid. Subsystems interact exclusively through frozen, type-safe schema contracts. Agents work on strict, disjoint directory trees without cross-file edits during sprints.

# **2\. Recommended Engine & Tech Stack (Decoupled Core Architecture)**

The system enforces a clean operational separation between the frame-accurate simulation core and the visual presentation engine via a stable C-ABI boundary.

## **2.1 Core Split: Headless Simulation vs. Presentation Engine**

* **Layer A — Headless Deterministic Combat Core (`sim-core`):**  
  * Written in pure **Rust** (compiles to native C-ABI dynamic library, static lib, GDExtension, and WASM for browser runtime).  
  * Implements strict **Fixed-Point Arithmetic (`i32` with `Q16.16` precision)** for translation, acceleration, velocities, and bounding boxes.  
  * Zero heap allocations within the frame tick; memory is managed via pre-allocated contiguous slabs and ring buffers.  
  * Flat Plain Old Data (POD) state structures enabling deterministic `GameState` snapshots in under 15 microseconds, providing instant baseline capture for rollback frames.  
  * Enables Antigravity agents to execute 10,000-frame headless verification matches, rollback fuzz tests, and combo validation checks in sub-second CLI loops without rendering dependencies.  
* **Layer B — AAA 2.5D Presentation Engine (`client-engine` — Godot 4.8+ Forward+ Vulkan / D3D12 / Metal):**  
  * Bound to Rust `sim-core` via official `godot-rust` GDExtension, consuming immutable state snapshots delivered across the C-ABI.  
  * Handles stepped skeletal playback, visual hit-stop displacement, "Graphic Redline" (*Marathon* × *Edgerunners* × *Blade Runner*) post-processing (chromatic aberration, stepped Overclock afterimages, volumetric drone searchlights, torrential rain), `GPUParticles3D` hit-sparks, white nitrogen coolant bursts, and synthetic biopolymer sprays, native `Trail3D` hyper-cyan/volt combat ribbons, `AreaLight3D` holographic telemetry lighting, temporally stable wet-steel-grate SSR, custom GLSL graphic-realist cel/PBR edge-line shaders, AgX/HDR tonemapping, and audio dispatching.  
  * Acts strictly as an output sink: input polling is sent to `sim-core`, and visual state is extracted back out.

## **2.2 Canonical Shipping Engine: Why Godot 4.8+ \+ Rust Replaces UE5**

| Evaluation Pillar | Canonical Architecture & Rationale |
| :---- | :---- |
| **Crisp 2.5D Visual Readability** | Fighting games render 2 fighters on a bounded orthographic plane; UE5's Nanite/Lumen/TSR temporal accumulation introduces ghosting on fast stepped animations, whereas Godot 4.8+ Forward+ delivers the locked "Graphic Redline" look (`docs/art/keyframe-deck09-rainfall-v1.jpg`) via razor-sharp custom GLSL cel/PBR shadow ramps with hand-drawn edge outlines, Fresnel rim-lighting, stepped Overclock afterimages, `AreaLight3D` volumetric/holographic lighting, native `Trail3D` neon smears, upgraded SSR for rain-slicked steel grating and wet asphalt, AgX tonemapping, and desktop HDR without fighting an opaque deferred pipeline. |
| **Antigravity Swarm Velocity** | Plain-text `.tscn` scenes, sub-second headless CLI boots, \~80 MB footprint, and direct `godot-rust` bindings enable 10x faster parallel agent iteration than UE5's binary `.uasset` and heavy C++ editor loops. |
| **Zero-Licensing Console Path** | Following W4 Games' December 2026 donation of its commercial console porting technology (PS5, Xbox Series X\|S, Switch, Switch 2\) to the Godot Foundation for license-free rollout to authorized developers (with W4 Games available as an optional enterprise partner), native console shipping no longer requires Unreal. |
| **VFX & Cinematic Supers Trade-Off Mitigation** | Pair `GPUParticles3D` \+ `Trail3D` \+ custom GLSL shaders \+ `AnimationPlayer` camera rigs for Level 3 Flatline supers, keeping all core 3D sculpting and stepped animation in engine-agnostic Blender/ZBrush. |

## **2.3 Console Readiness & C-ABI Portability**

Godot 4.8+ serves as the primary production and shipping engine from Day 1 through Gold Master. Keeping the deterministic Rust `sim-core` strictly isolated behind a thin C-ABI boundary still preserves engine portability at zero cost, ensuring no simulation logic or netcode is locked to the presentation layer. To maintain frictionless console porting throughout development, all client workflows enforce mandatory Day-1 console-readiness rules:

* **Unified Input Abstraction:** Route all player inputs through Godot's `InputMap` exclusively, avoiding direct mouse or raw keyboard bindings in gameplay code.  
* **Gamepad UI Focus Navigation:** Build HUD and menu systems with native Godot focus neighbors and automatic directional navigation, ensuring 100% controller compliance without pointer simulation.  
* **Isolated Platform Adapters:** Abstract user profiles, cloud saves, achievements, and matchmaking behind platform-agnostic interface wrappers to swap native console SDK adapters cleanly.  
* **Cross-Compilation Discipline:** Keep the Rust GDExtension codebase free of target-specific assumptions, continuously verifying automated cross-compilation toolchains for console target architectures.

# **3\. Monorepo Directory Structure & Strict Ownership Boundaries**

To guarantee zero merge conflicts during parallel `/swarm` agent execution, directory access is partitioned into dedicated workstreams. Sub-agents must not modify files outside their assigned packages.

| Directory Path | Workstream (WS) | Primary Responsibilities | Strict Edit Boundary Rules |
| :---- | :---- | :---- | :---- |
| `/contracts/` | **WS0: Protocol & Contracts** | Protobuf and JSON schemas for movesets, inputs, snapshots, and visual/audio event buses. | **FROZEN AT SPRINT 0\.** Changes require `/teamwork` system architectural approval. |
| `/packages/sim-core/` | **WS1: Simulation Engine** | Fixed-point physics, combat state machine, hit/hurt/pushbox collisions, cancel graphs, meter logic. | Strictly isolated to Rust simulation logic. Never imports engine or graphics headers. |
| `/packages/netcode/` | **WS2: Rollback Transport** | GGRS/GGPO synchronization, synthetic rollback simulation, packet compression, replay logging. | Encapsulated networking transport. Reads only `/contracts/` and `/packages/sim-core/`. |
| `/data/fighters/<id>/` | **WS3: Fighter Data (Parallel)** | Declarative move scripts, keyframe definitions, combo routes, hitboxes, character frame tests. | Isolated per fighter (`/reaper/`, `/iron_saint/`). Parallel agents touch distinct folders. |
| `/client/rendering/` | **WS4: Visuals & VFX** | 2.5D camera rigs, Graphic Redline post-processing, hit-sparks, lighting setups, stage backdrops. | Presentation only. Consumes `FrameSnapshot` events; no modification of core game state. |
| `/client/audio/` | **WS5: Audio Experience** | FMOD/Wwise bindings, dynamic industrial/IDM combat music transition tables, hit-stop audio sync, voice lines. | Audio event triggers only. Driven exclusively by the immutable event ring buffer. |
| `/client/ui/` | **WS6: HUD & UI Shell** | Swiss-grid Thermal Core gauges, Override super bars, frame-data overlays, lobby and matchmaking screens. | Reactive UI driven strictly by `FrameSnapshot` fields and input wrapper bindings. |
| `/tools/qa-sim/` | **WS7: Automated QA** | Headless match orchestrator, fuzzers, frame-data regression linters, desync detection tools. | Read-only access to simulation; outputs test artifacts, logs, and parity reports. |
| `/tools/art-pipeline/` | **WS8: Art Pipeline** | Blender Python automation scripts, rig topology validation, LOD linters, asset mapping manifests. | Automation scripts and manifest updates only. No runtime application edits. |
| `/.agents/` | **Antigravity Control** | Agent system prompts, operational rules, swarm topologies, `/run-workflow` pipelines. | Antigravity management plane; defines worker permissions and task graphs. |

# **4\. Core Data Contracts (Frozen Specifications)**

The following schema definitions establish the boundary contracts between the simulation core, character data authors, and client presentation systems.

## **4.1 FrameSnapshot Contract (`contracts/schemas/frame_snapshot.proto`)**

```
syntax = "proto3";

package exoshell.contracts;

message Vec2Fixed {
  int32 x = 1; // Q16.16 Fixed-Point
  int32 y = 2; // Q16.16 Fixed-Point
}

enum FacingDirection {
  FACING_LEFT = 0;
  FACING_RIGHT = 1;
}

message BoxBounds {
  int32 left = 1;
  int32 top = 2;
  int32 right = 3;
  int32 bottom = 4;
}

message FighterSnapshot {
  uint32 fighter_id = 1;
  Vec2Fixed position = 2;
  Vec2Fixed velocity = 3;
  FacingDirection facing = 4;
  uint32 action_id = 5;
  uint32 action_frame = 6;
  uint32 hitstop_remaining = 7;
  int32 hp = 8;
  uint32 overclock_cells = 9;   // Range: 0 - 3
  uint32 override_meter = 10;    // Range: 0 - 10000
  uint32 meltdown_timer = 11;    // Frame count
  repeated BoxBounds active_hitboxes = 12;
  repeated BoxBounds active_hurtboxes = 13;
  BoxBounds pushbox = 14;
}

message VfxEvent {
  uint32 effect_id = 1;
  Vec2Fixed location = 2;
  bool mirror = 3;
  uint32 severity = 4;
}

message SfxEvent {
  uint32 sound_cue_id = 1;
  Vec2Fixed location = 2;
  float intensity = 3;
}

message CameraImpulse {
  float trauma = 1;
  Vec2Fixed direction = 2;
  uint32 decay_frames = 3;
}

message FrameSnapshot {
  uint64 frame_number = 1;
  uint64 checksum = 2;
  FighterSnapshot fighters = 3; // Array of 2 fighters
  repeated VfxEvent vfx_events = 4;
  repeated SfxEvent sfx_events = 5;
  repeated CameraImpulse camera_impulses = 6;
}
```

## **4.2 MoveDef Schema (`contracts/schemas/move_definition.json`)**

```
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "MoveDef",
  "type": "object",
  "required": [
    "move_id", "input_motion", "startup_frames", "active_frames",
    "recovery_frames", "on_hit_adv", "on_block_adv", "damage",
    "overclock_cost", "cancel_windows", "hitbox_keyframes"
  ],
  "properties": {
    "move_id": { "type": "string" },
    "input_motion": { 
      "type": "string",
      "enum": ["NONE", "236_P", "214_K", "623_P", "41236_HS", "22_S"] 
    },
    "startup_frames": { "type": "integer", "minimum": 1 },
    "active_frames": { "type": "integer", "minimum": 1 },
    "recovery_frames": { "type": "integer", "minimum": 0 },
    "on_hit_adv": { "type": "integer" },
    "on_block_adv": { "type": "integer" },
    "damage": { "type": "integer", "minimum": 0 },
    "overclock_cost": { "type": "integer", "minimum": 0, "maximum": 3 },
    "cancel_windows": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "start_frame": { "type": "integer" },
          "end_frame": { "type": "integer" },
          "target_move_ids": { "type": "array", "items": { "type": "string" } }
        },
        "required": ["start_frame", "end_frame", "target_move_ids"]
      }
    },
    "hitbox_keyframes": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "frame": { "type": "integer" },
          "boxes": {
            "type": "array",
            "items": {
              "type": "object",
              "properties": {
                "offset_x": { "type": "integer" },
                "offset_y": { "type": "integer" },
                "width": { "type": "integer" },
                "height": { "type": "integer" }
              },
              "required": ["offset_x", "offset_y", "width", "height"]
            }
          }
        },
        "required": ["frame", "boxes"]
      }
    },
    "vfx_anchor": { "type": "string" },
    "sfx_cue": { "type": "string" }
  }
}
```

## **4.3 AssetManifest Contract (`contracts/schemas/asset_manifest.json`)**

The `AssetManifest` ensures the presentation layer decouples asset fidelity levels from combat execution. The game remains fully operational across every development stage.

```
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "AssetManifest",
  "type": "object",
  "required": ["fighter_id", "tier", "actions"],
  "properties": {
    "fighter_id": { "type": "string" },
    "tier": {
      "type": "string",
      "enum": ["L0_GREYBOX", "L1_PROXY_2D", "L2_3D_BLOCKOUT", "L3_AAA_RIG", "L4_FINAL"]
    },
    "actions": {
      "type": "object",
      "additionalProperties": {
        "type": "object",
        "required": ["asset_path", "blend_time"],
        "properties": {
          "asset_path": { "type": "string" },
          "blend_time": { "type": "number" },
          "root_motion": { "type": "boolean", "default": false },
          "mesh_override": { "type": "string" }
        }
      }
    }
  }
}
```

# **5\. Rollback Netcode & Deterministic Testing Strategy**

Deterministic operations form the foundation of multiplayer stability and automated verification.

* **State Serialization Under 64 KB:** The complete operational state (`GameState`) is maintained as a compact, stack-allocated POD struct. Zero pointers and zero indirection allow the rollback manager to preserve and restore states within a 15-microsecond budget.  
* **Rolling Verification Checksums:** Every frame tick calculates a non-cryptographic, high-speed `u64` FNV-1a/xxHash composite digest across physical positions, active timers, meter values, and buffered inputs.  
* **Continuous Invariant Testing (Sync Test CI):** Continuous integration runs combat simulations under synthetic network conditions. Every frame randomly executes an artificial 4-to-7 frame rollback resimulation, asserting that the reconstructed state checksum matches the forward reference state without variance:

```
[Frame N] Save State Checkpoint -> Inject Synthetic Delay
[Frame N+4] Receive Delayed Input
[Rollback] Restore Frame N -> Fast-Forward [N+1 -> N+2 -> N+3 -> N+4]
ASSERT_EQ(StateChecksum(N+4_Replay), StateChecksum(N+4_Baseline));
```

* **Decoupled Hit-Stop and Visual Micro-Vibration:** Hit-stop freezes the logical simulation loop (`sim-core` emits repeated states with decremented counters). The presentation engine separates character rendering from physics frames, holding the pose while applying high-frequency shader offsets (screen shake, vertex vibration, hit-stop audio loops) to preserve impact weight without desync risk.

# **6\. Performance & Technical Budgets (AAA 60 FPS Lock)**

To maintain a locked 60.0 FPS execution target, total frame processing latency must not exceed **16.66 ms** on baseline hardware platforms at 1080p and 4K targets.

| Subsystem Component | Platform Domain | Allocated Budget | Architectural Constraints & Profiling Rules |
| :---- | :---- | :---- | :---- |
| **`sim-core` \+ Rollback Loop** | CPU (Thread 1\) | **\<= 1.20 ms** | Worst-case 7-frame resimulation. Zero dynamic heap allocation (`malloc`/`Box::new`) in tick. |
| **Animation & Skeletal Rig** | CPU (Thread 2/Worker) | **\<= 1.50 ms** | Max 2 combatants \+ dynamic cable, hair, and cloth physics. `Skeleton3D` / `SkeletonModifier3D` stepped pose evaluation. |
| **Scene & Lighting Passes** | GPU | **\<= 9.50 ms** | Target native 1080p/4K (optional FSR 2). Forward+ custom GLSL cel/PBR shaders, `AreaLight3D`, SSR, and Shader Baker precompiled PSOs. |
| **VFX Particles & Sparks** | GPU | **\<= 2.50 ms** | Volumetric thruster beams, particle sparks, synthetic biopolymer coolant sprays, compute-driven sorting. |
| **Audio, HUD & Buffer Margin** | CPU / GPU Combined | **\<= 1.90 ms** | Dynamic audio mixing, UI composition, Godot `Control`/CanvasItem HUD rendering, and thread sync safety buffer. |
| **TOTAL UNIFIED FRAME TIME** | **System Baseline** | **\<= 16.60 ms** | **Target: Solid 60.00 FPS.** Strict frame-time variance ceiling of 0.06 ms. |

