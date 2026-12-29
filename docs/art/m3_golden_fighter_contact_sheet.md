# EXOSHELL — Phase 3A Milestone M3 Golden Fighter Contact Sheet (`VEX-09` × `DECK 09 // RAINFALL`)

- **Creative Review Gate Status:** **PASS**
- **Hero Benchmark Rig (P1 — VEX-09):** `client/rendering/assets/fighters/vex-09/vex_09_l3.glb` (`L3_AAA_RIG`, 33,316 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
- **Opponent Rig (P2 — NULL-0):** `client/rendering/assets/fighters/null-0/null_0_l3.glb` (`L3_AAA_RIG`, 20,711 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 51 manifest clips at 0-frame drift)
- **Stage:** `DECK 09 // RAINFALL` (wet steel mesh grating `#0E1116`, metallic `0.75`, puddle roughness `0.12–0.22`, Forward+ SSR, raindrop ripple normal map, 3 hovering matte-white `#F2F2F0` drones, 2 translucent Swiss-grid holographic telemetry monoliths, Round 1/2/Final Round escalation)
- **HUD:** Swiss-grid `MatchHUD` (solid Health bar on top, 6 segmented `THERMAL CORE` cells underneath with live `°C` readout + flashing 45° hazard chevrons in Thermal Lock, stark grotesque `99` / `ROUND 01`, 3-stock geometric `OVERRIDE` meters)
- **Min Measured VEX-09 Silhouette Contrast:** **4.34:1** (Gate: `>= 3.00:1`)
- **Max Measured Frame Time (CPU/GPU):** **4.62 ms** (Gate: `<= 16.60 ms` @ 60.0 FPS)

## 16:9 Contact Sheet (6 Panels @ 1920x1080)

![M3 Golden Fighter 6-Panel Contact Sheet 16:9](m3_golden_fighter_contact_sheet.png)

## 21:9 Ultrawide Contact Sheet (6 Panels @ 2560x1080)

![M3 Golden Fighter 6-Panel Contact Sheet 21:9](m3_golden_fighter_contact_sheet_21x9.png)

## Measured Silhouette Contrast & Frame Telemetry (16:9 + 21:9)

| Panel | Aspect / Resolution | VEX-09 Contrast (Body / Rim) | P2 Contrast | VEX-09 FG / BG Luma | CPU / GPU Frame Time | Gate |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| 1. Neutral Stance (Round 1) | 16:9 (1920x1080) | **4.79:1** (body 3.81 / rim 4.79) | 7.22:1 | 61.6% / 23.1% | 0.34 ms / 4.12 ms | **PASS** |
| 2. Piston Upper + Overclock Afterimages + Smear | 16:9 (1920x1080) | **7.21:1** (body 6.49 / rim 7.21) | 7.24:1 | 76.3% / 14.9% | 0.22 ms / 4.08 ms | **PASS** |
| 3. 5HP Hit-Stop + Nitrogen + Cyan-Teal Biopolymer | 16:9 (1920x1080) | **4.50:1** (body 4.17 / rim 4.50) | 8.08:1 | 62.5% / 19.8% | 0.18 ms / 3.21 ms | **PASS** |
| 4. Thermal Lock (Flashing HUD Chevrons + Venting) | 16:9 (1920x1080) | **5.72:1** (body 5.45 / rim 5.72) | 6.76:1 | 82.2% / 20.9% | 0.19 ms / 3.28 ms | **PASS** |
| 5. OVERRIDE L3 Flatline Super Freeze | 16:9 (1920x1080) | **10.43:1** (body 9.30 / rim 10.43) | N/A (L3 close-up) | 76.3% / 11.1% | 0.15 ms / 3.21 ms | **PASS** |
| 6. Final Round Stage Escalation | 16:9 (1920x1080) | **4.93:1** (body 4.12 / rim 4.93) | 6.94:1 | 61.0% / 18.5% | 0.17 ms / 3.64 ms | **PASS** |
| 1. Neutral Stance (Round 1) | 21:9 (2560x1080) | **4.71:1** (body 3.77 / rim 4.71) | 7.24:1 | 61.6% / 23.6% | 0.20 ms / 3.99 ms | **PASS** |
| 2. Piston Upper + Overclock Afterimages + Smear | 21:9 (2560x1080) | **7.25:1** (body 6.47 / rim 7.25) | 7.26:1 | 76.2% / 14.9% | 0.18 ms / 4.62 ms | **PASS** |
| 3. 5HP Hit-Stop + Nitrogen + Cyan-Teal Biopolymer | 21:9 (2560x1080) | **4.34:1** (body 4.08 / rim 4.34) | 8.71:1 | 62.8% / 20.4% | 0.22 ms / 4.04 ms | **PASS** |
| 4. Thermal Lock (Flashing HUD Chevrons + Venting) | 21:9 (2560x1080) | **4.96:1** (body 4.27 / rim 4.96) | 6.72:1 | 68.8% / 20.8% | 0.22 ms / 3.87 ms | **PASS** |
| 5. OVERRIDE L3 Flatline Super Freeze | 21:9 (2560x1080) | **11.59:1** (body 9.90 / rim 11.59) | N/A (L3 close-up) | 77.8% / 9.5% | 0.19 ms / 3.76 ms | **PASS** |
| 6. Final Round Stage Escalation | 21:9 (2560x1080) | **5.17:1** (body 4.29 / rim 5.17) | 6.98:1 | 61.1% / 17.8% | 0.20 ms / 4.13 ms | **PASS** |

## Active Roster Asset Status

- **VEX-09** (`vex-09`): `client/rendering/assets/fighters/vex-09/vex_09_l3.glb` (`L3_AAA_RIG`, 33,316 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
- **NULL-0** (`null-0`): `client/rendering/assets/fighters/null-0/null_0_l3.glb` (`L3_AAA_RIG`, 20,711 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 51 manifest clips at 0-frame drift)
- **KILN-4** (`kiln-4`): `client/rendering/assets/fighters/kiln-4/kiln_4_l3.glb` (`L3_AAA_RIG`, 31,330 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 48 manifest clips at 0-frame drift)
- **OPTIC KANE** (`optic-kane`): `client/rendering/assets/fighters/optic-kane/optic_kane_l3.glb` (`L3_AAA_RIG`, 32,345 tris <= 45,000, 29/96 bones, 4/4 required sockets, 10 embedded stepped 60 FPS clips + 46 manifest clips at 0-frame drift)
