# **EXOSHELL — Path to AAA Art, Animation & Visual Quality**

Production Architecture Blueprint: Bridging AI-Accelerated Prototyping to Undeniable 2.5D Fighting Game Craft

# **1\. The Core Visual Thesis: Avoiding "AI Slop" & Achieving True AAA Craft**

Rapid AI-assisted game development collapses visually when teams attempt to ship raw generative 2D sprites. Generative sprite sheets exhibit temporal jitter, broken anatomical topology, drifting light sources, and muddy kinetic impact. To establish genuine Triple-A visual fidelity on par with *Street Fighter 6* and *Guilty Gear \-Strive-*, *EXOSHELL* decouples **Speed-to-Playable** iteration from **Final Production Craft**.

The architecture establishes an immutable `AssetManifest` quality ladder powered by a **2.5D Hybrid 3D-to-2D Pipeline**. Combat-critical frame data and spatial mechanics are established instantly via functional greyboxes, while final on-screen visual artifacts are rendered via custom-shaded 3D assets animated with hand-crafted 2D principles.

## **Why 2.5D Hybrid Beats Pure Hand-Drawn 2D for AAA Scalability**

* **"Graphic Redline" Materiality (*Marathon* × *Edgerunners* × *Blade Runner*):** Real-time multi-pass shaders combine Bungie *Marathon*-inspired graphic realism (ceramic bone-white polymer shells, matte-obsidian carbon fiber, translucent acrylic armor casings, crisp Swiss industrial decals and hazard chevrons) and Studio Trigger hand-drawn edge linework/cel shadow ramps with *Blade Runner* neo-noir stage reactions (rain-slicked steel mesh grates, wet asphalt, fog-shrouded brutalist concrete, volumetric drone searchlights, and pressurized white nitrogen coolant vents).  
* **Stepped Keyframe Animation & Kinetic Trails (ArcSys / Trigger Technique):** 3D rigs are keyframed on stepped curves without mechanical linear interpolation. Animating on 2s and 3s with deliberate holds on anticipation and impact preserves snappy 2D cel silhouette expression while pairing cleanly with stepped Overclock afterimages, hyper-cyan/acid-volt motion smears, chromatic aberration, and dynamic tech-fabric physics.  
* **Cinematic Supers, Dynamic Cameras & Battle Damage:** Level 3 **Flatline** supers transition seamlessly from the locked orthographic 2.5D combat plane to full cinematic perspective sweeps. Persistent round damage (scuffed ceramic plating, scratched carbon fiber, micro-sparks, torn techwear, synthetic cyan-teal biopolymer coolant leaks) operates via decoupled overlay masks without redrawing hundreds of individual 2D frames per costume variant.

# **2\. The 5-Stage AAA Quality Ladder (`AssetManifest` Tiers)**

The production pipeline guarantees that combat designers never wait for final art assets, and visual artists never break underlying frame data or hurtbox geometry. Every asset advances through five verifiable tiers:

| Tier | Designation | Production Window | Core Deliverables & Pipeline Functions | Asset Gate Criteria |
| :---- | :---- | :---- | :---- | :---- |
| **L0** | Functional Greybox | Week 1–2 | Parametric capsule rigs, color-coded bounding volumes (Green: Hurtbox, Red: Hitbox, Yellow: Proximity, Blue: Throw). Real-time on-screen telemetry. | Neutral spacing, jump curves, walk speeds, and active frame windows locked in engine. |
| **L1** | Concept & Proxy Art | Week 2–4 | Rapid concept ideation via Antigravity Nano Banana integration. Approved flagship 2.5D gameplay keyframe (`docs/art/keyframe-deck09-rainfall-v1.jpg`), orthographic character sheets, Swiss-grid telemetry HUD mockups, and Graphic Redline color scripts. | Playtesters experience the *Marathon* × *Edgerunners* × *Blade Runner* tone with strict no-steampunk and no-gothic/religious compliance; silhouette readability approved by Art Director. |
| **L2** | 3D Blockout & Stepped Animatic Rig | Week 4–8 | Mid-poly base meshes rigged to standard combat skeletons in Blender. Principal combat animators lock Startup, Active, and Recovery key poses synced 1:1 to WS3 `MoveDef` tables. | 0-frame drift between 3D transforms and combat engine collision ticks; kinematic arcs approved. |
| **L3** | AAA Look-Dev & Shaders | Month 3–5 | High-resolution ZBrush sculpt bakes, game-ready retopology, custom Godot Forward+ GLSL graphic-realist cel/PBR hybrid shaders with hand-drawn edge outlines, `AreaLight3D` & wet-surface SSR stage lighting, smear-mesh attachments, stepped afterimage ghosting, dynamic fiber-optic/tech-fabric rigs. | Material parity with benchmark hero asset (VEX-09) and `keyframe-deck09-rainfall-v1.jpg`; PBR/cel draw calls validated within rendering budget. |
| **L4** | Polish, Micro-VFX & Optimization | Month 6–9 | Godot `GPUParticles3D` hit-sparks, white nitrogen coolant bursts & synthetic cyan-teal biopolymer sprays, native `Trail3D` kinetic strike ribbons, torrential vertical rain & puddle reflections, volumetric drone searchlights, screen-space chromatic aberration on Overclock/Perfect Deflects, and Godot Shader Baker PSO precompilation. | Sustained 60.0 FPS across target min-spec hardware; frame telemetry clean of hitches. |

# **3\. Art Direction Bible: "Graphic Redline" Style & Readability Rules**

Anchored by the locked flagship gameplay keyframe (`docs/art/keyframe-deck09-rainfall-v1.jpg`), *EXOSHELL* fuses *Marathon*'s stark graphic realism with *Edgerunners*' kinetic anime velocity and *Blade Runner*'s rain-drenched neo-noir scale. Because high-speed fighting games demand instant spatial comprehension within 16.6 milliseconds, strict material discipline and composition laws govern all visual output:

## **Rule 0: Strict Material Bans & Approved Graphic Redline Palette**

* **Banned Elements (Hard Reject in Art Review):** Zero steampunk (no brass, copper, clockwork, gears, boilers, Victorian rivets, leather vests, or goggle-punk) and zero gothic/religious/monastic iconography (no cathedrals, nun habits, clerical robes, skulls, or liturgical text).  
* **Approved High-Tech Materials:** Matte-obsidian carbon fiber weave, ceramic bone-white polymer shells, translucent smoked acrylic/silicone armor plating over exposed synthetic musculature and thermal coils, brushed titanium, braided fiber-optic bundles, crisp Swiss grotesque stencil typography, barcode decals, hazard chevrons, and cooling vents emitting white high-pressure nitrogen vapor.  
* **Canonical Color Palette:** Deep obsidian (`#0A0B0D`), bruised slate (`#1C2128`), and concrete fog shadows contrasted against high-visibility fighter shells in ceramic bone-white (`#F2F2F0`) and carbon matte (`#15171C`), slashed by hyper-saturated safety accents: **signal orange (`#FF3B00`)**, **acid volt (`#D4FF00`)**, and **hyper-cyan (`#00F0FF`)**.  
* **Atmosphere & World Layering:** Torrential vertical rain reflecting across wet steel mesh grates and puddles; volumetric searchlights from hovering matte-white geometric surveillance drones; massive distant Swiss-grid holographic industrial telemetry monoliths and waveform displays cutting through atmospheric fog.

## **Rule 1: Strict Value Separation (The 30/60/10 Rule)**

* **Background Environment (60% — *Blade Runner*):** Value-compressed within a mid-dark neo-noir range (15% to 45% luminance). Rain curtains, mist haze, and volumetric searchlight falloff flatten looming brutalist megastructures behind the combat plane.  
* **Fighters & Interacting Props (30% — *Marathon*):** Tuned for extreme graphic contrast (5% obsidian shadow accents to 95% ceramic bone-white and polymer specular highlights), combining crisp hand-drawn edge linework, high-contrast cel shading, and a dedicated camera-facing **Fresnel Rim Light** driven by the primary stage lighting vector to isolate silhouettes instantly.  
* **Combat FX & Cyber-Tells (10% — *Edgerunners*):** High-saturation emissive safety accents, stepped afterimages, chromatic aberration, synthetic cyan-teal biopolymer coolant splashes, and glowing speed-streak smears reserved strictly for actionable gameplay elements.

## **Rule 2: Emissive Cyber-Tells for Combat Readability**

Universal fighting game states utilize standardized diegetic visual cues across every combatant:

* **Overclock / EX Startup:** Superheated signal-orange (`#FF3B00`) flash, stepped *Edgerunners*-style translucent orange/cyan afterimage trail, electrical arcing, and pressurized white nitrogen coolant venting.  
* **Rushdown / Blade & Kinetic Smears:** High-contrast hyper-cyan (`#00F0FF`) and acid-volt (`#D4FF00`) cel speed-streak motion smears with subtle chromatic aberration along active trajectories.  
* **Breach Impact (Armored Heavy Attack):** Blinding white-orange electrical arc lattice across the character's active striking zone.  
* **Thermal Lock (Meltdown State):** Flashing signal-orange/crimson hazard chevrons across the 6-cell **THERMAL CORE** HUD bar, warning telemetry pings, visor/optic power drop, and continuous white nitrogen coolant venting.  
* **Unblockable Attack / Command Grab:** Sharp hyper-cyan Swiss-grid target reticle expanding outward from the attacker's core.

## **Rule 3: Asymmetric Iconic Silhouettes**

Every combatant must be completely identifiable purely by their silhouette within 100 milliseconds. Poses emphasize asymmetrical extremities:

* *VEX-09:* Matte-obsidian techwear jacket with ceramic bone-white shoulder plates and signal-orange (`#FF3B00`) stencil codes, dominated by an oversized carbon-and-titanium right siege arm with translucent polymer casing revealing glowing orange thermal coils and nitrogen exhaust vents.  
* *NULL-0:* Low-dashing synthetic infiltration shell in an angular rain-hooded matte-black tech poncho over ceramic bone-white and obsidian plating, acid-volt (`#D4FF00`) leg stencils/barcodes, and twin translucent optical-polymer monofilament forearm blades glowing hyper-cyan and acid-volt.  
* *KILN-4:* Heavy, top-heavy safety-yellow and charcoal salvage exo-chassis covered in hazard chevrons and crowned by dorsal hydraulic thermal-vent stacks.  
* *OPTIC KANE:* Clean, upright clinical techwear trench with a smooth synthetic faceplate, offset optical sensor array, and hovering matte-white/orange geometric survey drones.

## **Rule 4: Forced Perspective, Combat Proportions & Swiss-Grid Telemetry HUD**

All 3D character rigs utilize intentional combat-scale exaggeration locked to a strict side-on orthographic fighting game plane:

* Hands, forearms, striking weapons, and boots are modeled at **1.15x to 1.25x anatomical proportion** so poking normals, active hit limbs, and defensive blocks read clearly across both 4K and compact 1080p competitive setups.  
* **Swiss-Grid Telemetry HUD Spec (Locked to Keyframe):** Ultra-clean *Marathon*-inspired grotesque/monospaced typography with minimal fine-line wireframe telemetry accents. Top-left (`VEX-09` in bone-white + signal-orange `#FF3B00`) and top-right (`NULL-0` in bone-white + acid-volt `#D4FF00`) solid health bars paired directly above 6 segmented **THERMAL CORE** cells with hazard-chevron trim; stark center-top timer (`99` / `ROUND 01`); bottom-corner 3-stock geometric **OVERRIDE** super meters with bold stock numerals (`3`) and hazard-stripe accents.

## **Rule 5: Hit-Stop & Micro-Impact Choreography**

Frame-freeze durations are strictly tier-ranked to provide tactile weight to attacks:

* **Light Attacks:** 6–8 frames hit-stop. Minor spark micro-burst and crisp edge-line impact flash.  
* **Medium Attacks:** 10–12 frames hit-stop. Directional white nitrogen coolant ejection and hyper-cyan/volt smear accent.  
* **Heavy / Counter Attacks:** 14–18 frames hit-stop. Screen shake, high-contrast cel flash frame, stepped afterimage hold, synthetic cyan-teal biopolymer spray, subtle chromatic aberration pulse, and deep directional smear.  
* **Perfect Deflect / Breach Crumple:** 22 frames hit-stop. Full background desaturation, crisp telemetry chime, high-contrast radial speedlines, chromatic split, followed by physics-driven stagger recovery.

# **4\. Technical Art Budgets & Specifications**

Rigorous hardware specifications ensure cinematic visual presentation without sacrificing deterministic 60 FPS performance:

| Category | Target Production Budget | Technical Notes & Constraints |
| :---- | :---- | :---- |
| **Mesh Geometry** | 65,000 – 95,000 triangles (LOD0) | Includes primary fighter mesh, modular cybernetics, and attached primary weapons. |
| **Deformation Rig** | 85 – 110 deform bones | Standardized humanoid core \+ dedicated bone hierarchy for face plates and mechanical vents. |
| **Secondary Physics** | Max 16 dynamic helper bones | Cables, tech-poncho hems, straps; must utilize deterministic frame-reset logic during rollback events. |
| **Smear Meshes** | 4 – 8 bespoke mesh attachments | Low-poly geometric velocity fins triggered exclusively on single-frame attack swings. |
| **Texture Allocation** | 2–3x 2048x2048 PBR texture sets | Albedo, ORM (Occlusion/Roughness/Metallic), Normal, and Emissive/Decal mask. |
| **Texel Density** | Minimum 10.24 px/cm | Uniformly enforced across characters to eliminate resolution mismatches during close-up camera cuts. |
| **Shader Complexity** | Max 180 instructions (Base Pass) | Custom Godot Forward+ GLSL stylized Cel/PBR blend shader with dual shadow-ramp inputs, Fresnel rim-lighting, translucent polymer subsurface response, and wet-surface SSR. |
| **Animation Format** | **glTF 2.0** (primary native Godot import) / FBX @ 60 FPS | Baked stepped transforms with custom embedded engine metadata attributes. |

# **5\. Automated Tech-Art & QA Pipeline in Antigravity (WS8)**

Antigravity agent workflows integrated with the Blender Model-Context Protocol (MCP) automate technical verification, allowing artists to concentrate fully on execution:

## **Automated Ingestion via Blender MCP**

Background automation scripts run on all artist check-ins, programmatically enforcing engine constraints:

* Validates skeleton bone hierarchy and naming standard against the master combat skeleton.  
* Verifies symmetrical naming tags for automated rollback mirroring.  
* Confirms UV zero-bleed packing, zero non-manifold edges, and uniform winding order.  
* Bakes root-motion translation vectors directly into structural root bones.

## **Silhouette & Contrast Linter**

Automated headless runners execute visual regression checks across the staging branch:

* Every export is rendered across all three baseline stages at 720p, 1080p, and 4K resolutions.  
* A computer-vision contrast validation filter calculates the luminance delta between character silhouettes and background geometry across every frame.  
* Poses dropping below the minimum 3:1 value separation ratio are flagged directly with timestamped captures for art review.

## **1-to-1 Frame Sync Validator**

* The CI pipeline cross-references exported animation timelines against the game's WS3 `MoveDef` configuration data.  
* If an animation asset's startup, active, or recovery frame count deviates from the engine logic by even a single frame (16.6ms), the build fails automatically, preventing animation desynchronization bugs.

# **6\. Specialist Roster & AAA Outsourcing Strategy**

Transitioning from an accelerated functional vertical slice to final retail fidelity requires targeted artistic expertise:

```
[ Antigravity Prototyping (L0-L1) ]
                 │
                 ▼
[ Art Director: Look-Dev & Shaders ]
                 │
                 ▼
[ Hero Benchmark Character: VEX-09 (L3) ]
                 │
       ┌─────────┴─────────┐
       ▼                   ▼
[ Senior Combat     [ External AAA Co-Dev ]
   Animator ]       (Replicate Benchmark: 11 Roster)
       │                   │
       └─────────┬─────────┘
                 ▼
[ Automated WS8 Validation Gates ]
                 │
                 ▼
[ Final Master Polish & VFX (L4) ]
```

## **1\. Art Director / Principal Concept Artist (Phase 1+)**

* **Role:** Establishes the Graphic Redline visual bible, Swiss typography/decal system, material palettes, and lighting frameworks.  
* **Scope:** Uses Nano Banana output strictly for initial exploration and ideation; produces final, production-ready orthographic sheets and callouts for internal and external modeling teams.

## **2\. Senior Fighting-Game Combat Animator (Phase 2+)**

* **Role:** Directly keys primary character combat kits, hit-stop poses, anticipation smears, and Level 3 Flatline camera sequences.  
* **Scope:** Acts as the craft guardian for physical weight, timing, and readable exaggeration. High-ROI specialist hire critical to competitive gameplay feel.

## **3\. Principal Character & Technical Shader Artist (Phase 2+)**

* **Role:** Architects the master Hero Character Benchmark (VEX-09), authored to Tier L3 quality, alongside the master graphic-realist PBR/cel hybrid shader.  
* **Scope:** Standardizes technical pipelines and quality criteria. External co-development studios replicate this exact benchmark across the remaining 11 fighters using the WS8 validation pipeline.

## **4\. Senior VFX & Audio Designer (Phase 2+)**

* **Role:** Authors layered combat impacts, particle physics, and responsive clinical-industrial sound design.  
* **Scope:** Develops modular Godot `GPUParticles3D` hit-sparks and synthetic biopolymer coolant sprays, native `Trail3D` weapon/limb arcs, custom GLSL screen-space combat distortions, and hyper-tactile ceramic/pneumatic/servo sound effects layered over an adaptive dark techno/IDM/sub-bass soundscape.
