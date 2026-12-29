# EXOSHELL — Phase 3A Milestone M3 Golden Fighter Contact Sheet (`VEX-09` × `DECK 09 // RAINFALL`)

- **Creative Review Gate Status:** **PASS**
- **Hero Benchmark Rig (P1 — VEX-09):** `client/rendering/assets/fighters/vex-09/vex_09_l3.glb` (`L3_AAA_RIG`, 33,080 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
- **Opponent Rig (P2 — NULL-0):** `client/rendering/assets/fighters/null-0/null_0_l3.glb` (`L3_AAA_RIG`, 44,415 tris <= 45,000, 29/96 bones, 4/4 required sockets, 7 embedded stepped 60 FPS clips + 51 manifest clips at 0-frame drift)
- **Stage:** `DECK 09 // RAINFALL` (wet steel mesh grating `#0E1116`, metallic `0.75`, puddle roughness `0.12–0.22`, Forward+ SSR, raindrop ripple normal map, 3 hovering matte-white `#F2F2F0` drones, 2 translucent Swiss-grid holographic telemetry monoliths, Round 1/2/Final Round escalation)
- **HUD:** Swiss-grid `MatchHUD` (solid Health bar on top, 6 segmented `THERMAL CORE` cells underneath with live `°C` readout + flashing 45° hazard chevrons in Thermal Lock, stark grotesque `99` / `ROUND 01`, 3-stock geometric `OVERRIDE` meters)
- **Min Measured VEX-09 Silhouette Contrast:** **3.59:1** (Gate: `>= 3.00:1`)
- **Max Measured Frame Time (CPU/GPU):** **4.94 ms** (Gate: `<= 16.60 ms` @ 60.0 FPS)

## 16:9 Contact Sheet (6 Panels @ 1920x1080)

![M3 Golden Fighter 6-Panel Contact Sheet 16:9](m3_golden_fighter_contact_sheet.png)

## 21:9 Ultrawide Contact Sheet (6 Panels @ 2560x1080)

![M3 Golden Fighter 6-Panel Contact Sheet 21:9](m3_golden_fighter_contact_sheet_21x9.png)

## Measured Silhouette Contrast & Frame Telemetry (16:9 + 21:9)

| Panel | Aspect / Resolution | VEX-09 Contrast (Body / Rim) | P2 Contrast | VEX-09 FG / BG Luma | CPU / GPU Frame Time | Gate |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| 1. Neutral Stance (Round 1) | 16:9 (1920x1080) | **4.05:1** (body 3.08 / rim 4.05) | 5.57:1 | 52.0% / 23.4% | 0.29 ms / 3.22 ms | **PASS** |
| 2. Piston Upper + Overclock Afterimages + Smear | 16:9 (1920x1080) | **6.51:1** (body 5.70 / rim 6.51) | 5.90:1 | 70.9% / 15.1% | 0.20 ms / 3.86 ms | **PASS** |
| 3. 5HP Hit-Stop + Nitrogen + Cyan-Teal Biopolymer | 16:9 (1920x1080) | **3.67:1** (body 3.33 / rim 3.67) | 7.39:1 | 52.6% / 19.8% | 0.19 ms / 3.08 ms | **PASS** |
| 4. Thermal Lock (Flashing HUD Chevrons + Venting) | 16:9 (1920x1080) | **5.26:1** (body 4.84 / rim 5.26) | 5.33:1 | 75.9% / 20.8% | 0.18 ms / 3.53 ms | **PASS** |
| 5. OVERRIDE L3 Flatline Super Freeze | 16:9 (1920x1080) | **9.58:1** (body 8.04 / rim 9.58) | N/A (L3 close-up) | 69.5% / 11.0% | 0.18 ms / 3.49 ms | **PASS** |
| 6. Final Round Stage Escalation | 16:9 (1920x1080) | **4.40:1** (body 3.44 / rim 4.40) | 5.84:1 | 50.5% / 17.7% | 0.19 ms / 3.22 ms | **PASS** |
| 1. Neutral Stance (Round 1) | 21:9 (2560x1080) | **4.06:1** (body 3.06 / rim 4.06) | 5.71:1 | 52.1% / 23.7% | 0.19 ms / 3.72 ms | **PASS** |
| 2. Piston Upper + Overclock Afterimages + Smear | 21:9 (2560x1080) | **6.55:1** (body 5.78 / rim 6.55) | 5.88:1 | 71.0% / 15.0% | 0.20 ms / 4.67 ms | **PASS** |
| 3. 5HP Hit-Stop + Nitrogen + Cyan-Teal Biopolymer | 21:9 (2560x1080) | **3.59:1** (body 3.29 / rim 3.59) | 7.24:1 | 52.7% / 20.4% | 0.22 ms / 4.38 ms | **PASS** |
| 4. Thermal Lock (Flashing HUD Chevrons + Venting) | 21:9 (2560x1080) | **5.17:1** (body 4.67 / rim 5.17) | 5.30:1 | 74.2% / 20.9% | 0.26 ms / 4.94 ms | **PASS** |
| 5. OVERRIDE L3 Flatline Super Freeze | 21:9 (2560x1080) | **10.16:1** (body 8.19 / rim 10.16) | N/A (L3 close-up) | 68.2% / 9.3% | 0.22 ms / 3.79 ms | **PASS** |
| 6. Final Round Stage Escalation | 21:9 (2560x1080) | **4.23:1** (body 3.34 / rim 4.23) | 5.64:1 | 50.6% / 18.2% | 0.19 ms / 4.09 ms | **PASS** |

## Active Roster Asset Status

- **VEX-09** (`vex-09`): `client/rendering/assets/fighters/vex-09/vex_09_l3.glb` (`L3_AAA_RIG`, 33,080 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
- **NULL-0** (`null-0`): `client/rendering/assets/fighters/null-0/null_0_l3.glb` (`L3_AAA_RIG`, 44,415 tris <= 45,000, 29/96 bones, 4/4 required sockets, 7 embedded stepped 60 FPS clips + 51 manifest clips at 0-frame drift)
- **KILN-4** (`kiln-4`): `client/rendering/assets/fighters/kiln-4/kiln_4_l3.glb` (`L3_AAA_RIG`, 30,846 tris <= 45,000, 29/96 bones, 4/4 required sockets, 7 embedded stepped 60 FPS clips + 48 manifest clips at 0-frame drift)
- **OPTIC KANE** (`optic-kane`): `client/rendering/assets/fighters/optic-kane/optic_kane_l3.glb` (`L3_AAA_RIG`, 31,817 tris <= 45,000, 29/96 bones, 4/4 required sockets, 7 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
