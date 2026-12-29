# **EXOSHELL — Antigravity Parallel Workstreams & Orchestration Playbook**

# **Executive Summary: Parallel Velocity via Multi-Agent Systems**

This playbook defines the architecture, workspace isolation contracts, and execution cadences required to construct **EXOSHELL** at maximum velocity using Google Antigravity. By leveraging deterministic simulation, contract-first interfaces, and decoupled workstreams, an autonomous fleet of agents operates in continuous parallel without architectural drift, context fragmentation, or integration deadlock.

# **1\. Core Philosophy: How to Achieve Maximum Parallelism in Antigravity**

Most software teams experience diminishing returns with autonomous agents because they operate within a single, sequential context window. That model leads to prompt pollution, unintended cross-file mutations, and blocking human approvals. In Google Antigravity, maximum operational throughput is achieved via **Contract-First Decomposition \+ Multi-Pattern Orchestration**:

* **Freeze Contracts First (`/teamwork`):** Lock interfaces within `/contracts/` using adversarial Critic/Auditor pairs before downstream agents write implementations. Once schemas, memory layouts, and data contracts are frozen, downstream workers do not guess signatures.  
* **One Workspace / Directory Ownership per Agent (`Agent Manager` \+ `/swarm`):** Mitigate branch drift and merge contention by assigning each worker an exclusive package boundary. Every agent workspace possesses an automated `@verifier` that executes target tests prior to exposing changes to integration branches.  
* **Fresh Context Windows per Worker:** Ephemeral `/swarm` workers prevent token bloat, isolate file access to explicit scope boundaries, and wind down to zero resource utilization when blocked or awaiting review.  
* **Escalate Hard Bugs to `/boost`:** Avoid wasting standard agent cycles on non-deterministic bugs, state desynchronization, or multi-threaded buffer races. Dispatch `/boost` (implement challenge fix re-verify) directly against edge regressions.  
* **Automate Verification via `/run-workflow`:** Eliminate human playtesting as a prerequisite for development iteration. Execute headless test sweeps using Python-orchestrated `parallel()` and `pipeline()` verification suites directly on headless game state.

# **2\. The 8 Parallel Workstreams (Master Matrix)**

| Workstream ID & Name | Owned Directory | Antigravity Pattern | Primary Deliverables | Automated Verification Gate | Parallelism Unlock |
| :---- | :---- | :---- | :---- | :---- | :---- |
| **WS1 — Deterministic Combat Core** (`sim-core`) | `/packages/sim-core/` | `/swarm` \+ `/boost` | Fixed-point physics, combat state machine, hit/hurt/pushbox resolver, combo scaling, Thermal Core/Override systems. | 100% unit test coverage; strict deterministic replay hash parity over 50,000 synthetic frames. | Zero dependencies on graphics, audio, or networking. Operates completely in isolation. |
| **WS2 — Rollback Netcode & Replay Engine** | `/packages/netcode/` | `/boost` | GGRS/GGPO rollback adapter, ring-buffered input delay/prediction, desync fuzzer, binary replay serialization. | 10,000-frame forced 7-frame rollback checksum parity test with 0 desync assertions. | Builds entirely against WS1's frozen `GameState` trait and snapshot interface. |
| **WS3 — Fighter Movesets & Frame-Data Compiler** | `/data/fighters/*` | `/swarm` (1 worker per fighter) | Declarative YAML/JSON move DSL compiler; 4 launch fighters: VEX-09, NULL-0, KILN-4, Optic Kane. | Automated frame-data linter: enforces non-negative recovery, cancel loops, hit-stun balance bounds. | All 4 fighters authored concurrently in independent directories by isolated agents. |
| **WS4 — 2.5D Renderer, Camera & Shaders** | `/client/rendering/` | `Agent Manager` Workspace \+ Vision | Stepped-animation driver, dynamic combat camera, rim-light silhouette shader, hit-sparks, decals, parallax. | Headless screenshot differential testing; fixed 60 FPS GPU frame-budget validation. | Driven entirely by mocked or recorded `FrameSnapshot` streams from Day 1\. |
| **WS5 — Audio Engine & Hit-Stop Game Feel** | `/client/audio/` | `Agent Manager` Workspace | Event-driven SFX router, hit-stop audio freeze layering, dynamic low-health/Thermal Lock stem mixer. | 100% exhaustiveness check matching all `SfxTrigger` enum values; zero missing audio handles. | Consumes event-stream interfaces without requiring running combat simulations. |
| **WS6 — UI, HUD, Frame Meter & Menus** | `/client/ui/` | `/swarm` \+ UI Concepting | Swiss-grid HUD (Health, 6-Cell Thermal Core, 3-Stock Override), active frame meter, character select, rematch state. | Headless viewport screenshot validation across standard aspect ratios (16:9, 21:9 at 1080p and 4K). | Consumes mock JSON snapshots decoupled from actual combat loop execution. |
| **WS7 — AI Opponents & Balance Telemetry** | `/tools/qa-sim/` | `/run-workflow` (`parallel()` \+ `pipeline()`) | Tiered behavior trees (Rookie to Grandmaster), 1,000-match headless matrix, frame-trap & infinite detector. | Nightly automated win-rate matrix generation; fuzzing detector assertion sweeps. | Executes headless `sim-core` binaries at 500x real-time speed. |
| **WS8 — Art Pipeline & Asset Swapper** | `/tools/art-pipeline/` | Custom Subagents \+ Blender MCP | Concept generator, Blender glTF rig & socket export CLI, texture/polycount linter, `AssetManifest` swapper. | Zero-warning asset ingestion CLI execution run on every asset commit. | Decouples gameplay logic from visual fidelity; supports hot-swapping L0 primitives to L4 assets. |

# **3\. Dependency Graph & Parallel Wave Execution**

Execution is divided into four distinct phases. Progression between waves is governed by automated verification gates.

## **Wave Execution Timeline**

| Wave Stage | Timeline | Primary Objective | Key Deliverables & Gates |
| :---- | :---- | :---- | :---- |
| **Wave 0** | Days 1–3 | Contract Freeze & Skeleton Repo | Single `/teamwork` session locks `/contracts/`, CI runner rules, and `/.agents/rules.md`. Compiling stubs for all 8 directories committed. |
| **Wave 1** | Days 4–14 | 8-Way Fan-Out (Greybox Playable) | Full concurrent activation across all 8 workstreams. Client systems utilize mocked `FrameSnapshot` streams. Gate: **Greybox 2-Fighter Local & Rollback Playable**. |
| **Wave 2** | Weeks 3–6 | Fighter Fan-Out & Vertical Slice | WS3 instantiates 4 dedicated fighter workers. WS8 promotes L0 primitives to L2 3D stepped rigs. WS7 begins nightly balance fuzzing. Gate: **4-Fighter Playable Vertical Slice**. |
| **Wave 3** | Weeks 7–12+ | AAA Look-Dev & Production Polish | External human artists interface with WS8's ingestion pipeline. Antigravity worker fleet enforces regression boundaries and performance budgets. |

## **Wave 0 — Contract Freeze & Skeleton Repo (Days 1–3)**

The human technical director initiates a `/teamwork` session with Critic and Auditor subagents to establish root boundaries:

* Finalize binary specifications for `FrameSnapshot`, `CombatEvent`, `FighterDefinition`, and `InputBuffer`.  
* Build and compile stubbed crates and packages for all eight workspace destinations.  
* Establish deterministic CI infrastructure to reject non-deterministic dependencies (e.g., standard clock calls, unsorted hash structures).

## **Wave 1 — Maximum 8-Way Fan-Out (Days 4–14)**

All eight workstreams initialize simultaneously across their respective boundaries:

* **Simulation Core (WS1):** Implements integer-based movement, hurtbox/hitbox spatial detection, and deterministic state evolution.  
* **Netcode Engine (WS2):** Implements save-state serialization and memory rewind ring-buffers against mock traits.  
* **Front-End Workstreams (WS4, WS5, WS6):** Develop against static `FrameSnapshot` JSON mocks. UI layout, render transforms, and SFX dispatch systems are built without requiring real combat compilation.  
* **Sync Gate (Day 14):** Merge WS1, WS2, and initial greybox assets from WS8. Verification: Two-player local and rollback loop matches running with zero desyncs over 1,000 continuous frames.

## **Wave 2 — Fighter Multiplication & Proxy-to-3D Slice (Weeks 3–6)**

* **WS3 Expansion:** Four independent `/swarm` workers generate movesets for VEX-09, NULL-0, KILN-4, and Optic Kane concurrently.  
* **Asset Promotion (WS8):** Automated conversion of proxy models to L1/L2 stepped skeletal meshes with export-validated bone weights.  
* **Automated QA (WS7):** Nightly execution of `nightly_balance_sweep.py` simulating 1,000 headless AI matches to identify infinite combos and unscaled damage bugs.  
* **Sync Gate (Week 6):** Complete **4-Fighter Playable Vertical Slice** featuring combat state, functional HUD, stepped 3D playback, and operational netcode.

## **Wave 3 — AAA Look-Dev Polish & Production Scaling (Weeks 7–12+)**

* Production assets (high-poly models, final audio stems, visual hit-sparks) are piped into `/tools/art-pipeline/`.  
* Antigravity workers maintain core integrity by rejecting any PR that violates frame-budget constraints, degrades rollback performance, or invalidates deterministic checksums.

# **4\. Antigravity Control Plane Configuration (`/.agents/`)**

## **Workspace Rules (`/.agents/rules.md`)**

```
# EXOSHELL Engine Rules

1. DETERMINISM ENFORCEMENT (/packages/sim-core/):
   - Never introduce 32-bit or 64-bit IEEE-754 floating-point operations.
   - Use fixed-point integer types exclusively (`FixedI32<16>`).
   - Unordered containers (`std::collections::HashMap`, `HashSet`) are banned.
   - Use ordered maps (`BTreeMap`, `BTreeSet`) or index-keyed pre-allocated arrays.
   - Do not call system time, external device entropy, or thread-local contexts.

2. WORKSPACE BOUNDARY INTEGRITY:
   - Agents are strictly confined to their assigned directories.
   - Cross-workstream modifications must be mediated via contracts in `/contracts/`.
   - Modifying files in `/contracts/` requires human approval via the Agent Manager Inbox.

3. ASSET PIPELINE ABSTRACTION:
   - Never hardcode file paths to asset meshes, audio files, or VFX shaders in combat code.
   - Route all asset queries through `AssetManifest::resolve(asset_id)`.
   - Default fallbacks to L0 proxy structures are mandatory if high-resolution assets are absent.

4. AUTOMATED PREREQUISITES:
   - Pull requests must include an automated verification test.
   - Logic changes in `sim-core` require a deterministic hash regression check.
```

## **Custom Subagents (`/.agents/agents/`)**

### **1\. Frame-Data Auditor (`/.agents/agents/frame-data-auditor.md`)**

```
---
name: frame-data-auditor
description: Audits fighter frame-data definitions against competitive game invariants.
tools: [read_file, run_terminal_command]
---
You are an elite fighting game balance engineer and systems auditor.
Verify fighter definition files (*.fighter.yaml) against the following invariants:
1. Startup + Active + Recovery must strictly equal Total_Frames.
2. Startup frames cannot be lower than 3 frames for any standard normal.
3. Invulnerable frames must have explicit resource costs (e.g., Override/Thermal Core burn).
4. Throw hitboxes must never intersect aerial-only hurtboxes.
5. Hit-stun scaling must strictly decay by >=12% per combo step to prevent true infinites.
Flag any violation with exact file, move ID, frame index, and recommended adjustment.
```

### **2\. Determinism Verifier (`/.agents/agents/determinism-verifier.md`)**

```
---
name: determinism-verifier
description: Detects sources of simulation desynchronization and non-determinism.
tools: [read_file, run_terminal_command]
---
You are an expert low-level systems engineer specializing in deterministic simulation.
Analyze changes submitted to `/packages/sim-core/` and `/packages/netcode/`:
1. Search diffs for floating-point instructions, hardware random calls, or unordered structures.
2. Execute the verification suite: `cargo test --package sim-core --test determinism`.
3. Run the forced 7-frame rollback fuzzing harness over 10,000 synthetic frames.
4. If a checksum disparity occurs, isolate the diverging frame state and identify the field.
Reject any patch failing state hash verification.
```

### **3\. Technical Art Gatekeeper (`/.agents/agents/tech-art-gatekeeper.md`)**

```
---
name: tech-art-gatekeeper
description: Validates 3D models, rigs, and animations against game engine budgets.
tools: [read_file, run_terminal_command]
---
You are an expert technical artist auditing incoming assets in `/tools/art-pipeline/`:
1. Enforce polycount limits: Character base mesh <= 45,000 triangles.
2. Verify skeleton bone budget: Maximum 96 bones per fighter rig.
3. Confirm socket compliance: Ensure `head_socket`, `l_hand_socket`, `r_hand_socket`, and `root_motion` nodes exist.
4. Verify texel density: 2048x2048 PBR maps; no uncompressed 4K textures allowed without approval.
Execute validation via `python /tools/art-pipeline/audit_mesh.py --file <path>`.
```

### **4\. Visual Diff Reviewer (`/.agents/agents/visual-diff-reviewer.md`)**

```
---
name: visual-diff-reviewer
description: Performs headless browser/viewport capture to catch UI and rendering regressions.
tools: [read_file, take_screenshot, run_terminal_command]
---
You are a front-end QA specialist auditing rendering and UI integrity.
1. Spin up the client runtime in headless test mode: `npm run client:headless-test`.
2. Capture standardized frames across 16:9 and 21:9 viewports for:
   - Neutral Stance
   - Counter-hit Impact (evaluating hit-sparks and screen shake)
   - Meltdown State (evaluating post-process rim-lighting)
   - Super Freeze Resolution
3. Check for HUD layer overlap, clipping, or unreadable frame-meter states.
4. Output a side-by-side visual difference artifact for review in the Agent Manager Inbox.
```

## **Dynamic Workflows (`/run-workflow` Python Recipes)**

### **Nightly Balance Sweep (`/tools/qa-sim/workflows/nightly_balance_sweep.py`)**

```py
from antigravity import workflow, parallel, pipeline

@workflow(name="nightly_balance_sweep")
def nightly_balance_sweep():
    fighters = ["vex-09", "null-0", "kiln-4", "optic-kane"]
    matchups = [(f1, f2) for f1 in fighters for f2 in fighters]

    # Step 1: Execute all 16 character matchups in parallel headless runs
    @parallel
    def run_matchup(matchup):
        p1, p2 = matchup
        cmd = f"sim-runner --p1={p1} --p2={p2} --matches=200 --speed=500 --out=results/{p1}_vs_{p2}.json"
        return workflow.run_command(cmd)

    raw_results = run_matchup.map(matchups)

    # Step 2: Ingest results through balance auditor agent
    @pipeline
    def analyze_and_patch(data):
        summary = workflow.run_agent(
            agent="frame-data-auditor",
            prompt=f"Analyze these matchup metrics and flag win rates exceeding 55%: {data}"
        )
        workflow.create_artifact(
            name="Balance_Report.md",
            content=summary
        )
        return summary

    return analyze_and_patch(raw_results)
```

### **Fighter Ingestion Pipeline (`/tools/art-pipeline/workflows/fighter_ingestion_pipeline.py`)**

```py
from antigravity import workflow, pipeline

@workflow(name="fighter_ingestion_pipeline")
def fighter_ingestion_pipeline(fighter_id: str):
    # Step 1: Lint Frame Data
    lint_res = workflow.run_command(f"python /tools/qa-sim/lint_fighter.py --fighter={fighter_id}")
    if lint_res.exit_code != 0:
        raise ValueError(f"Frame data validation failed: {lint_res.stderr}")

    # Step 2: Compile Binary Tables
    workflow.run_command(f"compile-moveset --source=/data/fighters/{fighter_id} --out=/build/moves/{fighter_id}.bin")

    # Step 3: Run 500-Frame Fuzz Test
    fuzz_res = workflow.run_command(f"sim-runner --fuzz --fighter={fighter_id} --frames=500")
    if fuzz_res.exit_code != 0:
        raise RuntimeError(f"Fuzz test surfaced runtime crashes: {fuzz_res.stderr}")

    # Step 4: Asset Manifest Validation
    manifest_audit = workflow.run_command(f"python /tools/art-pipeline/verify_manifest.py --fighter={fighter_id}")
    
    return workflow.create_artifact(
        name=f"Ingestion_Summary_{fighter_id}.md",
        content=f"Ingestion complete. Status: {manifest_audit.stdout}"
    )
```

# **5\. Human Director Role: Managing the Agent Fleet via Inbox**

In this development model, the human technical lead functions as a **Creative and Architectural Director** rather than a syntax-level coder. By offloading test generation, implementation, and cross-checking to autonomous agents, the director steers the production loop through high-level oversight.

## **Operating Cadence**

1. **Inbox-Driven Gate Reviews (`Alt + J` / `Ctrl + K`):**  
   Review proposed interface diffs and architectural plans in batch. Reject or merge pull requests based on automated test runs and gatekeeper summaries. Never resolve line-by-line syntax manually when an agent verifier can do it.  
2. **Game Feel ("Juice") Calibration via Voice Mode (`Ctrl + M`):**  
   Run the local client build daily for 15 to 20 minutes with a controller. Provide directed, qualitative feedback using inline voice input directly on frame data artifacts:  
   * *"Vex-09's crouching Medium Kick feels weightless on block. Add 2 frames of hit-stop, reduce recovery by 1 frame, and increase hit-spark particle velocity by 25%."*  
     The system routes the transcription into a discrete `/swarm` task, which updates the YAML data tables and tests the changes automatically.  
3. **Strategic Architectural Escalation:**  
   If a concurrency race condition, netcode rollback artifact, or desync surfaces, avoid lengthy manual debugging sessions. Trigger `/boost` with the target checksum trace, letting the multi-pass challenge/fix cycle isolate and resolve the issue.

