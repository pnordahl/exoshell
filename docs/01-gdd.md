# **PENANCE — Game Design Document (GDD)**

Master Design Specification & Competitive Combat Architecture

# **1\. Executive Summary & High Concept**

* **Working Title:** Penance  
* **Genre:** 2D / 2.5D Competitive Fighting Game (Street Fighter Footsies & Neutral Lineage)  
* **Aesthetic:** "Edgerunners Meets Blade Runner" — a visceral anime-cinematic 2.5D hybrid fusing Studio Trigger's electric kinetic linework, high-contrast cel shading, stepped afterimages, and neon speed-smears with *Blade Runner* (1982/2049)'s torrential rain-drenched neo-noir atmosphere, brutalist Spire-Nine megastructures, high-tech grimdark cybernetics, and deep violet/bruised-navy/asphalt-black shadows slashed by electric cyan, glowing magenta, warning sodium-amber, and searing acid green. Strict no-steampunk ban.  
* **Elevator Pitch:** Street Fighter's razor-sharp 6-button grounded footsies fused with the oppressive weight, visceral cyber-mutilation, and ritualistic brutality of a grimdark dystopia. Every match is a televised corporate-inquisition trial where debt-bound fighters push their illegally overclocked augs to the brink of catastrophic system failure.  
* **Target Platforms & Performance Bar:** PC (Steam, Epic Games Store), PlayStation 5, Xbox Series X\|S. Deterministic 60.0 FPS gameplay simulation, custom asynchronous rollback netcode, seamless cross-play ecosystem.

# **2\. Design Pillars**

## **Grounded, Lethal Footsies First**

Neutral space, precise whiff-punishing, anti-air discipline, and intentional button commitments govern victory. Penance eliminates floaty, low-risk movement mechanics and runaway air mobility, reinforcing deliberate ground pacing, spatial tension, and decisive counter-hits.

## **Risk-Reward Cybernetic Overclocking**

Fighters begin every round with maximum resource availability via the 6-Cell Thermal Core. This design stimulates immediate tactical choice and day-one offensive presence while imposing a severe penalty for overextension: resource depletion induces Thermal Meltdown, leaving fighters structurally vulnerable.

## **Visceral Weight & Readability**

Impacts deliver tactile satisfaction through deliberate hit-stop pauses, high-pressure white nitrogen/freon coolant venting, stepped Edgerunners-style Overclock afterimages, subtle chromatic aberration, and heavy cyber-mechanical audio resonance. Saturated neon-amber, electric-cyan, and magenta cybernetic wind-up cues and crisp hand-drawn edge lines ensure strict 16.6ms visual clarity against rain-drenched neo-noir backdrops.

## **Data-Driven Competitive Integrity**

Zero random number generation (RNG). Frame data is mathematically balanced across the active 60 FPS tick-rate. Training modes incorporate live hitbox/hurtbox rendering, sub-frame visualization tools, and immediate replay takeover at any tick.

# **3\. World, Lore & Visual Tone**

## **The Setting: Spire-Nine / The Reliquary Sprawl**

Perpetual acid rain drenches the brutalist foundations of Spire-Nine, a vertical arcology managed by the algorithmic theocracy known as the Conglomerate Synod. Under Synod law, human flesh serves as collateral on high-interest neural-credit contracts. Defaults trigger immediate extraction or indefinite consignment to the Pit Broadcasts: state-monitored combat rituals where gladiators wager bodily integrity to erase digital tithes.

## **Visual Identity: "Edgerunners Meets Blade Runner" (High-Tech Grimdark Neo-Noir)**

Anchored by the approved flagship gameplay keyframe (`docs/art/keyframe-tithe-foundry-v1.jpg`), *Penance* fuses Studio Trigger's raw kinetic anime velocity with *Blade Runner*'s atmospheric neon neo-noir grit:

* **Strict No-Steampunk Ban:** Absolutely no brass, copper, clockwork, gears, boilers, Victorian rivets, steam vents, leather vests, or goggle-punk tropes anywhere in characters, stages, or props.  
* **Materials:** Pure futuristic high-tech cybernetics and brutalist infrastructure — carbon fiber weave, matte black composite alloys, brushed titanium, synthetic chrome, braided fiber-optic bundles, exposed cyberware ports, glowing subdermal neural circuits, LED status indicators, and cooling vents emitting white high-pressure nitrogen/freon vapor.  
* **Lighting & Atmosphere:** Dense, torrential vertical rain reflecting across wet asphalt, steel mesh grates, and puddles. Deep violet, bruised navy, and asphalt-black shadows are cut by intense, saturated neon: electric cyan (`#00F0FF`), glowing magenta (`#FF00AA`), warning sodium-amber (`#FF9900`), and searing acid green (`#39FF14`), grounded by cyberware chrome (`#D0D5DD`), carbon matte (`#15171C`), and techwear slate (`#2D3139`). Volumetric searchlights, anamorphic lens flares, rain mist haze, towering translucent holographic advertisements, Synod "DEBT LEDGER" numeric deficit tickers, and glowing commercial/religious Kanji and gothic script project into the downpour.  
* **Kinetic Stylization:** Visceral anime-cinematic hybrid — electric hand-drawn edge linework, high-contrast cel shading, stepped Sandevistan/Overclock afterimages, chromatic aberration, and glowing speed-streak motion smears layered over cinematic 2.5D lighting.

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

The Overclock Core governs universal resource expenditure. Each player starts every round with a full pool of 6 Thermal Cells displayed below their health bar.

| Mechanic | Input | Cell Cost | Core Properties & Tactical Application |
| :---- | :---- | :---- | :---- |
| Overclock Special (EX) | Special \+ 2P/2K | 2 Cells | Adds 1 hit of armor, invincibility windows, or launcher properties to specials. |
| Kinetic Guard | Hold MP \+ MK | 0.5/sec | Negates drive chip damage; pushbacks reduced by 30%. |
| Perfect Deflect | MP \+ MK (2f) | Restores 1.5 | 2-frame active window parry. Freezes screen for 11f; enables guaranteed punish. |
| Surge Dash (Raw) | 66 (Neutral) | 1 Cell | High-speed pneumatic forward sprint; normal out of dash gains \+4 on block/hit. |
| Surge Dash (Cancel) | 66 (Normal) | 3 Cells | Cancels normal hit/block into dash to extend combos or enforce frame traps. |
| Breach Impact | HP \+ HK | 1 Cell | 26f startup; absorbs 2 hits of armor; causes crumple or corner wall-splat. |

### **THERMAL MELTDOWN (State of Exhaustion)**

Depleting all 6 Thermal Cells triggers a mandatory 10-second Meltdown cycle:

* Cyberware cooling vents hiss high-pressure white nitrogen/freon vapor, and the 6-cell holographic **THERMAL CORE** HUD bar locks into flashing critical crimson/magenta meltdown.  
* Fighter incurs an additional \+4 frames of blockstun on all guarded strikes.  
* Fighter takes chip damage from all incoming special attacks and supers.  
* Overclock abilities (EX Specials, Surge Dash, Kinetic Guard, Breach Impact) are entirely locked out.  
* Striking a cornered Meltdown defender with a Breach Impact causes System Lockout: an untechable 82-frame crumple state.

## **4.3 Super Meter: The PENANCE Gauge**

A traditional 3-stock resource accumulated through landed strikes, absorbed hits, and executed parries. Stocks persist across round boundaries.

* **Level 1: Redline Protocol (1 Stock):** Fully invincible on startup (5f–8f). High-utility defensive reversal or efficient meter-dump combo finisher. Deals approximately 2,000 base damage.  
* **Level 2: Augment Override (2 Stocks):** Archetype-specific enhancement state (e.g., install properties, double projectiles, extended cancel routes) or heavy multi-hit cinematic strike. Deals approximately 2,800 base damage.  
* **Level 3: Execution Rite (3 Stocks):** Unscaled high-damage cinematic finisher (\~4,000 damage). When activated below 25% remaining character vitality, it escalates to a **Critical Rite** dealing 4,500 damage with catastrophic hydraulic stage destruction cues.

# **5\. Vertical Slice Roster**

## **Vertical Slice Archetype Matrix**

| Fighter Name | Primary Archetype | Health Points | Forward Walk | Back Walk | Playstyle Summary |
| :---- | :---- | :---- | :---- | :---- | :---- |
| VEX-09 "THE DEBTOR" | Balanced Shoto | 10,000 | 0.048 u/f | 0.034 u/f | Fundamental space control, DP anti-air, fireball neutral. |
| SISTER NULL | Rushdown / Assassin | 9,000 | 0.062 u/f | 0.046 u/f | High mobility, rapid mixup rekkas, oppressive chip in Meltdown. |
| KILN-4 "THE FURNACE" | Heavy Grappler | 11,500 | 0.032 u/f | 0.022 u/f | Armored pokes, screen-weight, 360-degree command throw threat. |
| ARCHIVIST KANE | Zoner / Setplay | 9,500 | 0.039 u/f | 0.028 u/f | Disjointed cane pokes, deployable tripwires, delayed air strikes. |

## **Fighter Detailed Kits**

### **1\. VEX-09 "The Debtor" (Balanced Shoto)**

A disgraced enforcer in a rain-soaked, tactical high-collar techwear jacket over scarred military cyberware, setting the frame and look-dev benchmark for the game. His massive right arm is an illegally overclocked carbon-fiber, matte-composite, and synthetic-chrome augment lined with superheated molten sodium-amber circuits and nitrogen exhaust vents running from his neural spine down his forearm.

* **Arc Bolt (236P):** Fires a high-frequency cyan/amber plasma slug horizontally from his cybernetic palm. EX version fires two consecutive piercing bolts.  
* **Piston Upper (623P):** Invincible frame 1 anti-air cybernetic uppercut leaving a stepped sodium-amber Overclock afterimage streak, cyan electrical arcing, sparks, and white nitrogen vapor. Heavy version tracks jump trajectories; EX version provides complete invulnerability through active frames.  
* **Rail-Slide (214K):** Advancing low sweep kick that travels under high projectiles. Unsafe on block at point-blank; spaced tipper hits leave Vex neutral.

### **2\. Sister Null (Rushdown / Cyber-Assassin)**

Excommunicated monastic cyber-assassin in tattered dark high-tech clerical tech-fabrics with sleek cybernetic leg augments glowing with running neon cyan circuitry and twin monofilament forearm blades glowing searing electric-magenta and cyan.

* **Apostasy Rekka (236P \-\> 236P \-\> 236P):** Three-stage slashing sequence trailing neon magenta/cyan motion smears and chromatic aberration. Branch 1 hits mid, Branch 2 can be input as an overhead chop (236K) or low slice (236P), Branch 3 triggers a knockdown retreat.  
* **Phase Drift (214K):** Fast advancing feint dash that slips through opponent collision boxes. Does not hit; grants strike-throw mixups.  
* **Synapse Shredder (Air 214P):** High-speed dive-cutter descending at a 45-degree angle.

### **3\. KILN-4 "The Furnace" (Heavy Grappler / Juggernaut)**

An industrial scrap-smelting chassis containing the neurological remnants of a convicted saboteur.

* **Smelter Press (360P):** Heavy command grab hoisting the opponent into the core before slamming them down. High damage, sets up direct okizeme.  
* **Vapor Lariat (623P):** High-damage, single-hit horizontal clothesline with 1 hit of high-armor on startup. Blows through careless poke attempts.  
* **Slag Belch (236P):** Short-range molten exhaust blast that incinerates projectiles and leaves ground fire for 45 frames.

### **4\. Archivist Kane (Zoner / Setplay Technomancer)**

An ocularly augmented interrogator relying on levitating servo-skulls to maintain long-range arena dominance.

* **Tithe Laser (236P):** Instant-hit scanline shot fired from cane focus. High startup, full-screen horizontal reach.  
* **Servo Trap (214P):** Anchors a floating sensor drone at a fixed screen coordinate. Explodes after a 120-frame countdown or when shot with Tithe Laser.  
* **Condemnation (Air 236K):** Overhead diagonal beam angled downwards, halting aerial momentum to bait anti-airs.

## **Full Launch Expansion Roster (8 Additional Fighters)**

* **Ironwall Vance:** Heavy charge-motion enforcer utilizing a deployable hydraulic riot barricade.  
* **Brother Ouros:** Biopunk martial monk shifting between kinetic-deflection and viper-fist stances.  
* **Cipher-7:** Sub-spire hacker fighting via tethered cyber-drones and remote input disruption.  
* **Jaxen Skarr:** Mid-range brawler executing target combos with chained industrial nail-guns.  
* **The Matron:** High-range neutral specialist wielding electrified cyber-whip lines.  
* **Echo-11:** Aerial courier relying on wall-leaps, divekicks, and fast positional displacement.  
* **Executioner Val:** Monastic duelist utilizing stance parries and lethal single-hit draw cuts.  
* **The Prime Hierarch:** Synod synthetic construct wielding reality-distorting algorithmic field projectors (Final Boss / Unlockable).

# **6\. Stages & Dynamic Environmental Storytelling**

## **The Tithe Foundry (Flagship Stage)**

An illegal open-air sub-spire blood-circuit arena suspended high up Spire-Nine, built of rain-drenched steel mesh grating and dark wet asphalt reflecting vivid neon puddles under torrential vertical rain (reference: `docs/art/keyframe-tithe-foundry-v1.jpg`). Looming vertical brutalist megastructures vanish into dark rainclouds, crisscrossed by glowing neon corporate billboards, towering translucent holographic Synod "DEBT LEDGER" numeric deficit tickers, neon Kanji/gothic signage, passing spinner/drone headlights, and volumetric searchlights cutting through neon-lit mist.

* **Round 1:** Torrential downpour across the suspended deck; surveillance drones sweep volumetric searchlights over the wet steel grating while the Synod Debt Ledger tallies live wagers.  
* **Round 2:** Sub-deck coolant arrays purge high-pressure white nitrogen plumes along the hazard perimeter; holographic corporate liturgy intensifies across the megastructures.  
* **Final Round:** Emergency perimeter strobes flash crimson/magenta; the towering Synod Debt Ledger hologram switches to catastrophic default alerts as drone searchlights lock onto the combat plane.

## **Transit Line Zero**

The open roof of a high-speed magnetic-levitation freight car racing through the brutalist foundations of the lower slums.

* **Round Mechanics:** Passing overhead neon signs and maintenance arches cast rapid, rhythmic shadow sweeps across the characters, accentuating frame movement and spacing.

## **Cathedral of Cold Iron**

An echoing corporate basilica constructed from dark fluted brutalist concrete, matte composite ribs, and brushed titanium relief plates lit by holographic gothic scripture.

* **Round Mechanics:** Rows of cybernetically networked choir monks chant in the background; stray wall bounces fracture composite-clad columns, exposing glowing fiber-optic bundles beneath.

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
* **Debt Ledger Story Campaign:** A non-linear arcade narrative following each fighter's struggle to cancel their physical debt against the Conglomerate Synod.

