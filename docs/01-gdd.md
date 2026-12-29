# **EXOSHELL — Game Design Document (GDD)**

Master Design Specification & Competitive Combat Architecture

# **1\. Executive Summary & High Concept**

* **Title:** EXOSHELL  
* **Genre:** 2D / 2.5D Competitive Fighting Game (Street Fighter Footsies & Neutral Lineage)  
* **Aesthetic:** **"Graphic Redline"** — a 2.5D fusion of Bungie's *Marathon* graphic realism (ceramic bone-white and matte-obsidian synthetic shells, translucent polymer plating, oversized Swiss brutalist typography, barcode decals, hazard chevrons, acid-volt `#D4FF00`, signal-orange `#FF3B00`, and hyper-cyan `#00F0FF` safety accents), Studio Trigger's *Cyberpunk: Edgerunners* anime kineticism (stepped Sandevistan-style afterimages, sharp cel motion smears, chromatic aberration), and *Blade Runner* (1982/2049)'s rain-drenched brutalist neo-noir atmosphere (wet steel mesh, monumental fog-shrouded megastructures, volumetric drone searchlights). Strict no-steampunk and no-gothic/religious ban.  
* **Elevator Pitch:** Street Fighter's razor-sharp 6-button grounded footsies fused with high-contrast graphic-cyberpunk lethality. Street runners, disavowed test pilots, and jailbroken synthetic combat shells clash in unlicensed rooftop proving circuits—pushing black-market chrome past manufacturer thermal tolerances until someone hits Thermal Lock or Flatlines.  
* **Target Platforms & Performance Bar:** PC (Steam, Epic Games Store), PlayStation 5, Xbox Series X\|S. Deterministic 60.0 FPS gameplay simulation, custom asynchronous rollback netcode, seamless cross-play ecosystem.

# **2\. Design Pillars**

## **Grounded, Lethal Footsies First**

Neutral space, precise whiff-punishing, anti-air discipline, and intentional button commitments govern victory. EXOSHELL eliminates floaty, low-risk movement mechanics and runaway air mobility, reinforcing deliberate ground pacing, spatial tension, and decisive counter-hits.

## **Risk-Reward Cybernetic Overclocking**

Fighters begin every round with maximum resource availability via the 6-Cell Thermal Core. This design stimulates immediate tactical choice and day-one offensive presence while imposing a severe penalty for overextension: resource depletion induces **Thermal Lock** (Meltdown), leaving fighters structurally vulnerable.

## **Visceral Weight & Readability**

Impacts deliver tactile satisfaction through deliberate hit-stop pauses, high-pressure white nitrogen coolant venting, synthetic cyan/milky-teal biopolymer coolant sprays, stepped *Edgerunners*-style Overclock afterimages, subtle chromatic aberration, and surgical industrial/IDM sound design. High-visibility *Marathon*-spec fighter silhouettes and Swiss-grid cyber-tells ensure strict 16.6ms visual clarity against dark, rain-drenched brutalist backdrops.

## **Data-Driven Competitive Integrity**

Zero random number generation (RNG). Frame data is mathematically balanced across the active 60 FPS tick-rate. Training modes incorporate live hitbox/hurtbox rendering, sub-frame visualization tools, and immediate replay takeover at any tick.

# **3\. World, Lore & Visual Tone**

## **The Setting: Spire-Nine // The Off-Spec Circuits**

Perpetual rain drenches the brutalist foundations of Spire-Nine, a vertical industrial megacity dominated by black-market cyberware brokers, arms manufacturers, and mercenary syndicates. Outside corporate testing labs, street runners, disavowed test pilots, and jailbroken synthetic combat frames compete in **unlicensed rooftop and sub-level proving circuits**—pushing uncertified hardware past factory thermal limits for contract bounties, live combat telemetry, and illegal firmware upgrades.

## **Visual & Audio Identity: "Graphic Redline" (*Marathon* × *Edgerunners* × *Blade Runner*)**

Anchored by the approved flagship gameplay keyframe (`docs/art/keyframe-deck09-rainfall-v1.jpg`), *EXOSHELL* solves 2.5D figure-ground readability by assigning each influence a clear visual role:

* **Strict Bans:** Zero steampunk (no brass, copper, clockwork, gears, boilers, Victorian rivets, leather vests, or goggle-punk) and zero gothic/religious/monastic tropes (no cathedrals, nun habits, litanies, or clerical iconography).  
* **Backgrounds (*Blade Runner*):** Dark, rain-drenched brutalist concrete and wet steel mesh decks disappearing into atmospheric fog, illuminated by volumetric searchlights from sleek geometric matte-white surveillance drones and massive distant Swiss-grid holographic industrial telemetry monoliths.  
* **Fighters & Materials (*Marathon* Graphic Realism):** Matte-obsidian carbon fiber (`#0A0B0D`), ceramic bone-white composite shells (`#F2F2F0`), translucent smoked-polymer casings over glowing thermal coils, brushed titanium, exposed synthetic musculature, bold Swiss/grotesque industrial stencils, serial codes, barcode decals, and hazard chevrons slashed with high-visibility safety accents: **signal orange (`#FF3B00`)**, **acid volt (`#D4FF00`)**, and **hyper-cyan (`#00F0FF`)**. Heavy impacts vent white nitrogen vapor and spray synthetic cyan-teal biopolymer coolant instead of gore.  
* **Motion & Impact (*Edgerunners*):** Crisp hand-drawn edge linework, high-contrast cel shading, stepped translucent Overclock afterimages, subtle chromatic aberration, and razor-edged cel motion smears.  
* **Audiovisual Signature:** Sparse, clinical tension—ambient rain and low turbine hum punctuated by hyper-tactile mechanical transients (ceramic armor clacks, pneumatic locks, servo whines, crisp digital telemetry chirps on Perfect Deflect) and stripped-back industrial/IDM/sub-bass stems that escalate as Thermal Cells deplete.

# **4\. Core Combat System**

## **4.1 Control Scheme & Input Architecture**

| Input Class | Button Map | Primary Function |
| :---- | :---- | :---- |
| Normal Attacks | LP / MP / HP | Light, Medium, and Heavy Punches (Punches prioritize horizontal spatial control) |
| Normal Attacks | LK / MK / HK | Light, Medium, and Heavy Kicks (Kicks emphasize low pokes, sweeps, and range) |
| Throw Macro | LP \+ LK | 5-frame startup unblockable throw; tech window 9 frames |
| Cyber-Parry Macro | MP \+ MK | Kinetic Guard active state / Perfect Deflect trigger |
| Breach Macro | HP \+ HK | Armored wall-bounce wall-splat impact punch (26-frame startup) |

* **Input Buffer:** 4-frame window for reversal wakeups, jump landings, and normal-to-normal link timing.  
* **Input Cleaners:** Hardware-level Simultaneous Opposite Cardinal Direction (SOCD) cleaning defaulting to Neutral on Left \+ Right and Absolute Neutral on Up \+ Down.  
* **Motion Priority:** Strict quarter-circle and dragon-punch input filtering to suppress accidental Super activation during walking crouching normals.

## **4.2 The OVERCLOCK System (6-Cell Thermal Core)**

The Overclock Core governs universal resource expenditure. Each player starts every round with a full pool of 6 Thermal Cells displayed in a crisp Swiss-grid bar below their health gauge.

| Mechanic | Input | Cell Cost | Core Properties & Tactical Application |
| :---- | :---- | :---- | :---- |
| Overclock Special (EX) | Special \+ 2P/2K | 2 Cells | Adds 1 hit of armor, invincibility windows, or launcher properties to specials. |
| Kinetic Guard | Hold MP \+ MK | 0.5/sec | Negates drive chip damage; pushbacks reduced by 30%. |
| Perfect Deflect | MP \+ MK (2f) | Restores 1.5 | 2-frame active window parry. Freezes screen for 11f; enables guaranteed punish. |
| Surge Dash (Raw) | 66 (Neutral) | 1 Cell | High-speed pneumatic forward sprint; normal out of dash gains \+4 on block/hit. |
| Surge Dash (Cancel) | 66 (Normal) | 3 Cells | Cancels normal hit/block into dash to extend combos or enforce frame traps. |
| Breach Impact | HP \+ HK | 1 Cell | 26f startup; absorbs 2 hits of armor; causes crumple or corner wall-splat. |

### **THERMAL LOCK (Meltdown / State of Exhaustion)**

Depleting all 6 Thermal Cells triggers a mandatory 10-second Thermal Lock cycle:

* Cyberware cooling vents hiss high-pressure white nitrogen vapor, and the 6-cell Swiss-grid **THERMAL CORE** HUD locks into flashing signal-orange/crimson hazard chevrons with warning telemetry pings.  
* Fighter incurs an additional \+4 frames of blockstun on all guarded strikes.  
* Fighter takes chip damage from all incoming special attacks and supers.  
* Overclock abilities (EX Specials, Surge Dash, Kinetic Guard, Breach Impact) are entirely locked out.  
* Striking a cornered Thermal Lock defender with a Breach Impact causes **System Lockout**: an untechable 82-frame crumple state.

## **4.3 Super Meter: The OVERRIDE Gauge**

A traditional 3-stock resource accumulated through landed strikes, absorbed hits, and executed parries. Stocks persist across round boundaries.

* **Level 1: Flashpoint (1 Stock):** Fully invincible on startup (5f–8f). High-utility defensive reversal or efficient meter-dump combo finisher. Deals approximately 2,000 base damage.  
* **Level 2: Root Override (2 Stocks):** Archetype-specific enhancement state (e.g., install properties, double projectiles, extended cancel routes) or heavy multi-hit cinematic strike. Deals approximately 2,800 base damage.  
* **Level 3: Flatline (3 Stocks):** Unscaled high-damage cinematic finisher (\~4,000 damage). When activated below 25% remaining character vitality, it escalates to a **Critical Flatline** dealing 4,500 damage with catastrophic environmental/HUD telemetry overload cues.

# **5\. Vertical Slice Roster**

## **Vertical Slice Archetype Matrix**

| Fighter Name | Primary Archetype | Health Points | Forward Walk | Back Walk | Playstyle Summary |
| :---- | :---- | :---- | :---- | :---- | :---- |
| VEX-09 | Balanced Shoto | 10,000 | 0.048 u/f | 0.034 u/f | Fundamental space control, DP anti-air, fireball neutral. |
| NULL-0 | Rushdown / Assassin | 9,000 | 0.062 u/f | 0.046 u/f | High mobility, rapid mixup rekkas, oppressive chip in Thermal Lock. |
| KILN-4 | Heavy Grappler | 11,500 | 0.032 u/f | 0.022 u/f | Armored pokes, screen-weight, 360-degree command throw threat. |
| OPTIC KANE | Zoner / Setplay | 9,500 | 0.039 u/f | 0.028 u/f | Disjointed baton pokes, deployable survey drones, delayed air strikes. |

## **Fighter Detailed Kits**

### **1\. VEX-09 (Balanced Shoto)**

A disavowed combat-shell test pilot in a matte-obsidian techwear jacket fitted with ceramic bone-white composite shoulder plates and bold signal-orange (`#FF3B00`) industrial stencil codes (`09 // EX-SPEC`), setting the frame and look-dev benchmark for the game. His oversized right siege arm pairs carbon-and-titanium framing with translucent smoked-polymer casing over glowing orange thermal coils and pressurized nitrogen exhaust vents.

* **Arc Bolt (236P):** Fires a high-frequency cyan/orange plasma slug horizontally from his cybernetic palm. EX version fires two consecutive piercing bolts.  
* **Piston Upper (623P):** Invincible frame 1 anti-air cybernetic uppercut leaving stepped signal-orange and cyan Overclock afterimages, electrical arcing, sparks, and white nitrogen vapor. Heavy version tracks jump trajectories; EX version provides complete invulnerability through active frames.  
* **Rail-Slide (214K):** Advancing low sweep kick that travels under high projectiles. Unsafe on block at point-blank; spaced tipper hits leave Vex neutral.

### **2\. NULL-0 (Rushdown / Infiltration Shell)**

A jailbroken synthetic infiltration frame wearing an angular rain-hooded matte-black techwear poncho over ceramic bone-white and obsidian body plating, marked with acid-volt (`#D4FF00`) serial stencils and barcode decals down her cybernetic legs. Wields twin translucent optical-polymer monofilament forearm blades glowing hyper-cyan and acid-volt.

* **Vector Rekka (236P \-\> 236P \-\> 236P):** Three-stage slashing sequence trailing razor-sharp hyper-cyan/acid-volt cel motion smears and chromatic aberration. Branch 1 hits mid, Branch 2 can be input as an overhead chop (236K) or low slice (236P), Branch 3 triggers a knockdown retreat.  
* **Phase Drift (214K):** Fast advancing feint dash that slips through opponent collision boxes. Does not hit; grants strike-throw mixups.  
* **Synapse Shredder (Air 214P):** High-speed dive-cutter descending at a 45-degree angle.

### **3\. KILN-4 (Heavy Grappler / Juggernaut)**

An industrial dockyard salvage exo-frame retrofitted for underground proving circuits—covered in safety-yellow and matte-charcoal plating, bold hazard chevrons, stenciled tonnage markings (`KILN-04 // MAX LOAD`), and dorsal hydraulic thermal-vent stacks.

* **Smelter Press (360P):** Heavy command grab hoisting the opponent into his core vents before slamming them down. High damage, sets up direct okizeme.  
* **Vapor Lariat (623P):** High-damage, single-hit horizontal clothesline with 1 hit of high-armor on startup. Blows through careless poke attempts.  
* **Thermal Vent (236P):** Short-range superheated exhaust blast that incinerates projectiles and leaves ground heat distortion for 45 frames.

### **4\. OPTIC KANE (Zoner / Setplay Tech-Broker)**

A clinical black-market telemetry handler in an angular high-collar techwear trench over a smooth synthetic faceplate with an offset optical sensor array, commanding hovering white-and-orange geometric survey drones for long-range arena control.

* **Scanline Beam (236P):** Instant-hit laser pulse fired from his telescopic baton focus. High startup, full-screen horizontal reach.  
* **Survey Trap (214P):** Anchors a floating geometric sensor drone at a fixed screen coordinate. Detonates after a 120-frame countdown or when triggered by Scanline Beam.  
* **Vector Drop (Air 236K):** Overhead diagonal beam angled downwards, halting aerial momentum to bait anti-airs.

## **Full Launch Expansion Roster (8 Additional Fighters)**

* **Ironwall Vance:** Heavy charge-motion riot enforcer utilizing a deployable ceramic-composite ballistic shield.  
* **Ouros-3:** Synthetic bio-polymer martial frame shifting between kinetic-deflection and high-speed strike stances.  
* **Cipher-7:** Sub-level netrunner fighting via tethered micro-drones and remote HUD/input disruption.  
* **Jaxen Skarr:** Mid-range street brawler executing target combos with chained industrial pneumatic riveters.  
* **Matron-V:** High-range neutral specialist wielding electrified monofilament whip tethers.  
* **Echo-11:** Aerial courier frame relying on wall-leaps, divekicks, and fast positional displacement.  
* **Kuroda Val:** Corporate prototype duelist utilizing stance parries and lethal single-hit draw cuts.  
* **APEX-0:** Unregulated black-site prototype shell wielding reality-distorting spatial telemetry projectors (Final Boss / Unlockable).

# **6\. Stages & Dynamic Environmental Storytelling**

## **DECK 09 // RAINFALL (Flagship Stage)**

An illegal open-air rooftop proving deck suspended high in Spire-Nine, built of rain-drenched dark steel mesh grating reflecting vivid cyan, signal-orange, and acid-volt highlights under torrential vertical rain (reference: `docs/art/keyframe-deck09-rainfall-v1.jpg`). Looming dark brutalist skyscrapers vanish into dense fog, lit by volumetric searchlights from hovering geometric matte-white surveillance drones and massive distant Swiss-grid holographic industrial telemetry monoliths.

* **Round 1:** Torrential downpour across the suspended deck; surveillance drones sweep volumetric searchlights over the wet steel grating while distant telemetry towers log live combat metrics.  
* **Round 2:** Sub-deck coolant arrays purge high-pressure white nitrogen plumes along the hazard perimeter; holographic telemetry waveforms intensify across the megastructures.  
* **Final Round:** Emergency perimeter strobes flash signal-orange and crimson; drone searchlights lock onto the combat plane as the background telemetry monoliths switch to redline warning states.

## **MAGLEV 00**

The open roof of a high-speed magnetic-levitation industrial freight car racing through the brutalist transit tunnels of the lower sector.

* **Round Mechanics:** Passing overhead signal-orange maintenance gantries and hazard arches cast rapid, rhythmic shadow sweeps across the fighters, accentuating frame movement and spacing.

## **TEST BAY 04**

A cavernous, sterile brutalist concrete calibration chamber lined with painted Swiss floor measurement grids, overhead floodlight banks, and suspended matte-white synthetic chassis silhouettes.

* **Round Mechanics:** Wall bounces crack matte concrete acoustic panels, exposing glowing fiber-optic routing conduits and triggering automated overhead calibration strobes.

# **7\. Competitive Modes & Feature Scope**

## **Milestone 1: Vertical Slice**

* **Local Versus:** 1v1 split-screen or single-monitor local play with tournament pause protection.  
* **Rollback Online:** Direct peer-to-peer connection testing deterministic lockstep state handling with dynamic frame-delay adaptation.  
* **Advanced Training Arena:**  
  * Active real-time hitbox (red), hurtbox (green), and armor (blue) rendering.  
  * Frame Advantage display updating per-frame with visual advantage/disadvantage tinting.  
  * Comprehensive dummy recording slots with customizable reversal wake-up behaviors.

## **Full Launch Scope**

* **Ranked & Casual Ecosystem:** Global ELO ranking ladder, tiered seasonal leagues, and low-latency matchmaking pools.  
* **Replay Takeover System:** Ability to pause any recorded local or online match and seize character control instantly to test counter-strategies.  
* **Trials & Tutorials:** Character-specific combo trials grading input speed, along with systemic tutorials teaching footsies, spacing, and frame advantage principles.  
* **Off-Spec Circuit Campaign:** A non-linear arcade narrative following each fighter's run through Spire-Nine's unlicensed proving circuits to break factory firmware locks and claim black-site hardware.
