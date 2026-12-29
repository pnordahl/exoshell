# **EXOSHELL — Master Production Roadmap & Vertical Slice Execution Plan**

Production Blueprint: Parallel Speed to Fun, Disciplined Scale to AAA Architecture, Workstreams, and Execution Protocol

# **1\. Production Philosophy: Parallel Speed to Fun, Disciplined Scale to AAA**

Traditional fighting game development schedules allocate 12 to 18 months solely to realize a synchronized, playable rollback vertical slice. This inefficiency stems from structural coupling: the simulation engine, frame-data logic, netcode state serialization, client viewports, and asset rigs are historically constructed as sequential dependencies.

```
TRADITIONAL LINEAR PIPELINE (12–18 Months to Playable Rollback)
[ Core Sim Engine ] ➔ [ Moveset Logic ] ➔ [ Netcode Integration ] ➔ [ UI / Art Implementation ]

EXOSHELL PARALLEL ANTIGRAVITY ENGINE
/contracts/ (Frozen FrameSnapshot, MoveDef, AssetManifest)
  ├── WS1: sim-core (Deterministic State & Overclock)
  ├── WS2: netcode (GGPO Rollback & Sync Harness)
  ├── WS3: fighters (VEX-09, KILN-4, NULL-0, Optic Kane)
  ├── WS4: rendering (2.5D Camera & Shaders)
  ├── WS5: audio (Procedural SFX & Dynamic Mix)
  ├── WS6: ui (Frame Meter & Swiss-Grid HUD)
  ├── WS7: qa-fuzzing (Fuzzers & Sweeps)
  └── WS8: art-pipeline (Blender MCP & L1–L4 Tiers)
  ➔ [ 2-Week Rollback Greybox ] ➔ [ 6-Week Vertical Slice ] ➔ [ 12-Week AAA Benchmark ]
```

EXOSHELL circumvents sequential lockups by strictly isolating the zero-allocation, deterministic `sim-core` behind language-agnostic data schemas. By executing eight parallel Antigravity workstreams against validated `/contracts/`, the production schedule hits aggressive milestones without compromising competitive integrity:

* **Playable Rollback Greybox:** Achieved at Day 14 (Week 2).  
* **4-Fighter Vertical Slice:** Feature-complete competitive loop at Week 6\.  
* **AAA Look-Dev Benchmark ("The Golden Fighter"):** Full physical and visual standard at Week 12\.  
* **Full 12-Fighter Launch Candidate:** Master certification achieved within 9 to 12 months.

# **2\. Phase-by-Phase Master Schedule**

| Phase | Timeline | Core Focus | Primary Deliverables | Exit Verification Gate |
| :---- | :---- | :---- | :---- | :---- |
| **Phase 0** | Days 1–3 | Contract Freeze & Antigravity Setup | Frozen `/contracts/`, compiling 8-package monorepo skeleton, `/.agents/rules.md`, CI test harness. | Clean compilation across all 8 workspaces; zero-warning 60 FPS headless tick execution. |
| **Phase 1** | Days 4–14 | 2-Week Greybox Playable | Deterministic movement, Overclock engine, GGPO rollback sync, Vex-09 and Kiln-4 prototypes, Training Meter. | Milestone M1: 2-player rollback over 10,000 frames at locked 60 FPS with 0 desyncs; verified frame meter. |
| **Phase 2** | Weeks 3–6 | 4-Fighter Playable Vertical Slice | NULL-0, Optic Kane, 3 blockout stages, dynamic super cameras, automated headless fuzzing suites. | Milestone M2: Balanced 4-archetype build verified by 1,000 nightly AI sweeps; ready for FGC/investor evaluation. |
| **Phase 3** | Weeks 7–12 | AAA Look-Dev Benchmark | L4 asset fidelity for VEX-09 and Deck 09 // Rainfall, graphic-realist cel/PBR shaders, smear frames, CI asset linters. | Milestone M3: 4K 60 FPS side-by-side matches competitive readability and visual weight targets. |
| **Phase 4** | Months 4–8 | Full Roster & Live Systems | 12 launch characters, 8 stages, ranked crossplay matchmaking, replay takeover, arcade progression. | Milestone M4: Content complete; all 12 characters pass automated hit-state and combo parity verification. |
| **Phase 5** | Months 9–12 | Closed Beta, Tuning & Cert | FGC beta stress telemetry, balance patches, shader precompilation caches, console platform certification. | Release Candidate: 100k-frame zero-desync stress clearance; first-pass console cert compliance. |

## **Phase 0: Contract Freeze & Antigravity Control Plane (Days 1–3)**

* **Objective:** Eliminate integration divergence across parallel workstreams prior to code generation.  
* **Core Deliverables:**  
  * Immutable `/contracts/` exports: `FrameSnapshot.fbs` (exact bit-level world state serialization), `MoveDef.json` (schema governing frame startup, active windows, recovery, cancels, flags), and `AssetManifest.json` (binding bones, hitboxes, sockets, audio events).  
  * Compiling monorepo workspace containing zero-dependency package roots for all eight parallel tracks: `sim-core`, `netcode`, `fighters`, `rendering`, `audio`, `ui`, `qa-fuzzing`, and `art-pipeline`.  
  * Strict developer boundary configurations via `/.agents/rules.md` explicitly disallowing floating-point arithmetic, system clock access, and non-deterministic collections inside `sim-core`.  
  * Headless Continuous Integration harness running virtual 60 FPS clock cycles on pull request triggers.  
* **Antigravity Execution Mode:** `/teamwork` scoping sessions with automated Critic and Auditor roles enforcing interface parity across memory boundaries.  
* **Exit Gate:** All eight package skeletons compile cleanly; headless runner verifies 1,000 ticks without dynamic memory allocation post-initialization.

## **Phase 1: The 2-Week Greybox Playable (Days 4–14)**

* **Objective:** Validate input responsiveness, Street Fighter-grade neutral weight, Overclock resource dynamics, and peer-to-peer rollback resilience.  
* **Parallel Execution Tracks:**  
  * *WS1 (sim-core):* Core character mechanics: lateral friction, 45-frame jump arcs, pushbox collisions, hurtbox/hitbox collision pipelines, hit-stop indexing, blockstun tables, throw mechanics, Overclock generation, and Meltdown state logic.  
  * *WS2 (netcode):* Integration of GGPO/GGRS rollback libraries; setup of automated 7-frame forced rollback synchronization tests in CI.  
  * *WS3 (fighters):* Foundational movesets for Vex-09 (balanced Shoto archetype: fireball, anti-air uppercut, forward-advancing strike) and Kiln-4 (command Grappler archetype: armored advances, tick throws, command grabs).  
  * *WS4 & WS6 (rendering & UI):* High-readability 2.5D orthographic greybox viewer, tracking camera rig with dynamic zoom, health/resource bars, and a frame-by-frame Training Mode visual data bar.  
  * *WS5 (audio):* Dynamic procedural impact audio engine wired directly to hit-stop trigger contracts.  
  * *WS8 (art-pipeline):* Nano Banana L1 visual generation pipeline anchored by the approved flagship 2.5D keyframe (`docs/art/keyframe-deck09-rainfall-v1.jpg`), enforcing the "Graphic Redline" (*Marathon* × *Edgerunners* × *Blade Runner*) aesthetic (strict no-steampunk and no-gothic/religious ban), stage mood boards, and Swiss-grid HUD style frames.  
* **Exit Gate (Milestone M1):** Two human operators complete remote peer-to-peer rollback matches (Vex-09 vs. Kiln-4) at locked 60 FPS over 10,000 frames with zero state desynchronizations and a validated training mode data display.

## **Phase 2: 4-Fighter Playable Vertical Slice (Weeks 3–6)**

* **Objective:** Deliver an externally demonstrable fighting game vertical slice featuring four distinct competitive archetypes, L2 geometric visual blockouts, and balance telemetry.  
* **Core Deliverables:**  
  * *Roster Expansion:* Implement NULL-0 (Rushdown archetype: air dashes, multi-hitting mixups, cancelable slide) and Optic Kane (Zoner archetype: survey drone traps, scanline beams, defensive pushback barriers) using `/swarm` fighter scripting subagents.  
  * *Stage Environments:* Deliver three L2 blockout stages complete with atmospheric volumetric lighting: Deck 09 // Rainfall, Maglev 00, and Test Bay 04.  
  * *Cinematic Supers:* Integrate Level 1 through Level 3 Override Super executions (*Flashpoint*, *Root Override*, *Flatline*) featuring fixed-point camera offsets and cinematic freeze frames returning smoothly to neutral projection.  
  * *Telemetry Automation:* WS7 deploys headless `/run-workflow` pipelines processing 1,000 daily AI-vs-AI mirror and matchup simulations alongside deep fuzzer suites designed to isolate infinite combo loops and frame traps.  
* **Exit Gate (Milestone M2 — Vertical Slice):** A standalone 4-fighter build suitable for external fighting game community playtesting, executive sign-off, publisher presentations, and specialized external art vendor onboarding.

## **Phase 3: AAA Look-Dev Benchmark ("The Golden Fighter") (Weeks 7–12)**

* **Objective:** Establish the undisputed visual, acoustic, and technical ceiling on one flagship fighter and one fully realized arena.  
* **Core Deliverables:**  
  * *Flagship Character Execution:* Principal Character Artists, Combat Animators, VFX Artists, and Technical Sound Designers elevate VEX-09 from L2 blockout to L4 AAA fidelity.  
  * *Flagship Arena Execution:* Polish Deck 09 // Rainfall to final release specifications with layered visual storytelling, dynamic background telemetry monoliths, and reacting industrial hazards.  
  * *Rendering Systems:* Standardize the proprietary "Graphic Redline" (*Marathon* × *Edgerunners* × *Blade Runner*) graphic-realist cel/PBR hybrid shader (hand-drawn edge outlines, ceramic/polymer material contrast, stepped Overclock afterimages, hyper-cyan/volt speed-smear deformers, chromatic aberration, wet-surface SSR, white nitrogen coolant bursts, synthetic biopolymer sprays, volumetric rain & drone searchlights), micro-freeze hit-stop VFX, and dynamic industrial/IDM FMOD/Wwise audio mix matrix.  
  * *Pipeline Enforcement:* WS8 translates visual benchmarks into automated CI linters via Blender MCP integration, establishing rigid verification rules for silhouette contrast, bone limits, socket definitions, and strict 1:1 keyframe timing against the core simulation engine.  
* **Exit Gate (Milestone M3 — AAA Visual Bar):** Side-by-side 4K 60 FPS captures of VEX-09 in Deck 09 // Rainfall clear visual benchmarks for fighting-game spatial clarity, physical weight, and competitive read integrity.

## **Phase 4: Full Roster Production & Live Systems (Months 4–8)**

* **Objective:** Scale verified asset creation pipelines across the remaining character roster and integrate global live-service multiplayer infrastructure.  
* **Core Deliverables:**  
  * *Roster Scaling:* Author and integrate remaining eight fighters in staggered three-week production batches utilizing external visual production vendors checked continuously by internal technical art directors.  
  * *Environments:* Complete five secondary battle environments to establish the full eight-stage launch suite.  
  * *Competitive Online Systems:* Implement rollback matchmaking clusters, ELO-based ranked progression, crossplay protocol translation, and deterministic replay capture with live mid-match replay takeover capability.  
  * *Single-Player Modes:* Complete the single-player Arcade mode featuring branching narrative paths, combo training trials, and CPU behavior tiers driven by neural-guided state trees.  
* **Exit Gate (Milestone M4 — Feature & Content Complete):** Complete 12-fighter roster and 8 stages functioning identically across local and remote game loops with full online infrastructure online.

## **Phase 5: Closed Beta, Frame-Data Tuning & Certification (Months 9–12)**

* **Objective:** Execute large-scale network stress validation, refine competitive game balance using live play telemetry, compile hardware profiles, and achieve console certification.  
* **Core Deliverables:**  
  * *Closed Network Tests:* Stage targeted public betas to stress rollback arbitration servers and aggregate real-world telemetry across diverse network conditions.  
  * *Competitive Calibration:* Fine-tune startup frames, recovery windows, pushback distances, and damage scaling models based on tournament-tier telemetry.  
  * *Platform Optimization:* Construct deterministic Warm-Up PSO (Pipeline State Object) caches to eliminate runtime shader compilation stuttering; lock 60.0 FPS execution floors across target baseline consoles and min-spec PCs.  
  * *Master Certification:* Submit gold master candidates to platform holders, clearing Sony, Microsoft, and Steam verification suites.  
* **Exit Gate (Milestone M5 — Gold Master):** Zero technical waiver requirements during platform certification, 100,000 consecutive frames cleared in network torture tests without desyncs, and finalized Day-1 patch readiness.

# **3\. Quantitative AAA Definition of Done (Release Quality Gates)**

To ensure EXOSHELL maintains tournament-grade competitive integrity, every candidate build must clear a series of quantitative quality gates. Failure on any single parameter halts promotional deployment automatically.

| Dimension | Target Metric | Verification Method | Enforcement Layer |
| :---- | :---- | :---- | :---- |
| **Simulation Determinism** | 0 desyncs across 100,000 consecutive frames under 7-frame forced rollback. | Automated headless multi-client simulation in CI running random input generators. | Blocking Pull Request Gate |
| **Performance & Pacing** | 60.0 FPS locked (99.9th percentile frame time \< 16.2 ms); 0 ms shader compilation hitching. | Hardware test benches running automated 8-minute high-load playback scripts. | Weekly Engine Benchmark |
| **Input Responsiveness** | Local display latency \< 3 frames (50 ms); input buffer depth fixed at 4 frames. | High-speed optical tracking (1000 FPS) paired with USB hardware oscilloscope logs. | Milestone Release Audit |
| **Competitive Tooling** | Live Frame Meter, Hitbox/Hurtbox visualizers, Input Stream, Replay Takeover. | Automated UI verification test suites checking data register parity against `sim-core`. | Feature Complete Gate |
| **Visual Readability** | 100% pass mark on contrast thresholds and emissive tell visibility across all stages. | Automated Blender/Engine MCP camera passes auditing luminance ratios in frame ranges. | Asset Check-in Linter |
| **Memory Footprint** | Static memory allocation post-match initialization; zero GC pauses in combat loop. | Continuous profiling via memory profilers checking for heap allocations during matches. | Blocking Commit Gate |

# **4\. Top Production Risks & Mitigations**

```
RISK IMPACT MATRIX
High Impact   │ [R1: Visual Identity]     [R4: Late Rollback Desync]
              │
              │ [R3: "Floaty" Feel]       [R5: Roster Scope Creep]
              │
Low Impact    │                           [R2: Parallel Conflicts]
              └──────────────────────────────────────────────────
                Low Probability           High Probability
```

## **Risk 1: "AI Slop" Visual Identity Degradation**

* **Root Cause:** Over-reliance on generative AI platforms for production-ready asset modeling, leading to inconsistent art direction, non-functional anatomy, and visual noise.  
* **Severity:** Critical (Product Identity)  
* **Mitigation Strategy:** Restrict the Nano Banana pipeline strictly to Level 1 concepting, tonal styleboards, and throwaway UI proxies during Phase 0 and Phase 1\. All final production models (L3/L4), skeletal meshes, and fighting animation assets must be manually authored and polished by experienced game combat artists adhering strictly to the locked cel-ramp shader and asset contracts.

## **Risk 2: Parallel Workstream Divergence & Git Merge Hell**

* **Root Cause:** Eight autonomous subagents and multiple external contributors modifying interlinked simulation, animation, and UI code simultaneously.  
* **Severity:** High (Engineering Velocity)  
* **Mitigation Strategy:** Enforce absolute domain boundaries anchored by the immutable `/contracts/` layer. Workstreams operate in physically partitioned root packages with zero cross-imports except through generated interface bindings. Moveset data must reside in character-specific folders with strict automated schema verification running before branch merges.

## **Risk 3: "Floaty" Neutral & Disconnect from Fighting Fundamentals**

* **Root Cause:** Programmatic character positioning failing to capture the physical weight, grounded friction, and momentum transitions required by the genre.  
* **Severity:** Critical (Core Gameplay Loop)  
* **Mitigation Strategy:** Mandate daily 15-minute director play sessions utilizing voice-assisted game adjustments. Enforce non-negotiable hard metrics: jump arcs capped strictly at 42–45 frames, forward dashes responsive within 18–22 frames, and impact hit-stops matched frame-for-frame to competitive 2D fighting standards from Day 4 onward.

## **Risk 4: Late-Stage Netcode Rollback Desynchronizations**

* **Root Cause:** Subtle introduction of non-deterministic runtime operations (e.g., standard IEEE floating-point math, non-sorted entity iterators, persistent static state) into gameplay logic.  
* **Severity:** Fatal (Competitive Architecture)  
* **Mitigation Strategy:** Implement automated static analysis linters in `/.agents/rules.md` prohibiting non-fixed-point mathematical operations, standard unordered dictionaries, and hardware system queries inside `sim-core`. Enforce an automated nightly test running 100,000 ticks of randomized dual-seat inputs under variable 1–8 frame network rollback conditions.

## **Risk 5: Launch Roster Scope Explosion**

* **Root Cause:** Attempting to match legacy 30-character rosters, resulting in unfinished character kits, diluted playstyles, balance failures, and asset delivery bottlenecks.  
* **Severity:** High (Production Schedule)  
* **Mitigation Strategy:** Commit to a razor-sharp launch roster of 10 to 12 fully differentiated fighters built on defined archetype poles (Shoto, Grappler, Rushdown, Zoner). Lock production gates at the 4-character vertical slice until competitive viability and mechanical depth are verified by FGC telemetry.

# **5\. Day-1 Antigravity Launch Checklist (Exact First Commands)**

Follow this precise sequence to initialize the project infrastructure, generate interface boundaries, and launch parallel execution workstreams.

## **Step 1: Initialize Monorepo & Trust Environment**

Execute workspace creation and establish trusted permission policies:

```
# Initialize root workspace directory
mkdir -p exoshell && cd exoshell
git init

# Launch Google Antigravity session
agy workspace:init --trust --mode=monorepo
```

## **Step 2: Phase 0 Contract Freeze & Policy Generation**

Generate interface boundaries, agent instructions, and package roots via `/teamwork`:

```
# Execute within Antigravity Prompt Console:
/teamwork "Execute Phase 0 for EXOSHELL according to Document 02 (Technical Architecture). 
Freeze /contracts/ with schemas for FrameSnapshot, MoveDef, and AssetManifest. 
Generate /.agents/rules.md with zero-float, zero-allocation, deterministic rules for sim-core. 
Instantiate 8 clean compiling package skeletons (WS1-WS8). 
Configure CI determinism harness to run a 60 FPS headless tick test."
```

## **Step 3: Spawn Parallel Workspaces via Agent Manager**

Spin up dedicated, isolated development branches across core workstreams:

```
# Branch out parallel workstream tracking
agy agent:spawn --name="WS1-SimCore" --branch="ws1-sim-core" --focus="/packages/sim-core"
agy agent:spawn --name="WS2-Netcode" --branch="ws2-netcode" --focus="/packages/netcode"
agy agent:spawn --name="WS4-Render" --branch="ws4-rendering" --focus="/packages/rendering"
agy agent:spawn --name="WS6-UI" --branch="ws6-ui" --focus="/packages/ui"
agy agent:spawn --name="WS8-ArtPipe" --branch="ws8-art-pipeline" --focus="/packages/art-pipeline"
```

## **Step 4: Launch Fighter Moveset Swarm**

Deploy autonomous subagents to generate the foundational combat loop:

```
# Launch multi-agent swarm in Antigravity Prompt Console:
/swarm "Implement Phase 1 Day 4-14 Greybox deliverables.
@sim-worker: Flesh out /packages/sim-core physics, pushboxes, hitboxes, hit-stop tables, and Overclock gauge.
@vex09-worker: Implement Vex-09 Shoto moveset according to MoveDef contracts.
@kiln4-worker: Implement Kiln-4 Grappler moveset according to MoveDef contracts.
@verifier: Build headless test harness running Vex vs Kiln for 10,000 frames to verify 0 desyncs."
```

## **Step 5: Escalate Netcode Engine & Register QA Automation**

Trigger accelerated rollback implementation and continuous validation pipelines:

```
# Boost netcode integration velocity
/boost "Accelerate WS2 GGRS/GGPO rollback netcode integration. Ensure FrameSnapshot state save/restore executes under 0.8ms."

# Register continuous headless QA sweep workflow
/run-workflow --cron="0 2 * * *" --file="./scripts/ci/nightly_balance_sweep.py" --notify="team-qa@exoshell.internal"
```

