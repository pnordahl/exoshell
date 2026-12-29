# **PENANCE — Game Design Document (GDD)**

Master Design Specification & Competitive Combat Architecture

# **1\. Executive Summary & High Concept**

* **Working Title:** Penance  
* **Genre:** 2D / 2.5D Competitive Fighting Game (Street Fighter Footsies & Neutral Lineage)  
* **Aesthetic:** Cyberpunk Grimdark ("Cathedral-Sprawl") — rusted chrome, rain-slicked brutalist megastructures, biopunk cybernetics, monastic-corporate theology, stark sodium-amber and bruised-cyan lighting.  
* **Elevator Pitch:** Street Fighter's razor-sharp 6-button grounded footsies fused with the oppressive weight, visceral cyber-mutilation, and ritualistic brutality of a grimdark dystopia. Every match is a televised corporate-inquisition trial where debt-bound fighters push their illegally overclocked augs to the brink of catastrophic system failure.  
* **Target Platforms & Performance Bar:** PC (Steam, Epic Games Store), PlayStation 5, Xbox Series X\|S. Deterministic 60.0 FPS gameplay simulation, custom asynchronous rollback netcode, seamless cross-play ecosystem.

# **2\. Design Pillars**

## **Grounded, Lethal Footsies First**

Neutral space, precise whiff-punishing, anti-air discipline, and intentional button commitments govern victory. Penance eliminates floaty, low-risk movement mechanics and runaway air mobility, reinforcing deliberate ground pacing, spatial tension, and decisive counter-hits.

## **Risk-Reward Cybernetic Overclocking**

Fighters begin every round with maximum resource availability via the 6-Cell Thermal Core. This design stimulates immediate tactical choice and day-one offensive presence while imposing a severe penalty for overextension: resource depletion induces Thermal Meltdown, leaving fighters structurally vulnerable.

## **Visceral Weight & Readability**

Impacts deliver tactile satisfaction through deliberate hit-stop pauses, directional oil and hydraulic fluid venting, and heavy mechanical audio resonance. Highly visible neon-amber and electric-cyan cybernetic wind-up cues ensure strict visual clarity despite the low-key, decayed environmental art direction.

## **Data-Driven Competitive Integrity**

Zero random number generation (RNG). Frame data is mathematically balanced across the active 60 FPS tick-rate. Training modes incorporate live hitbox/hurtbox rendering, sub-frame visualization tools, and immediate replay takeover at any tick.

# **3\. World, Lore & Visual Tone**

## **The Setting: Spire-Nine / The Reliquary Sprawl**

Perpetual acid rain drenches the brutalist foundations of Spire-Nine, a vertical arcology managed by the algorithmic theocracy known as the Conglomerate Synod. Under Synod law, human flesh serves as collateral on high-interest neural-credit contracts. Defaults trigger immediate extraction or indefinite consignment to the Pit Broadcasts: state-monitored combat rituals where gladiators wager bodily integrity to erase digital tithes.

## **Visual Identity: Industrial Reliquary**

Departing from standard high-saturation neon tropes, the art direction emphasizes corrosive industrial decay:

* **Materials:** Oil-stained reinforced concrete, weathered steel plates, tarnished ceremonial brass, and braided fiber-optic cabling exposed like raw muscle fiber.  
* **Lighting:** High-contrast chiaroscuro combining low-pressure sodium street lamps, harsh halogen spotlights, and flickering volumetric holographic scripture.  
* **Tone:** Physicality modeled after modern heavyweight competitive fighters, filtered through the body horror, mechanical despair, and monastic brutality of classic industrial cyberpunk.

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

* Vents hiss white steam, and the HUD core display locks into flashing warning runes.  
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

A disgraced security operative outfitted with stripped-down military cybernetics, setting the frame benchmark for the game.

* **Arc Bolt (236P):** Fires a high-frequency plasma slug horizontally. EX version fires two consecutive piercing bolts.  
* **Piston Upper (623P):** Invincible frame 1 anti-air hydraulic uppercut. Heavy version tracks jump trajectories; EX version provides complete invulnerability through active frames.  
* **Rail-Slide (214K):** Advancing low sweep kick that travels under high projectiles. Unsafe on block at point-blank; spaced tipper hits leave Vex neutral.

### **2\. Sister Null (Rushdown / Cyber-Assassin)**

Excommunicated operative utilizing high-speed pneumatic leg augments and twin high-frequency monofilament forearm blades.

* **Apostasy Rekka (236P \-\> 236P \-\> 236P):** Three-stage slashing sequence. Branch 1 hits mid, Branch 2 can be input as an overhead chop (236K) or low slice (236P), Branch 3 triggers a knockdown retreat.  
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

A heavy industrial platform suspended above massive molten recycling vats, exposed to relentless acid rain.

* **Round 1:** The background shows debtor cages being hoisted into slag crucibles under cold amber floodlights.  
* **Round 2:** Foundry chutes open, dumping glowing orange runoff into lower drains; steam vents erupt around the perimeter.  
* **Final Round:** Emergency sirens flash red; the massive overhead Debt Ledger hologram displays catastrophic default alerts.

## **Transit Line Zero**

The open roof of a high-speed magnetic-levitation freight car racing through the brutalist foundations of the lower slums.

* **Round Mechanics:** Passing overhead neon signs and maintenance arches cast rapid, rhythmic shadow sweeps across the characters, accentuating frame movement and spacing.

## **Cathedral of Cold Iron**

An echoing corporate basilica constructed from dark fluted concrete and tarnished silver relief plates.

* **Round Mechanics:** Rows of cybernetically enslaved choir monks chant in the background; stray wall bounces splinter decorative marble columns, exposing bundle cables beneath the stonework.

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

