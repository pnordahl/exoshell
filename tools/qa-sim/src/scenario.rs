//! Zero-allocation deterministic 10,000-frame Vex-09 vs Kiln-4 combat scenario generator.
//!
//! Cycles through distinct competitive phases so every Phase 1 mechanic is exercised:
//! - Grounded neutral (walk, crouch, SOCD L+R/U+D, pushbox collisions, 6-button normals)
//! - Jump arcs (neutral, forward, backward, crossup, air normals)
//! - Motion specials & EX Overclock specials (`236P`, `623P/2P`, `214K`, `360P/2P`)
//! - Throws & 9-frame Throw Tech windows (`LP+LK` / `MACRO_THROW`)
//! - Overclock system (Kinetic Guard, Perfect Deflect, Surge Dash, Breach Impact)
//! - Thermal Meltdown exhaustion & 600-frame recovery cycle
//! - Override Super L1 / L2 / L3 motion sequences (`236236P`, `236236K`, `214214P`)

use exoshell_contracts::{InputPacket, MAX_FIGHTERS, input_bits};

/// Deterministic 64-bit SplitMix64 mixing step (zero floats, zero allocations).
#[inline]
const fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Generate deterministic `[P1 (Vex-09), P2 (Kiln-4)]` inputs for `frame` (`1`-based).
///
/// Pure stack/integer computation — guaranteed zero heap allocations.
#[inline]
pub const fn phase1_match_inputs(frame: u64, seed: u64) -> [InputPacket; MAX_FIGHTERS] {
    // Rotate through 7 structured 1,200-frame mechanic blocks, then deterministic scramble.
    let cycle_frame = frame.wrapping_add(seed.wrapping_mul(97)) % 2_000;

    let (p1_bits, p2_bits) = if cycle_frame < 260 {
        // Phase A: Grounded neutral, pushbox spacing, SOCD cleaning, standing/crouching 6-button normals.
        grounded_neutral_phase(cycle_frame)
    } else if cycle_frame < 520 {
        // Phase B: Jump arcs (neutral, forward, backward, cross-ups) & jumping normals.
        jump_arc_phase(cycle_frame - 260)
    } else if cycle_frame < 860 {
        // Phase C: Specials & EX Overclock specials (236P, 623+2P, 214K, 360P command grab).
        specials_phase(cycle_frame - 520)
    } else if cycle_frame < 1_060 {
        // Phase D: Close-range Throws & 9-frame Throw Tech windows.
        throw_and_tech_phase(cycle_frame - 860)
    } else if cycle_frame < 1_560 {
        // Phase E: Overclock exhaustion (Kinetic Guard, Perfect Deflect, Surge Dash, Breach Impact) -> Meltdown.
        overclock_and_meltdown_phase(cycle_frame - 1_060)
    } else if cycle_frame < 1_800 {
        // Phase F: Override Super L1 / L2 / L3 motion inputs (236236P/K, 214214P/K).
        override_super_phase(cycle_frame - 1_560)
    } else {
        // Phase G: High-entropy deterministic scramble mixing all inputs & macros.
        deterministic_scramble_phase(frame, seed)
    };

    [
        InputPacket::new(frame, 0, p1_bits),
        InputPacket::new(frame, 1, p2_bits),
    ]
}

#[inline]
const fn grounded_neutral_phase(t: u64) -> (u16, u16) {
    let p1 = match t % 32 {
        0..=5 => input_bits::RIGHT,
        6 => input_bits::LP,
        7..=8 => input_bits::DOWN | input_bits::LK,
        9 => input_bits::MP,
        10..=11 => input_bits::LEFT,
        12 => input_bits::DOWN | input_bits::MK,
        13 => input_bits::HP,
        14 => input_bits::LEFT | input_bits::RIGHT | input_bits::LP, // SOCD L+R neutral
        15 => input_bits::UP | input_bits::DOWN | input_bits::HK,    // SOCD U+D neutral
        16..=19 => input_bits::RIGHT,
        20 => input_bits::DOWN | input_bits::MP,
        21 => input_bits::DOWN | input_bits::HP,
        22 => input_bits::HK,
        23..=26 => input_bits::DOWN | input_bits::LEFT, // Crouch block
        27 => input_bits::LK,
        28 => input_bits::MK,
        _ => 0,
    };

    let p2 = match t % 29 {
        0..=6 => input_bits::LEFT,
        7 => input_bits::LP,
        8..=10 => input_bits::DOWN | input_bits::RIGHT, // Crouch guard
        11 => input_bits::MP,
        12 => input_bits::DOWN | input_bits::LK,
        13 => input_bits::HP,
        14..=16 => input_bits::RIGHT,
        17 => input_bits::MK,
        18 => input_bits::DOWN | input_bits::HK,
        19 => input_bits::LEFT | input_bits::RIGHT, // SOCD L+R
        20..=23 => input_bits::LEFT,
        24 => input_bits::HK,
        _ => 0,
    };

    (p1, p2)
}

#[inline]
const fn jump_arc_phase(t: u64) -> (u16, u16) {
    // 65-frame cadence accommodates full 44-45f jump arcs + landing recovery.
    let sub = t % 65;
    let p1 = match sub {
        0..=1 => input_bits::UP | input_bits::RIGHT, // Forward jump
        18 => input_bits::MK,                        // Jump-in j.MK
        28 => input_bits::HP,                        // Deep j.HP
        48..=50 => input_bits::UP,                   // Neutral jump check
        58 => input_bits::LP,
        _ => {
            if (t / 65).is_multiple_of(2) {
                input_bits::RIGHT
            } else {
                input_bits::LEFT
            }
        }
    };

    let p2 = match t % 60 {
        0..=1 => input_bits::UP | input_bits::LEFT, // Forward jump (facing left)
        20 => input_bits::HK,                       // Air j.HK
        32 => input_bits::DOWN | input_bits::HP,    // Anti-air attempt on ground
        45..=46 => input_bits::UP | input_bits::RIGHT, // Back jump
        _ => input_bits::LEFT,
    };

    (p1, p2)
}

#[inline]
const fn specials_phase(t: u64) -> (u16, u16) {
    // Vex-09: 236+P (Arc Bolt), 623+2P (EX Piston Upper), 214+K (Rail-Slide)
    let p1 = match t % 48 {
        // Walk into spacing
        0..=3 => input_bits::RIGHT,
        // 236 + LP (Arc Bolt)
        4 => input_bits::DOWN,
        5 => input_bits::DOWN | input_bits::RIGHT,
        6 => input_bits::RIGHT | input_bits::LP,
        // 214 + MK (Rail-Slide)
        18 => input_bits::DOWN,
        19 => input_bits::DOWN | input_bits::LEFT,
        20 => input_bits::LEFT | input_bits::MK,
        // 623 + LP+MP (EX Piston Upper)
        32 => input_bits::RIGHT,
        33 => input_bits::DOWN,
        34 => input_bits::DOWN | input_bits::RIGHT | input_bits::LP | input_bits::MP,
        // 623 + HP (Standard Piston Upper)
        42 => input_bits::RIGHT,
        43 => input_bits::DOWN,
        44 => input_bits::DOWN | input_bits::RIGHT | input_bits::HP,
        _ => 0,
    };

    // Kiln-4 (typically facing left): 360+P (Smelter Press), 623+P (Vapor Lariat), 236+P (Thermal Vent)
    let p2 = match t % 52 {
        0..=4 => input_bits::LEFT,
        // 360 motion + HP (Smelter Press command grab)
        5 => input_bits::RIGHT,
        6 => input_bits::DOWN | input_bits::RIGHT,
        7 => input_bits::DOWN,
        8 => input_bits::DOWN | input_bits::LEFT,
        9 => input_bits::LEFT,
        10 => input_bits::UP | input_bits::LEFT | input_bits::HP,
        // 236 (facing left -> 214 cardinal) + MP (Thermal Vent)
        24 => input_bits::DOWN,
        25 => input_bits::DOWN | input_bits::LEFT,
        26 => input_bits::LEFT | input_bits::MP,
        // 623 (facing left -> 421 cardinal) + LP+MP (EX Vapor Lariat)
        38 => input_bits::LEFT,
        39 => input_bits::DOWN,
        40 => input_bits::DOWN | input_bits::LEFT | input_bits::LP | input_bits::MP,
        _ => input_bits::LEFT,
    };

    (p1, p2)
}

#[inline]
const fn throw_and_tech_phase(t: u64) -> (u16, u16) {
    // Walk together into throw range, then execute throws and staggered 9f-window techs.
    let sub = t % 50;
    let p1 = match sub {
        0..=11 => input_bits::RIGHT,
        12 => input_bits::LP | input_bits::LK, // Clean throw attempt
        30 => input_bits::MACRO_THROW,         // Throw tech timing test
        42 => input_bits::LEFT | input_bits::LP | input_bits::LK, // Back throw
        _ => 0,
    };
    let p2 = match sub {
        0..=11 => input_bits::LEFT,
        15 => input_bits::LP | input_bits::LK, // 3f delayed throw tech (within 9f window)
        30 => input_bits::MACRO_THROW,         // Same-frame throw tech
        36..=40 => input_bits::LEFT,
        _ => 0,
    };
    (p1, p2)
}

#[inline]
const fn overclock_and_meltdown_phase(t: u64) -> (u16, u16) {
    // Deliberately exercise Kinetic Guard, Perfect Deflect, Surge Dash, Breach Impact,
    // and sustained Overclock spend to trigger Thermal Meltdown + recovery.
    let p1 = if t < 70 {
        // Hold Kinetic Guard for >60f (exact 0.5 cells/sec drain).
        input_bits::MP | input_bits::MK
    } else if t < 240 {
        // Rapid Surge Dash + Breach Impact bursts to exhaust Overclock into Meltdown.
        match t % 24 {
            0..=1 => input_bits::MACRO_DASH,
            6..=7 => input_bits::MACRO_BREACH,
            12..=13 => input_bits::HP | input_bits::HK,
            18..=19 => input_bits::MACRO_PARRY,
            _ => input_bits::RIGHT,
        }
    } else {
        // Pressure & guard exchange during Meltdown countdown.
        match t % 18 {
            0..=4 => input_bits::LEFT,
            5..=6 => input_bits::DOWN | input_bits::LEFT,
            7 => input_bits::MP,
            10 => input_bits::MACRO_PARRY,
            _ => input_bits::RIGHT,
        }
    };

    let p2 = if t < 120 {
        match t % 16 {
            0..=3 => input_bits::LEFT,
            4 => input_bits::MP, // Gives P1 Perfect Deflect / Kinetic Guard contact
            8..=9 => input_bits::MACRO_BREACH,
            12 => input_bits::MACRO_DASH,
            _ => input_bits::LEFT,
        }
    } else if t < 300 {
        // Sustain Kinetic Guard + Breach Impact to push P2 into Meltdown as well.
        match t % 20 {
            0..=5 => input_bits::MACRO_PARRY,
            8..=9 => input_bits::MACRO_BREACH,
            14..=15 => input_bits::MACRO_DASH,
            _ => input_bits::LEFT,
        }
    } else {
        match t % 15 {
            0..=4 => input_bits::LEFT,
            5 => input_bits::HP,
            9 => input_bits::MACRO_BREACH,
            _ => 0,
        }
    };

    (p1, p2)
}

#[inline]
const fn override_super_phase(t: u64) -> (u16, u16) {
    // Exercise double-QCF (236236+P -> L1) and double-QCB (214214+P -> L2, 214214+K -> L3).
    let p1 = match t % 60 {
        // Level 1: 236236 + LP
        0 => input_bits::DOWN,
        1 => input_bits::DOWN | input_bits::RIGHT,
        2 => input_bits::RIGHT,
        3 => input_bits::DOWN,
        4 => input_bits::DOWN | input_bits::RIGHT,
        5 => input_bits::RIGHT | input_bits::LP,
        // Level 2: 214214 + MP
        20 => input_bits::DOWN,
        21 => input_bits::DOWN | input_bits::LEFT,
        22 => input_bits::LEFT,
        23 => input_bits::DOWN,
        24 => input_bits::DOWN | input_bits::LEFT,
        25 => input_bits::LEFT | input_bits::MP,
        // Level 3: 214214 + HK
        40 => input_bits::DOWN,
        41 => input_bits::DOWN | input_bits::LEFT,
        42 => input_bits::LEFT,
        43 => input_bits::DOWN,
        44 => input_bits::DOWN | input_bits::LEFT,
        45 => input_bits::LEFT | input_bits::HK,
        _ => input_bits::RIGHT,
    };

    let p2 = match t % 60 {
        // Level 1: 236236 (left-facing) + LP
        10 => input_bits::DOWN,
        11 => input_bits::DOWN | input_bits::LEFT,
        12 => input_bits::LEFT,
        13 => input_bits::DOWN,
        14 => input_bits::DOWN | input_bits::LEFT,
        15 => input_bits::LEFT | input_bits::LP,
        // Level 2: 214214 (left-facing) + MP
        30 => input_bits::DOWN,
        31 => input_bits::DOWN | input_bits::RIGHT,
        32 => input_bits::RIGHT,
        33 => input_bits::DOWN,
        34 => input_bits::DOWN | input_bits::RIGHT,
        35 => input_bits::RIGHT | input_bits::MP,
        // Level 3: 214214 (left-facing) + HK
        50 => input_bits::DOWN,
        51 => input_bits::DOWN | input_bits::RIGHT,
        52 => input_bits::RIGHT,
        53 => input_bits::DOWN,
        54 => input_bits::DOWN | input_bits::RIGHT,
        55 => input_bits::RIGHT | input_bits::HK,
        _ => input_bits::LEFT,
    };

    (p1, p2)
}

#[inline]
const fn deterministic_scramble_phase(frame: u64, seed: u64) -> (u16, u16) {
    let h1 = mix64(frame.wrapping_mul(0x517c_c1b7_2722_0a95) ^ seed);
    let h2 = mix64(h1 ^ 0x2545_f491_4f6c_dd1d);
    let mask: u16 = (1 << 14) - 1;
    // Keep button density realistic (~2-3 bits per frame) rather than all bits mashed simultaneously.
    let p1 = ((h1 & 0x3fff) as u16) & (((h1 >> 16) & 0x3fff) as u16) & mask;
    let p2 = ((h2 & 0x3fff) as u16) & (((h2 >> 16) & 0x3fff) as u16) & mask;
    (p1, p2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_exercises_all_control_classes_deterministically() {
        let mut saw_jump = false;
        let mut saw_throw = false;
        let mut saw_parry = false;
        let mut saw_breach = false;
        let mut saw_dash = false;
        let mut saw_socd_lr = false;
        let mut saw_socd_ud = false;

        for f in 1..=2_000u64 {
            let a = phase1_match_inputs(f, 0);
            let b = phase1_match_inputs(f, 0);
            assert_eq!(a, b);

            for pkt in a {
                let bits = pkt.buttons;
                if (bits & input_bits::UP) != 0 && (bits & input_bits::DOWN) == 0 {
                    saw_jump = true;
                }
                if (bits & input_bits::MACRO_THROW) != 0
                    || ((bits & input_bits::LP) != 0 && (bits & input_bits::LK) != 0)
                {
                    saw_throw = true;
                }
                if (bits & input_bits::MACRO_PARRY) != 0
                    || ((bits & input_bits::MP) != 0 && (bits & input_bits::MK) != 0)
                {
                    saw_parry = true;
                }
                if (bits & input_bits::MACRO_BREACH) != 0
                    || ((bits & input_bits::HP) != 0 && (bits & input_bits::HK) != 0)
                {
                    saw_breach = true;
                }
                if (bits & input_bits::MACRO_DASH) != 0 {
                    saw_dash = true;
                }
                if (bits & input_bits::LEFT) != 0 && (bits & input_bits::RIGHT) != 0 {
                    saw_socd_lr = true;
                }
                if (bits & input_bits::UP) != 0 && (bits & input_bits::DOWN) != 0 {
                    saw_socd_ud = true;
                }
            }
        }

        assert!(saw_jump);
        assert!(saw_throw);
        assert!(saw_parry);
        assert!(saw_breach);
        assert!(saw_dash);
        assert!(saw_socd_lr);
        assert!(saw_socd_ud);
    }
}
