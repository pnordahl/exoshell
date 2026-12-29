//! Deterministic input decoding, directional history, 4-frame input buffer, and motion parser.

use crate::moves::{
    FighterMoveset, InputMotion, MAX_CANCEL_TARGETS, MAX_CANCEL_WINDOWS, MoveCategory, MoveDef,
};
use crate::state::DIR_HISTORY_LEN;
use exoshell_contracts::{FacingDirection, INPUT_BUFFER_FRAMES, InputPacket, input_bits};

/// All six attack button bits combined.
pub const ATTACK_BUTTONS_MASK: u16 = input_bits::LP
    | input_bits::MP
    | input_bits::HP
    | input_bits::LK
    | input_bits::MK
    | input_bits::HK;

/// Punch button bits (`LP | MP | HP`).
pub const PUNCH_MASK: u16 = input_bits::LP | input_bits::MP | input_bits::HP;

/// Kick button bits (`LK | MK | HK`).
pub const KICK_MASK: u16 = input_bits::LK | input_bits::MK | input_bits::HK;

/// Convert SOCD-cleaned button bits into facing-relative numpad direction (`1..=9`, `5` = neutral).
#[inline]
pub const fn buttons_to_numpad(buttons: u16, facing: FacingDirection) -> u8 {
    let raw_right = (buttons & input_bits::RIGHT) != 0;
    let raw_left = (buttons & input_bits::LEFT) != 0;
    let up = (buttons & input_bits::UP) != 0;
    let down = (buttons & input_bits::DOWN) != 0;

    let (fwd, back) = match facing {
        FacingDirection::FacingRight => (raw_right, raw_left),
        FacingDirection::FacingLeft => (raw_left, raw_right),
    };

    let horiz: u8 = if fwd {
        6
    } else if back {
        4
    } else {
        5
    };

    if up {
        horiz + 3
    } else if down {
        horiz - 3
    } else {
        horiz
    }
}

/// Returns `true` if the player is holding relative Back (`4`, `1`, or `7`).
#[inline]
pub const fn is_holding_back(buttons: u16, facing: FacingDirection) -> bool {
    match facing {
        FacingDirection::FacingRight => (buttons & input_bits::LEFT) != 0,
        FacingDirection::FacingLeft => (buttons & input_bits::RIGHT) != 0,
    }
}

/// Returns `true` if the player is holding relative Forward (`6`, `3`, or `9`).
#[inline]
pub const fn is_holding_forward(buttons: u16, facing: FacingDirection) -> bool {
    match facing {
        FacingDirection::FacingRight => (buttons & input_bits::RIGHT) != 0,
        FacingDirection::FacingLeft => (buttons & input_bits::LEFT) != 0,
    }
}

/// Count how many punch buttons are set in `buttons`.
#[inline]
pub const fn punch_count(buttons: u16) -> u32 {
    (buttons & PUNCH_MASK).count_ones()
}

/// Count how many kick buttons are set in `buttons`.
#[inline]
pub const fn kick_count(buttons: u16) -> u32 {
    (buttons & KICK_MASK).count_ones()
}

/// Returns `true` if Throw input (`LP + LK` or `MACRO_THROW`) is present.
#[inline]
pub const fn is_throw_pressed(pressed_or_held: u16, newly_pressed: u16) -> bool {
    if (newly_pressed & input_bits::MACRO_THROW) != 0 {
        return true;
    }
    let has_both =
        (pressed_or_held & (input_bits::LP | input_bits::LK)) == (input_bits::LP | input_bits::LK);
    let fresh_part = (newly_pressed & (input_bits::LP | input_bits::LK)) != 0;
    has_both && fresh_part
}

/// Returns `true` if Breach Impact input (`HP + HK` or `MACRO_BREACH`) is freshly pressed.
#[inline]
pub const fn is_breach_pressed(held: u16, newly_pressed: u16) -> bool {
    if (newly_pressed & input_bits::MACRO_BREACH) != 0 {
        return true;
    }
    let has_both = (held & (input_bits::HP | input_bits::HK)) == (input_bits::HP | input_bits::HK);
    let fresh_part = (newly_pressed & (input_bits::HP | input_bits::HK)) != 0;
    has_both && fresh_part
}

/// Returns `true` if Kinetic Guard (`MP + MK` or `MACRO_PARRY`) is held.
#[inline]
pub const fn is_parry_held(buttons: u16) -> bool {
    (buttons & input_bits::MACRO_PARRY) != 0
        || ((buttons & input_bits::MP) != 0 && (buttons & input_bits::MK) != 0)
}

/// Compute union of freshly pressed button bits within the 4-frame input buffer window
/// strictly newer than `consumed_frame`.
pub fn buffered_newly_pressed(
    ring: &[InputPacket; INPUT_BUFFER_FRAMES],
    current_frame: u64,
    consumed_frame: u64,
) -> (u16, u64) {
    // Sort the 4 ring entries chronologically by `frame_number` using an inline insertion sort.
    let mut ordered = *ring;
    let mut i = 1;
    while i < INPUT_BUFFER_FRAMES {
        let key = ordered[i];
        let mut j = i;
        while j > 0 && ordered[j - 1].frame_number > key.frame_number {
            ordered[j] = ordered[j - 1];
            j -= 1;
        }
        ordered[j] = key;
        i += 1;
    }

    let mut rising_union = 0u16;
    let mut newest = consumed_frame;
    let mut prev_bits = 0u16;
    let mut idx = 0;
    while idx < INPUT_BUFFER_FRAMES {
        let pkt = ordered[idx];
        if pkt.frame_number > 0
            && pkt.frame_number <= current_frame
            && current_frame.saturating_sub(pkt.frame_number) < INPUT_BUFFER_FRAMES as u64
        {
            if pkt.frame_number > consumed_frame {
                let rising = pkt.buttons & !prev_bits;
                rising_union |= rising;
                if pkt.frame_number > newest {
                    newest = pkt.frame_number;
                }
            }
            prev_bits = pkt.buttons;
        }
        idx += 1;
    }

    (rising_union, newest)
}

/// Read the `age`-th most recent numpad direction (`age = 0` is current frame).
#[inline]
fn dir_at(history: &[u8; DIR_HISTORY_LEN], cursor: u8, age: usize) -> u8 {
    let idx = (cursor as usize + DIR_HISTORY_LEN - 1 - (age % DIR_HISTORY_LEN)) % DIR_HISTORY_LEN;
    history[idx]
}

/// Check if an ordered sequence of directions appears chronologically within the last `window` frames.
fn has_sequence(history: &[u8; DIR_HISTORY_LEN], cursor: u8, window: usize, seq: &[u8]) -> bool {
    let w = window.min(DIR_HISTORY_LEN);
    let mut step = 0;
    let mut age = w;
    while age > 0 {
        age -= 1;
        let d = dir_at(history, cursor, age);
        if d == seq[step] {
            step += 1;
            if step == seq.len() {
                return true;
            }
        }
    }
    false
}

/// Check if a forward (`66`) or backward (`44`) double-tap dash occurred on the current frame.
pub fn detect_double_tap_dash(history: &[u8; DIR_HISTORY_LEN], cursor: u8, target_dir: u8) -> bool {
    // Current frame must be `target_dir` and previous frame must NOT be `target_dir` (fresh tap).
    if dir_at(history, cursor, 0) != target_dir || dir_at(history, cursor, 1) == target_dir {
        return false;
    }
    has_sequence(history, cursor, 12, &[target_dir, 5, target_dir])
}

/// Detect Quarter-Circle Forward (`236`).
pub fn has_qcf(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    has_sequence(history, cursor, 14, &[2, 3, 6]) || has_sequence(history, cursor, 12, &[2, 6])
}

/// Detect Quarter-Circle Back (`214`).
pub fn has_qcb(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    has_sequence(history, cursor, 14, &[2, 1, 4]) || has_sequence(history, cursor, 12, &[2, 4])
}

/// Detect Dragon Punch (`623`).
pub fn has_dp(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    has_sequence(history, cursor, 14, &[6, 2, 3]) || has_sequence(history, cursor, 14, &[3, 2, 3])
}

/// Detect Double QCF (`236236`) with strict two-cycle filtering to prevent accidental activation.
pub fn has_double_qcf(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    has_sequence(history, cursor, 22, &[2, 6, 2, 6])
}

/// Detect Double QCB (`214214`) with strict two-cycle filtering.
pub fn has_double_qcb(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    has_sequence(history, cursor, 22, &[2, 4, 2, 4])
}

/// Detect 360/270-degree command grab motion (`360`) across the last 18 frames.
pub fn has_360(history: &[u8; DIR_HISTORY_LEN], cursor: u8) -> bool {
    let mut saw_fwd = false;
    let mut saw_down = false;
    let mut saw_back = false;
    let mut saw_up = false;
    let mut age = 0;
    while age < 18 {
        match dir_at(history, cursor, age) {
            6 => saw_fwd = true,
            2 => saw_down = true,
            4 => saw_back = true,
            8 => saw_up = true,
            3 => {
                saw_fwd = true;
                saw_down = true;
            }
            1 => {
                saw_back = true;
                saw_down = true;
            }
            9 => {
                saw_fwd = true;
                saw_up = true;
            }
            7 => {
                saw_back = true;
                saw_up = true;
            }
            _ => {}
        }
        age += 1;
    }
    saw_fwd && saw_down && saw_back && saw_up
}

/// Select the highest-priority move index matching current button presses and directional history.
#[allow(clippy::too_many_arguments)]
pub fn resolve_requested_move(
    moveset: &FighterMoveset,
    history: &[u8; DIR_HISTORY_LEN],
    cursor: u8,
    held_buttons: u16,
    fresh_buttons: u16,
    grounded: bool,
    in_meltdown: bool,
    override_millistocks: u16,
) -> Option<u8> {
    resolve_requested_move_with_air_gate(
        moveset,
        history,
        cursor,
        held_buttons,
        fresh_buttons,
        grounded,
        in_meltdown,
        override_millistocks,
        true,
    )
}

/// Select the highest-priority move index matching current inputs with an explicit
/// `can_air_special` gate (prevents repeated air specials or ground-height air specials).
#[allow(clippy::too_many_arguments)]
pub fn resolve_requested_move_with_air_gate(
    moveset: &FighterMoveset,
    history: &[u8; DIR_HISTORY_LEN],
    cursor: u8,
    held_buttons: u16,
    fresh_buttons: u16,
    grounded: bool,
    in_meltdown: bool,
    override_millistocks: u16,
    can_air_special: bool,
) -> Option<u8> {
    if (fresh_buttons & (ATTACK_BUTTONS_MASK | input_bits::MACRO_THROW | input_bits::MACRO_BREACH))
        == 0
    {
        return None;
    }

    let p_pressed = (fresh_buttons & PUNCH_MASK) != 0;
    let k_pressed = (fresh_buttons & KICK_MASK) != 0;
    let ex_p = p_pressed && punch_count(held_buttons | fresh_buttons) >= 2 && !in_meltdown;
    let ex_k = k_pressed && kick_count(held_buttons | fresh_buttons) >= 2 && !in_meltdown;

    if grounded {
        // 1. Override Supers (strict double-motion + sufficient meter)
        if has_double_qcb(history, cursor) {
            if k_pressed
                && let Some(idx) = moveset.find_by_motion(InputMotion::DoubleQcbK)
                && moveset.moves[idx as usize].override_cost_millistocks <= override_millistocks
            {
                return Some(idx);
            }
            if p_pressed
                && let Some(idx) = moveset.find_by_motion(InputMotion::DoubleQcbP)
                && moveset.moves[idx as usize].override_cost_millistocks <= override_millistocks
            {
                return Some(idx);
            }
        }
        if has_double_qcf(history, cursor) {
            if p_pressed
                && let Some(idx) = moveset.find_by_motion(InputMotion::DoubleQcfP)
                && moveset.moves[idx as usize].override_cost_millistocks <= override_millistocks
            {
                return Some(idx);
            }
            if k_pressed
                && let Some(idx) = moveset.find_by_motion(InputMotion::DoubleQcfK)
                && moveset.moves[idx as usize].override_cost_millistocks <= override_millistocks
            {
                return Some(idx);
            }
        }

        // 2. Command Grab (360P / 360_2P)
        if p_pressed && has_360(history, cursor) {
            if ex_p && let Some(idx) = moveset.find_by_motion(InputMotion::Spd2P) {
                return Some(idx);
            }
            if let Some(idx) = moveset.find_by_motion(InputMotion::SpdP) {
                return Some(idx);
            }
        }

        // 3. Dragon Punch (623P / 623K)
        if has_dp(history, cursor) {
            if ex_p && let Some(idx) = moveset.find_by_motion(InputMotion::Dp2P) {
                return Some(idx);
            }
            if p_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::DpP) {
                return Some(idx);
            }
            if ex_k && let Some(idx) = moveset.find_by_motion(InputMotion::Dp2K) {
                return Some(idx);
            }
            if k_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::DpK) {
                return Some(idx);
            }
        }

        // 4. Quarter-Circle Forward (236P / 236K)
        if has_qcf(history, cursor) {
            if ex_p && let Some(idx) = moveset.find_by_motion(InputMotion::Qcf2P) {
                return Some(idx);
            }
            if p_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::QcfP) {
                return Some(idx);
            }
            if ex_k && let Some(idx) = moveset.find_by_motion(InputMotion::Qcf2K) {
                return Some(idx);
            }
            if k_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::QcfK) {
                return Some(idx);
            }
        }

        // 5. Quarter-Circle Back (214P / 214K)
        if has_qcb(history, cursor) {
            if ex_p && let Some(idx) = moveset.find_by_motion(InputMotion::Qcb2P) {
                return Some(idx);
            }
            if p_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::QcbP) {
                return Some(idx);
            }
            if ex_k && let Some(idx) = moveset.find_by_motion(InputMotion::Qcb2K) {
                return Some(idx);
            }
            if k_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::QcbK) {
                return Some(idx);
            }
        }

        // 6. Universal Macros: Breach Impact (HP+HK) & Throw (LP+LK)
        if is_breach_pressed(held_buttons, fresh_buttons)
            && !in_meltdown
            && let Some(idx) = moveset.find_by_motion(InputMotion::BreachImpact)
        {
            return Some(idx);
        }
        if is_throw_pressed(held_buttons, fresh_buttons)
            && let Some(idx) = moveset.find_by_motion(InputMotion::Throw)
        {
            return Some(idx);
        }

        // 7. Grounded 6-Button Normals (Crouching if DOWN held, else Standing)
        let crouching = (held_buttons & input_bits::DOWN) != 0;
        let normal_motion = if (fresh_buttons & input_bits::HP) != 0 {
            if crouching {
                InputMotion::CrouchHP
            } else {
                InputMotion::StandHP
            }
        } else if (fresh_buttons & input_bits::HK) != 0 {
            if crouching {
                InputMotion::CrouchHK
            } else {
                InputMotion::StandHK
            }
        } else if (fresh_buttons & input_bits::MP) != 0 {
            if crouching {
                InputMotion::CrouchMP
            } else {
                InputMotion::StandMP
            }
        } else if (fresh_buttons & input_bits::MK) != 0 {
            if crouching {
                InputMotion::CrouchMK
            } else {
                InputMotion::StandMK
            }
        } else if (fresh_buttons & input_bits::LP) != 0 {
            if crouching {
                InputMotion::CrouchLP
            } else {
                InputMotion::StandLP
            }
        } else if (fresh_buttons & input_bits::LK) != 0 {
            if crouching {
                InputMotion::CrouchLK
            } else {
                InputMotion::StandLK
            }
        } else {
            InputMotion::None
        };

        if normal_motion != InputMotion::None {
            if let Some(idx) = moveset.find_by_motion(normal_motion) {
                return Some(idx);
            }
            // Fallback to standing normal if crouching variant is absent in minimal YAML
            let fallback = match normal_motion {
                InputMotion::CrouchLP => InputMotion::StandLP,
                InputMotion::CrouchMP => InputMotion::StandMP,
                InputMotion::CrouchHP => InputMotion::StandHP,
                InputMotion::CrouchLK => InputMotion::StandLK,
                InputMotion::CrouchMK => InputMotion::StandMK,
                InputMotion::CrouchHK => InputMotion::StandHK,
                other => other,
            };
            if let Some(idx) = moveset.find_by_motion(fallback) {
                return Some(idx);
            }
        }
    } else {
        // Airborne specials & air normals
        if can_air_special {
            if has_qcb(history, cursor) {
                if ex_p && let Some(idx) = moveset.find_by_motion(InputMotion::AirQcb2P) {
                    return Some(idx);
                }
                if p_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::AirQcbP) {
                    return Some(idx);
                }
            }
            if has_qcf(history, cursor) {
                if ex_k && let Some(idx) = moveset.find_by_motion(InputMotion::AirQcf2K) {
                    return Some(idx);
                }
                if k_pressed && let Some(idx) = moveset.find_by_motion(InputMotion::AirQcfK) {
                    return Some(idx);
                }
            }
        }

        let air_motion = if (fresh_buttons & input_bits::HP) != 0 {
            InputMotion::JumpHP
        } else if (fresh_buttons & input_bits::HK) != 0 {
            InputMotion::JumpHK
        } else if (fresh_buttons & input_bits::MP) != 0 {
            InputMotion::JumpMP
        } else if (fresh_buttons & input_bits::MK) != 0 {
            InputMotion::JumpMK
        } else if (fresh_buttons & input_bits::LP) != 0 {
            InputMotion::JumpLP
        } else if (fresh_buttons & input_bits::LK) != 0 {
            InputMotion::JumpLK
        } else {
            InputMotion::None
        };

        if air_motion != InputMotion::None {
            return moveset.find_by_motion(air_motion);
        }
    }

    None
}

/// Check if the player's current motion/button input matches a specific `InputMotion`.
#[allow(clippy::too_many_arguments)]
fn motion_matches_input(
    motion: InputMotion,
    history: &[u8; DIR_HISTORY_LEN],
    cursor: u8,
    held_buttons: u16,
    fresh_buttons: u16,
    grounded: bool,
    in_meltdown: bool,
    can_air_special: bool,
) -> bool {
    let p_pressed = (fresh_buttons & PUNCH_MASK) != 0;
    let k_pressed = (fresh_buttons & KICK_MASK) != 0;
    let ex_p = p_pressed && punch_count(held_buttons | fresh_buttons) >= 2 && !in_meltdown;
    let ex_k = k_pressed && kick_count(held_buttons | fresh_buttons) >= 2 && !in_meltdown;
    let crouching = (held_buttons & input_bits::DOWN) != 0;

    if grounded {
        match motion {
            InputMotion::DoubleQcbK => k_pressed && has_double_qcb(history, cursor),
            InputMotion::DoubleQcbP => p_pressed && has_double_qcb(history, cursor),
            InputMotion::DoubleQcfP => p_pressed && has_double_qcf(history, cursor),
            InputMotion::DoubleQcfK => k_pressed && has_double_qcf(history, cursor),
            InputMotion::Spd2P => ex_p && has_360(history, cursor),
            InputMotion::SpdP => p_pressed && has_360(history, cursor),
            InputMotion::Dp2P => ex_p && has_dp(history, cursor),
            InputMotion::DpP => p_pressed && has_dp(history, cursor),
            InputMotion::Dp2K => ex_k && has_dp(history, cursor),
            InputMotion::DpK => k_pressed && has_dp(history, cursor),
            InputMotion::Qcf2P => ex_p && has_qcf(history, cursor),
            InputMotion::QcfP => p_pressed && has_qcf(history, cursor),
            InputMotion::Qcf2K => ex_k && has_qcf(history, cursor),
            InputMotion::QcfK => k_pressed && has_qcf(history, cursor),
            InputMotion::Qcb2P => ex_p && has_qcb(history, cursor),
            InputMotion::QcbP => p_pressed && has_qcb(history, cursor),
            InputMotion::Qcb2K => ex_k && has_qcb(history, cursor),
            InputMotion::QcbK => k_pressed && has_qcb(history, cursor),
            InputMotion::StandLP => !crouching && (fresh_buttons & input_bits::LP) != 0,
            InputMotion::StandMP => !crouching && (fresh_buttons & input_bits::MP) != 0,
            InputMotion::StandHP => !crouching && (fresh_buttons & input_bits::HP) != 0,
            InputMotion::StandLK => !crouching && (fresh_buttons & input_bits::LK) != 0,
            InputMotion::StandMK => !crouching && (fresh_buttons & input_bits::MK) != 0,
            InputMotion::StandHK => !crouching && (fresh_buttons & input_bits::HK) != 0,
            InputMotion::CrouchLP => crouching && (fresh_buttons & input_bits::LP) != 0,
            InputMotion::CrouchMP => crouching && (fresh_buttons & input_bits::MP) != 0,
            InputMotion::CrouchHP => crouching && (fresh_buttons & input_bits::HP) != 0,
            InputMotion::CrouchLK => crouching && (fresh_buttons & input_bits::LK) != 0,
            InputMotion::CrouchMK => crouching && (fresh_buttons & input_bits::MK) != 0,
            InputMotion::CrouchHK => crouching && (fresh_buttons & input_bits::HK) != 0,
            _ => false,
        }
    } else {
        match motion {
            InputMotion::AirQcb2P => can_air_special && ex_p && has_qcb(history, cursor),
            InputMotion::AirQcbP => can_air_special && p_pressed && has_qcb(history, cursor),
            InputMotion::AirQcf2K => can_air_special && ex_k && has_qcf(history, cursor),
            InputMotion::AirQcfK => can_air_special && k_pressed && has_qcf(history, cursor),
            InputMotion::JumpLP => (fresh_buttons & input_bits::LP) != 0,
            InputMotion::JumpMP => (fresh_buttons & input_bits::MP) != 0,
            InputMotion::JumpHP => (fresh_buttons & input_bits::HP) != 0,
            InputMotion::JumpLK => (fresh_buttons & input_bits::LK) != 0,
            InputMotion::JumpMK => (fresh_buttons & input_bits::MK) != 0,
            InputMotion::JumpHK => (fresh_buttons & input_bits::HK) != 0,
            _ => false,
        }
    }
}

/// Priority tier for ranking competing cancel targets (higher wins: Supers > EX > Specials > Normals).
#[inline]
const fn cancel_target_priority(mv: &MoveDef) -> u8 {
    match mv.category {
        MoveCategory::SuperL3 => 7,
        MoveCategory::SuperL2 => 6,
        MoveCategory::SuperL1 => 5,
        MoveCategory::OverclockSpecial => 4,
        MoveCategory::Special | MoveCategory::Throw => 3,
        MoveCategory::CommandNormal => 2,
        MoveCategory::Normal | MoveCategory::UniversalMacro => 1,
    }
}

/// Resolve the highest-priority valid cancel target from `cur_mv`'s active cancel windows.
///
/// Checking cancel targets directly enables multi-stage rekka chains (e.g. NULL-0's
/// 3-stage Vector Rekka where stages 1, 2-low, and 3 share `236_P` and stage 2-overhead
/// branches on `236_K`) without modifying the frozen schema.
#[allow(clippy::too_many_arguments)]
pub fn resolve_cancel_target(
    moveset: &FighterMoveset,
    cur_mv: &MoveDef,
    action_frame: u32,
    hit_state: u8,
    history: &[u8; DIR_HISTORY_LEN],
    cursor: u8,
    held_buttons: u16,
    fresh_buttons: u16,
    grounded: bool,
    in_meltdown: bool,
    override_millistocks: u16,
    can_air_special: bool,
) -> Option<u8> {
    if (fresh_buttons & ATTACK_BUTTONS_MASK) == 0 {
        return None;
    }

    let mut best_idx: Option<u8> = None;
    let mut best_prio: u8 = 0;

    let mut i = 0;
    while i < cur_mv.cancel_count as usize && i < MAX_CANCEL_WINDOWS {
        let cw = &cur_mv.cancel_windows[i];
        if action_frame >= cw.start_frame as u32 && action_frame <= cw.end_frame as u32 {
            let state_ok = match hit_state {
                1 => cw.on_hit,
                2 => cw.on_block,
                _ => cw.on_whiff,
            };
            if state_ok {
                let mut t = 0;
                while t < cw.target_count as usize && t < MAX_CANCEL_TARGETS {
                    let target_idx = cw.target_move_indices[t];
                    if let Some(target_mv) = moveset.get_move(target_idx) {
                        let resource_ok = target_mv.override_cost_millistocks
                            <= override_millistocks
                            && (target_mv.overclock_cost_millicells == 0 || !in_meltdown);
                        if resource_ok
                            && motion_matches_input(
                                target_mv.input_motion,
                                history,
                                cursor,
                                held_buttons,
                                fresh_buttons,
                                grounded,
                                in_meltdown,
                                can_air_special,
                            )
                        {
                            let prio = cancel_target_priority(target_mv);
                            if best_idx.is_none() || prio > best_prio {
                                best_idx = Some(target_idx);
                                best_prio = prio;
                            }
                        }
                    }
                    t += 1;
                }
            }
        }
        i += 1;
    }

    best_idx
}

/// Returns `true` if `move_category` is a Override Super.
#[inline]
pub const fn is_super_category(cat: MoveCategory) -> bool {
    matches!(
        cat,
        MoveCategory::SuperL1 | MoveCategory::SuperL2 | MoveCategory::SuperL3
    )
}
