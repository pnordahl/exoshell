#!/usr/bin/env python3
"""
EXOSHELL — Clinical-Industrial Audio Pack & Adaptive Stems Generator (WS5 / Track B)

Pure Python stdlib DSP synthesizer (`math`, `struct`, `wave`, `json`) generating
deterministic 44.1 kHz 16-bit stereo WAV assets with zero external dependencies:

1. 100% of active `SfxCueId` variants (23 cues matching `contracts/exoshell-contracts`):
   - Light / Medium / Heavy impacts: tight sub-bass punch (45–80 Hz sine/triangle drop)
     + crisp ceramic/polymer clack (1.2–2.8 kHz bandpass transient, 15–40 ms)
     + metallic resonance scaled by severity.
   - Block / Kinetic Guard: dry pneumatic lock thud + muted composite clack.
   - Perfect Deflect: razor-clean dual-tone digital telemetry chirp (880 Hz -> 1760 Hz, 60 ms)
     with harmonic confirmation tail.
   - Overclock / EX & Thermal Lock: pressurized white-noise bandpass coolant hiss
     (2–6 kHz sweep) + 3-pulse clinical warning ping on Thermal Lock entry.
   - Override Supers (L1/L2/L3): low sub-drop riser + crisp digital shutter freeze.
   - Whooshes, Counter-Hit, Throws, Footsteps, Round Announce stinger.

2. 128 BPM sparse dark-techno / IDM / industrial adaptive loop split into 4 phase-locked
   4-bar seamless stereo WAV stems (`7.500 s` exact duration at 128 BPM):
   - `ambient_rain_turbine.wav`: steady filtered rooftop downpour + low turbine hum.
   - `neutral_pulse.wav`: tight sub-kick + sparse metallic hi-hat / industrial tick.
   - `overclock_tension.wav`: tension synth arpeggio + driving 16th percussive pulse
     (fades in when either fighter <= 3 Thermal Cells).
   - `thermal_lock_alarm.wav`: subtle filtered glitch pulse + clinical harmonic bed
     (fades in during Thermal Lock / Meltdown).

Usage:
  python3 client/audio/gen_sfx.py
  python3 client/audio/gen_sfx.py --verify
"""

from __future__ import annotations

import argparse
import json
import math
import struct
import sys
import wave
from pathlib import Path

SAMPLE_RATE = 44100
TWO_PI = 2.0 * math.pi

AUDIO_DIR = Path(__file__).resolve().parent
SFX_DIR = AUDIO_DIR / "sfx"
MUSIC_DIR = AUDIO_DIR / "music"
MANIFEST_L2_PATH = AUDIO_DIR / "manifests" / "audio_manifest_l2.json"

# Exact 1:1 mapping of all 23 active SfxCueId variants (ids 1..=23; 0 is None).
SFX_CUE_REGISTRY: list[tuple[int, str, str, str, str]] = [
    (1, "WhooshLight", "Combat", "sfx.combat.whoosh_light", "whoosh_light.wav"),
    (2, "WhooshMedium", "Combat", "sfx.combat.whoosh_medium", "whoosh_medium.wav"),
    (3, "WhooshHeavy", "Combat", "sfx.combat.whoosh_heavy", "whoosh_heavy.wav"),
    (4, "HitLight", "Combat", "sfx.combat.hit_light", "hit_light.wav"),
    (5, "HitMedium", "Combat", "sfx.combat.hit_medium", "hit_medium.wav"),
    (6, "HitHeavy", "Combat", "sfx.combat.hit_heavy", "hit_heavy.wav"),
    (7, "CounterHit", "System", "sfx.system.counter_hit", "counter_hit.wav"),
    (8, "BlockLight", "Combat", "sfx.combat.block_light", "block_light.wav"),
    (9, "BlockHeavy", "Combat", "sfx.combat.block_heavy", "block_heavy.wav"),
    (10, "ThrowConnect", "Combat", "sfx.combat.throw_connect", "throw_connect.wav"),
    (11, "ThrowTech", "System", "sfx.system.throw_tech", "throw_tech.wav"),
    (12, "KineticGuardHum", "System", "sfx.system.kinetic_guard_hum", "kinetic_guard_hum.wav"),
    (13, "PerfectDeflectClang", "System", "sfx.system.perfect_deflect_clang", "perfect_deflect_clang.wav"),
    (14, "SurgeDashBurst", "Combat", "sfx.combat.surge_dash_burst", "surge_dash_burst.wav"),
    (15, "BreachImpactCharge", "System", "sfx.system.breach_impact_charge", "breach_impact_charge.wav"),
    (16, "BreachImpactConnect", "System", "sfx.system.breach_impact_connect", "breach_impact_connect.wav"),
    (17, "MeltdownAlarm", "System", "sfx.system.meltdown_alarm", "meltdown_alarm.wav"),
    (18, "MeltdownSteamLoop", "Ambience", "sfx.ambience.meltdown_steam_loop", "meltdown_steam_loop.wav"),
    (19, "SuperActivateL1", "System", "sfx.system.super_l1", "super_activate_l1.wav"),
    (20, "SuperActivateL2", "System", "sfx.system.super_l2", "super_activate_l2.wav"),
    (21, "SuperActivateL3", "System", "sfx.system.super_l3", "super_activate_l3.wav"),
    (22, "FootstepMetal", "Combat", "sfx.foley.footstep_metal", "footstep_metal.wav"),
    (23, "RoundAnnounce", "Voice", "sfx.voice.round_announce", "round_announce.wav"),
]

ADAPTIVE_STEM_NAMES: tuple[str, ...] = (
    "ambient_rain_turbine",
    "neutral_pulse",
    "overclock_tension",
    "thermal_lock_alarm",
)


class DeterministicRng:
    """Deterministic xorshift32 PRNG for bit-reproducible noise synthesis."""

    def __init__(self, seed: int) -> None:
        self.state = seed & 0xFFFFFFFF
        if self.state == 0:
            self.state = 0x9E3779B9

    def next_float(self) -> float:
        x = self.state
        x ^= (x << 13) & 0xFFFFFFFF
        x ^= (x >> 17) & 0xFFFFFFFF
        x ^= (x << 5) & 0xFFFFFFFF
        self.state = x
        return ((x >> 8) / float(1 << 24)) * 2.0 - 1.0


class StateVariableFilter:
    """Chamberlin 2-pole state-variable filter (LP / BP / HP) with safe clamping."""

    def __init__(self) -> None:
        self.low = 0.0
        self.band = 0.0

    def step(self, x: float, cutoff_hz: float, q: float = 1.4, mode: str = "bp") -> float:
        f = min(0.82, 2.0 * math.sin(math.pi * min(cutoff_hz, SAMPLE_RATE * 0.42) / SAMPLE_RATE))
        damp = max(0.08, min(1.8, 1.0 / max(q, 0.5)))
        high = x - self.low - damp * self.band
        self.band = max(-4.0, min(4.0, self.band + f * high))
        self.low = max(-4.0, min(4.0, self.low + f * self.band))
        if mode == "lp":
            return self.low
        if mode == "hp":
            return high
        return self.band


def triangle_wave(phase: float) -> float:
    p = phase % 1.0
    return 1.0 - 4.0 * abs(p - 0.5)


def soft_clip(x: float, drive: float = 1.0) -> float:
    return math.tanh(x * drive)


def normalize_stereo(left: list[float], right: list[float], target_peak: float = 0.88) -> tuple[list[float], list[float]]:
    peak = 0.0
    for l_val, r_val in zip(left, right):
        a = abs(l_val)
        b = abs(r_val)
        if a > peak:
            peak = a
        if b > peak:
            peak = b
    if peak < 1e-6:
        return left, right
    scale = target_peak / peak
    return [max(-1.0, min(1.0, v * scale)) for v in left], [max(-1.0, min(1.0, v * scale)) for v in right]


def write_wav_stereo(path: Path, left: list[float], right: list[float]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    n = min(len(left), len(right))
    pcm = bytearray(n * 4)
    for i in range(n):
        li = int(max(-32767, min(32767, round(left[i] * 32767.0))))
        ri = int(max(-32767, min(32767, round(right[i] * 32767.0))))
        struct.pack_into("<hh", pcm, i * 4, li, ri)
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(bytes(pcm))


def _make_impact(
    seed: int,
    duration_s: float,
    sub_start_hz: float,
    sub_end_hz: float,
    clack_hz: float,
    clack_ms: float,
    metal_hz: float,
    metal_gain: float,
    use_triangle_sub: bool = False,
) -> tuple[list[float], list[float]]:
    n = int(duration_s * SAMPLE_RATE)
    rng_l = DeterministicRng(seed)
    rng_r = DeterministicRng(seed ^ 0x5A3C91E7)
    bp_l = StateVariableFilter()
    bp_r = StateVariableFilter()
    clack_s = clack_ms / 1000.0
    sub_phase = 0.0
    m1_phase = 0.0
    m2_phase = 0.0
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n

    for i in range(n):
        t = i / SAMPLE_RATE
        prog = t / duration_s
        # Tight sub-bass punch (45-80 Hz sine/triangle drop)
        sub_f = sub_end_hz + (sub_start_hz - sub_end_hz) * math.exp(-t * 28.0)
        sub_phase += sub_f / SAMPLE_RATE
        sub_env = min(1.0, t / 0.0025) * math.exp(-t * (12.0 / duration_s * 0.22 + 9.0))
        sub_raw = triangle_wave(sub_phase) if use_triangle_sub else math.sin(TWO_PI * sub_phase)
        sub = sub_raw * sub_env * 0.92

        # Crisp ceramic/polymer clack (1.2-2.8 kHz bandpass transient, 15-40 ms)
        clack_env = min(1.0, t / 0.0012) * math.exp(-t / max(0.004, clack_s * 0.36))
        clack_f = clack_hz * (1.0 - 0.18 * min(1.0, t / clack_s))
        clack_l = bp_l.step(rng_l.next_float(), clack_f, q=2.6, mode="bp") * clack_env * 1.15
        clack_r = bp_r.step(rng_r.next_float(), clack_f * 1.03, q=2.6, mode="bp") * clack_env * 1.15

        # Metallic alloy resonance scaled by severity
        m1_phase += metal_hz / SAMPLE_RATE
        m2_phase += (metal_hz * 1.618) / SAMPLE_RATE
        metal_env = math.exp(-t * (16.0 - min(8.0, metal_gain * 10.0)))
        metal = (math.sin(TWO_PI * m1_phase) + 0.55 * math.sin(TWO_PI * m2_phase)) * metal_env * metal_gain

        tail_fade = 1.0 if prog < 0.85 else (1.0 - prog) / 0.15
        left[i] = soft_clip((sub + clack_l + metal) * tail_fade, 1.35)
        right[i] = soft_clip((sub + clack_r + metal * 0.96) * tail_fade, 1.35)

    return normalize_stereo(left, right, 0.90)


def _make_whoosh(seed: int, duration_s: float, f_hi: float, f_lo: float) -> tuple[list[float], list[float]]:
    n = int(duration_s * SAMPLE_RATE)
    rng_l = DeterministicRng(seed)
    rng_r = DeterministicRng(seed + 97)
    svf_l = StateVariableFilter()
    svf_r = StateVariableFilter()
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        u = t / duration_s
        env = math.sin(math.pi * u) ** 1.4
        fc = f_hi * ((f_lo / f_hi) ** u)
        # Subtle servo air whistle + filtered pneumatic whoosh
        whistle = math.sin(TWO_PI * (fc * 0.45) * t) * 0.10 * env
        left[i] = svf_l.step(rng_l.next_float(), fc, q=2.1, mode="bp") * env + whistle
        right[i] = svf_r.step(rng_r.next_float(), fc * 1.04, q=2.1, mode="bp") * env + whistle
    return normalize_stereo(left, right, 0.72)


def _make_block(seed: int, heavy: bool) -> tuple[list[float], list[float]]:
    """Dry pneumatic lock thud + muted composite ceramic clack."""
    duration_s = 0.19 if heavy else 0.115
    n = int(duration_s * SAMPLE_RATE)
    rng = DeterministicRng(seed)
    svf_clack = StateVariableFilter()
    svf_air = StateVariableFilter()
    phase = 0.0
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        # Dry pneumatic lock thud (low damped piston lock)
        f_thud = (110.0 if heavy else 145.0) * math.exp(-t * 24.0) + (48.0 if heavy else 68.0)
        phase += f_thud / SAMPLE_RATE
        thud = triangle_wave(phase) * math.exp(-t * (18.0 if heavy else 26.0)) * 0.85
        # Muted composite clack
        noise = rng.next_float()
        clack = svf_clack.step(noise, 1350.0 if heavy else 1750.0, q=3.2, mode="bp") * math.exp(-t * 65.0) * 1.2
        # Short pneumatic pressure release hiss
        air = svf_air.step(noise, 3400.0, q=1.5, mode="hp") * math.exp(-t * 38.0) * (0.28 if heavy else 0.18)
        fade = 1.0 if t < duration_s * 0.82 else max(0.0, (duration_s - t) / (duration_s * 0.18))
        s = soft_clip((thud + clack + air) * fade, 1.25)
        left[i] = s
        right[i] = s * 0.98 + clack * 0.08 * fade
    return normalize_stereo(left, right, 0.84 if heavy else 0.76)


def _make_perfect_deflect() -> tuple[list[float], list[float]]:
    """Razor-clean dual-tone digital telemetry chirp (880 Hz -> 1760 Hz, 60 ms) + crystalline ping."""
    duration_s = 0.34
    n = int(duration_s * SAMPLE_RATE)
    p_chirp = 0.0
    p_sub = 0.0
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        # Primary 60 ms razor-clean dual-tone step/chirp: 880 Hz (0..26ms) -> 1760 Hz (26..60ms)
        if t < 0.026:
            f = 880.0
            env = min(1.0, t / 0.0015)
        elif t < 0.060:
            u = (t - 0.026) / 0.034
            f = 1760.0 if u > 0.15 else 880.0 + (1760.0 - 880.0) * (u / 0.15)
            env = 1.0
        else:
            f = 1760.0
            env = math.exp(-(t - 0.060) * 13.0)
        p_chirp += f / SAMPLE_RATE
        p_sub += (f * 0.5) / SAMPLE_RATE

        # Clean digital telemetry chime + subtle harmonic confirmation
        tone = (
            math.sin(TWO_PI * p_chirp) * 0.75
            + math.sin(TWO_PI * (p_chirp * 2.0)) * 0.22 * math.exp(-t * 16.0)
            + math.sin(TWO_PI * p_sub) * 0.18 * math.exp(-t * 12.0)
        ) * env

        # Slight stereo shimmer on the confirmation tail
        shimmer = math.sin(TWO_PI * 2640.0 * t) * math.exp(-max(0.0, t - 0.045) * 18.0) * (0.16 if t >= 0.045 else 0.0)
        fade = 1.0 if t < 0.30 else max(0.0, (duration_s - t) / 0.04)
        left[i] = (tone + shimmer) * fade
        right[i] = (tone - shimmer * 0.65) * fade
    return normalize_stereo(left, right, 0.92)


def _make_coolant_hiss(seed: int, duration_s: float, looping: bool) -> tuple[list[float], list[float]]:
    """Pressurized white-noise bandpass coolant hiss (2-6 kHz sweep)."""
    n = int(duration_s * SAMPLE_RATE)
    rng_l = DeterministicRng(seed)
    rng_r = DeterministicRng(seed ^ 0x13572468)
    bp_l = StateVariableFilter()
    bp_r = StateVariableFilter()
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        u = t / duration_s
        if looping:
            # Smooth periodic 2-6 kHz sweep for seamless loop
            fc = 3800.0 + 1800.0 * math.sin(TWO_PI * u)
            env = 1.0
        else:
            # High-pressure burst sweeping 6 kHz -> 2 kHz
            fc = 6000.0 - 4000.0 * (u ** 0.75)
            env = min(1.0, t / 0.008) * math.exp(-t * 5.2)
        hl = bp_l.step(rng_l.next_float(), fc, q=1.8, mode="bp")
        hr = bp_r.step(rng_r.next_float(), fc * 1.05, q=1.8, mode="bp")
        left[i] = hl * env
        right[i] = hr * env
    if looping:
        # Crossfade edges over 20 ms for click-free looping
        xf = int(0.02 * SAMPLE_RATE)
        for i in range(xf):
            w = i / float(xf)
            left[i] = left[i] * w + left[n - xf + i] * (1.0 - w)
            right[i] = right[i] * w + right[n - xf + i] * (1.0 - w)
    return normalize_stereo(left, right, 0.78 if not looping else 0.62)


def _make_meltdown_alarm() -> tuple[list[float], list[float]]:
    """3-pulse clinical warning ping + pressurized coolant vent on Thermal Lock entry."""
    duration_s = 0.56
    n = int(duration_s * SAMPLE_RATE)
    rng = DeterministicRng(0xCAFE1717)
    bp = StateVariableFilter()
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    pulse_times = (0.01, 0.16, 0.31)
    for i in range(n):
        t = i / SAMPLE_RATE
        ping = 0.0
        for pt in pulse_times:
            dt = t - pt
            if 0.0 <= dt < 0.11:
                env = min(1.0, dt / 0.003) * math.exp(-dt * 26.0)
                ping += (
                    math.sin(TWO_PI * 1320.0 * dt) * 0.72
                    + math.sin(TWO_PI * 1980.0 * dt) * 0.28
                ) * env
        # Pressurized coolant hiss sweep (2-6 kHz) underneath the 3-pulse warning
        fc = 2200.0 + 3600.0 * (1.0 - t / duration_s)
        hiss = bp.step(rng.next_float(), fc, q=2.0, mode="bp") * min(1.0, t / 0.02) * math.exp(-t * 2.8) * 0.42
        fade = 1.0 if t < 0.51 else max(0.0, (duration_s - t) / 0.05)
        left[i] = (ping + hiss) * fade
        right[i] = (ping * 0.97 + hiss * 1.03) * fade
    return normalize_stereo(left, right, 0.88)


def _make_super_activate(level: int) -> tuple[list[float], list[float]]:
    """Override Super: low sub-drop riser + crisp digital shutter freeze during super-flash."""
    duration_s = {1: 0.48, 2: 0.60, 3: 0.78}[level]
    n = int(duration_s * SAMPLE_RATE)
    rng = DeterministicRng(0x507E0000 + level * 131)
    svf = StateVariableFilter()
    sub_phase = 0.0
    rise_phase = 0.0
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    shutter_t = 0.11 if level == 1 else (0.14 if level == 2 else 0.18)

    for i in range(n):
        t = i / SAMPLE_RATE
        u = t / duration_s
        # Deep sub-drop (95 Hz -> 36 Hz)
        sub_f = 36.0 + (60.0 + level * 10.0) * math.exp(-t * 7.5)
        sub_phase += sub_f / SAMPLE_RATE
        sub = math.sin(TWO_PI * sub_phase) * min(1.0, t / 0.008) * math.exp(-t * (2.6 - level * 0.3)) * 0.85

        # Clinical high-tension riser leading into shutter freeze
        rise_f = (180.0 + level * 40.0) * (1.0 + 2.8 * (u ** 1.6))
        rise_phase += rise_f / SAMPLE_RATE
        rise_env = math.sin(math.pi * min(1.0, u / 0.75)) * (0.35 + level * 0.08)
        riser = triangle_wave(rise_phase) * rise_env

        # Crisp digital shutter freeze click + frozen glass harmonic burst
        shutter = 0.0
        dt = t - shutter_t
        if 0.0 <= dt < 0.09:
            s_env = min(1.0, dt / 0.001) * math.exp(-dt * 55.0)
            shutter = (
                svf.step(rng.next_float(), 3600.0 + level * 600.0, q=3.0, mode="bp") * 1.4
                + math.sin(TWO_PI * (1760.0 * (1.0 + 0.25 * level)) * dt) * 0.55
            ) * s_env

        fade = 1.0 if t < duration_s - 0.05 else max(0.0, (duration_s - t) / 0.05)
        s_l = soft_clip((sub + riser + shutter) * fade, 1.35)
        s_r = soft_clip((sub + riser * 0.95 + shutter * 1.05) * fade, 1.35)
        left[i] = s_l
        right[i] = s_r
    return normalize_stereo(left, right, 0.92)


def _make_kinetic_guard_hum() -> tuple[list[float], list[float]]:
    """Looping low clinical pneumatic/magnetic guard hum."""
    duration_s = 0.50
    n = int(duration_s * SAMPLE_RATE)
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        # Exact integer cycles in 0.5s for seamless loop (120 Hz, 240 Hz, 360 Hz, 4 Hz LFO)
        lfo = 0.85 + 0.15 * math.sin(TWO_PI * 4.0 * t)
        s = (
            math.sin(TWO_PI * 120.0 * t) * 0.55
            + triangle_wave(240.0 * t) * 0.25
            + math.sin(TWO_PI * 360.0 * t) * 0.12
        ) * lfo
        left[i] = s
        right[i] = s * 0.96 + math.sin(TWO_PI * 242.0 * t) * 0.05
    return normalize_stereo(left, right, 0.68)


def _make_counter_hit() -> tuple[list[float], list[float]]:
    """Razor counter-hit: deep sub slam + metallic telemetry ring."""
    left, right = _make_impact(0xC007E7, 0.30, 82.0, 44.0, 2650.0, 32.0, 920.0, 0.42, use_triangle_sub=True)
    # Layer crisp dual telemetry snap at onset
    for i in range(min(len(left), int(0.09 * SAMPLE_RATE))):
        t = i / SAMPLE_RATE
        snap = math.sin(TWO_PI * 1480.0 * t) * math.exp(-t * 36.0) * 0.35
        left[i] = max(-1.0, min(1.0, left[i] + snap))
        right[i] = max(-1.0, min(1.0, right[i] + snap * 0.92))
    return normalize_stereo(left, right, 0.92)


def _make_throw_cue(is_tech: bool) -> tuple[list[float], list[float]]:
    if not is_tech:
        return _make_impact(0x7400C0, 0.21, 76.0, 46.0, 1450.0, 28.0, 380.0, 0.28, use_triangle_sub=True)
    # Throw tech: sharp synthetic lock release chirp + composite clack
    duration_s = 0.18
    n = int(duration_s * SAMPLE_RATE)
    rng = DeterministicRng(0x74007EC)
    bp = StateVariableFilter()
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        f = 980.0 if t < 0.035 else 660.0
        tone = math.sin(TWO_PI * f * t) * math.exp(-t * 22.0) * 0.65
        clack = bp.step(rng.next_float(), 2200.0, q=2.8, mode="bp") * math.exp(-t * 55.0) * 0.95
        left[i] = tone + clack
        right[i] = tone * 0.95 + clack * 1.05
    return normalize_stereo(left, right, 0.85)


def _make_breach_charge() -> tuple[list[float], list[float]]:
    duration_s = 0.36
    n = int(duration_s * SAMPLE_RATE)
    phase = 0.0
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        u = t / duration_s
        f = 140.0 + 520.0 * (u ** 1.7)
        phase += f / SAMPLE_RATE
        env = min(1.0, t / 0.015) * (1.0 - 0.35 * max(0.0, (u - 0.85) / 0.15))
        s = (triangle_wave(phase) * 0.65 + math.sin(TWO_PI * phase * 2.0) * 0.30) * env
        left[i] = soft_clip(s, 1.3)
        right[i] = soft_clip(s * 0.98, 1.3)
    return normalize_stereo(left, right, 0.84)


def _make_footstep_metal() -> tuple[list[float], list[float]]:
    """Wet steel mesh grating tactical boot step."""
    return _make_impact(0xF00757E, 0.075, 115.0, 58.0, 2100.0, 14.0, 620.0, 0.22, use_triangle_sub=False)


def _make_round_announce() -> tuple[list[float], list[float]]:
    """Clinical Swiss-grid telemetry broadcast triad for round start/end."""
    duration_s = 0.52
    n = int(duration_s * SAMPLE_RATE)
    left: list[float] = [0.0] * n
    right: list[float] = [0.0] * n
    notes = [(0.0, 0.12, 440.0), (0.12, 0.26, 659.25), (0.26, 0.50, 880.0)]
    for i in range(n):
        t = i / SAMPLE_RATE
        s = 0.0
        for t0, t1, f in notes:
            if t0 <= t < t1:
                dt = t - t0
                dur = t1 - t0
                env = min(1.0, dt / 0.008) * math.exp(-dt * (5.5 / dur * 0.45))
                s += (math.sin(TWO_PI * f * dt) * 0.72 + triangle_wave(f * 0.5 * dt) * 0.28) * env
        fade = 1.0 if t < 0.47 else max(0.0, (duration_s - t) / 0.05)
        left[i] = s * fade
        right[i] = s * fade
    return normalize_stereo(left, right, 0.86)


def synthesize_sfx_cue(cue_name: str) -> tuple[list[float], list[float]]:
    if cue_name == "WhooshLight":
        return _make_whoosh(0x1001, 0.09, 2400.0, 720.0)
    if cue_name == "WhooshMedium":
        return _make_whoosh(0x1002, 0.13, 1850.0, 480.0)
    if cue_name == "WhooshHeavy":
        return _make_whoosh(0x1003, 0.19, 1300.0, 260.0)
    if cue_name == "HitLight":
        # Tight 58-78 Hz sub punch + crisp 2.4 kHz ceramic clack (18 ms) + light metallic ping
        return _make_impact(0x2001, 0.11, 78.0, 52.0, 2400.0, 18.0, 1450.0, 0.16, use_triangle_sub=False)
    if cue_name == "HitMedium":
        # Deeper 50-72 Hz triangle sub punch + 1.85 kHz composite clack (26 ms) + mid metallic ring
        return _make_impact(0x2002, 0.165, 72.0, 48.0, 1850.0, 26.0, 980.0, 0.28, use_triangle_sub=True)
    if cue_name == "HitHeavy":
        # Heavy 45-68 Hz sub drop + 1.35 kHz polymer/ceramic crack (38 ms) + strong titanium resonance
        return _make_impact(0x2003, 0.25, 68.0, 45.0, 1350.0, 38.0, 640.0, 0.44, use_triangle_sub=True)
    if cue_name == "CounterHit":
        return _make_counter_hit()
    if cue_name == "BlockLight":
        return _make_block(0x3001, heavy=False)
    if cue_name == "BlockHeavy":
        return _make_block(0x3002, heavy=True)
    if cue_name == "ThrowConnect":
        return _make_throw_cue(is_tech=False)
    if cue_name == "ThrowTech":
        return _make_throw_cue(is_tech=True)
    if cue_name == "KineticGuardHum":
        return _make_kinetic_guard_hum()
    if cue_name == "PerfectDeflectClang":
        return _make_perfect_deflect()
    if cue_name == "SurgeDashBurst":
        # Overclock EX pressurized coolant hiss (2-6 kHz sweep) + pneumatic impulse
        return _make_coolant_hiss(0x4001, 0.22, looping=False)
    if cue_name == "BreachImpactCharge":
        return _make_breach_charge()
    if cue_name == "BreachImpactConnect":
        return _make_impact(0x4003, 0.36, 75.0, 42.0, 1600.0, 40.0, 520.0, 0.55, use_triangle_sub=True)
    if cue_name == "MeltdownAlarm":
        return _make_meltdown_alarm()
    if cue_name == "MeltdownSteamLoop":
        return _make_coolant_hiss(0x4005, 0.65, looping=True)
    if cue_name == "SuperActivateL1":
        return _make_super_activate(1)
    if cue_name == "SuperActivateL2":
        return _make_super_activate(2)
    if cue_name == "SuperActivateL3":
        return _make_super_activate(3)
    if cue_name == "FootstepMetal":
        return _make_footstep_metal()
    if cue_name == "RoundAnnounce":
        return _make_round_announce()
    raise ValueError(f"Unknown SfxCueId variant: {cue_name}")


def generate_adaptive_music_stems() -> dict[str, Path]:
    """Generate 4 phase-locked 128 BPM 4-bar (7.500 s) sparse dark-techno/IDM stems."""
    bpm = 128.0
    beat_s = 60.0 / bpm          # 0.46875 s
    bar_s = beat_s * 4.0         # 1.875 s
    loop_s = bar_s * 4.0         # 7.500 s exact
    n = int(round(loop_s * SAMPLE_RATE))  # 330750 samples exact
    step16_s = beat_s / 4.0      # 0.1171875 s

    paths: dict[str, Path] = {}

    # 1. ambient_rain_turbine: steady rain bed + low sub-deck turbine drone (always on)
    rng_l = DeterministicRng(0xA101)
    rng_r = DeterministicRng(0xA102)
    hp_l, hp_r = StateVariableFilter(), StateVariableFilter()
    lp_l, lp_r = StateVariableFilter(), StateVariableFilter()
    l1, r1 = [0.0] * n, [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        # Exact periodic turbine hum (56 Hz + 112 Hz, integer cycles over 7.5 s -> 420 / 840 cycles)
        turb = math.sin(TWO_PI * 56.0 * t) * 0.24 + math.sin(TWO_PI * 112.0 * t) * 0.10
        rain_l = lp_l.step(hp_l.step(rng_l.next_float(), 1200.0, q=0.9, mode="hp"), 6400.0, q=0.8, mode="lp") * 0.34
        rain_r = lp_r.step(hp_r.step(rng_r.next_float(), 1250.0, q=0.9, mode="hp"), 6600.0, q=0.8, mode="lp") * 0.34
        l1[i] = turb + rain_l
        r1[i] = turb + rain_r
    xf = int(0.03 * SAMPLE_RATE)
    for i in range(xf):
        w = i / float(xf)
        l1[i] = l1[i] * w + l1[n - xf + i] * (1.0 - w)
        r1[i] = r1[i] * w + r1[n - xf + i] * (1.0 - w)
    l1, r1 = normalize_stereo(l1, r1, 0.58)
    p1 = MUSIC_DIR / "ambient_rain_turbine.wav"
    write_wav_stereo(p1, l1, r1)
    paths["ambient_rain_turbine"] = p1

    # 2. neutral_pulse: 128 BPM sparse dark-techno sub-kick + crisp metallic hi-hat
    rng_hat = DeterministicRng(0xB202)
    hp_hat = StateVariableFilter()
    l2, r2 = [0.0] * n, [0.0] * n
    kick_phase = 0.0
    for i in range(n):
        t = i / SAMPLE_RATE
        beat_pos = (t % beat_s)
        step_idx = int(t / step16_s) % 16
        step_pos = t % step16_s

        # Sparse industrial sub-kick on every quarter note
        if beat_pos < 0.0001:
            kick_phase = 0.0
        kf = 48.0 + 78.0 * math.exp(-beat_pos * 34.0)
        kick_phase += kf / SAMPLE_RATE
        kick = math.sin(TWO_PI * kick_phase) * min(1.0, beat_pos / 0.002) * math.exp(-beat_pos * 10.5) * 0.82

        # Crisp IDM off-beat hi-hat on 16th steps 2, 6, 10, 14 + ghost tick on 15
        hat = 0.0
        if step_idx in (2, 6, 10, 14, 15):
            amp = 0.34 if step_idx != 15 else 0.18
            hat = hp_hat.step(rng_hat.next_float(), 7800.0, q=1.6, mode="hp") * math.exp(-step_pos * 75.0) * amp

        l2[i] = soft_clip(kick + hat * 0.9, 1.15)
        r2[i] = soft_clip(kick + hat * 1.05, 1.15)
    l2, r2 = normalize_stereo(l2, r2, 0.76)
    p2 = MUSIC_DIR / "neutral_pulse.wav"
    write_wav_stereo(p2, l2, r2)
    paths["neutral_pulse"] = p2

    # 3. overclock_tension: fades in when either fighter <= 3 Thermal Cells
    rng_p = DeterministicRng(0xC303)
    bp_p = StateVariableFilter()
    l3, r3 = [0.0] * n, [0.0] * n
    arp_hz = (110.0, 130.81, 146.83, 164.81, 110.0, 196.0, 164.81, 146.83)
    arp_phase = 0.0
    for i in range(n):
        t = i / SAMPLE_RATE
        step_idx = int(t / step16_s)
        step_pos = t % step16_s
        note_f = arp_hz[step_idx % len(arp_hz)]
        arp_phase += note_f / SAMPLE_RATE
        arp_env = min(1.0, step_pos / 0.004) * math.exp(-step_pos * 18.0)
        arp = (triangle_wave(arp_phase) * 0.65 + math.sin(TWO_PI * arp_phase * 2.0) * 0.25) * arp_env
        # Industrial 16th metallic rim click on syncopated steps
        rim = 0.0
        if (step_idx % 8) in (3, 5, 7):
            rim = bp_p.step(rng_p.next_float(), 2600.0, q=3.5, mode="bp") * math.exp(-step_pos * 60.0) * 0.55
        l3[i] = soft_clip(arp + rim * 0.85, 1.25)
        r3[i] = soft_clip(arp * 0.95 + rim * 1.10, 1.25)
    l3, r3 = normalize_stereo(l3, r3, 0.72)
    p3 = MUSIC_DIR / "overclock_tension.wav"
    write_wav_stereo(p3, l3, r3)
    paths["overclock_tension"] = p3

    # 4. thermal_lock_alarm: subtle filtered glitch pulse during Thermal Lock
    rng_g = DeterministicRng(0xD404)
    bp_g = StateVariableFilter()
    l4, r4 = [0.0] * n, [0.0] * n
    for i in range(n):
        t = i / SAMPLE_RATE
        step_idx = int(t / step16_s) % 16
        step_pos = t % step16_s
        # Rhythmic clinical filtered glitch pulse on beats 1 & 3 + high telemetry double-blip
        glitch = 0.0
        if step_idx in (0, 4, 8, 11, 14):
            gate = math.exp(-step_pos * 42.0)
            fc = 1400.0 + 1800.0 * ((step_idx % 4) / 3.0)
            glitch = bp_g.step(rng_g.next_float(), fc, q=3.2, mode="bp") * gate * 0.55
        ping = 0.0
        if step_idx in (0, 8):
            ping = math.sin(TWO_PI * 1320.0 * step_pos) * math.exp(-step_pos * 34.0) * 0.32
        l4[i] = soft_clip(glitch + ping, 1.1)
        r4[i] = soft_clip(glitch * 1.06 + ping * 0.94, 1.1)
    l4, r4 = normalize_stereo(l4, r4, 0.66)
    p4 = MUSIC_DIR / "thermal_lock_alarm.wav"
    write_wav_stereo(p4, l4, r4)
    paths["thermal_lock_alarm"] = p4

    return paths


def write_l2_manifest() -> None:
    cues: dict[str, dict[str, str]] = {}
    for _cid, _name, bus, key, filename in SFX_CUE_REGISTRY:
        cues[key] = {
            "bus": bus,
            "asset_uri": f"res://audio/sfx/{filename}",
            "fallback": "procedural_pcm",
        }
    stems: dict[str, dict[str, object]] = {
        "ambient_rain_turbine": {
            "bus": "Music",
            "asset_uri": "res://audio/music/ambient_rain_turbine.wav",
            "bpm": 128,
            "bars": 4,
            "always_on": True,
        },
        "neutral_pulse": {
            "bus": "Music",
            "asset_uri": "res://audio/music/neutral_pulse.wav",
            "bpm": 128,
            "bars": 4,
            "always_on": True,
        },
        "overclock_tension": {
            "bus": "Music",
            "asset_uri": "res://audio/music/overclock_tension.wav",
            "bpm": 128,
            "bars": 4,
            "trigger": "thermal_cells_lte_3",
        },
        "thermal_lock_alarm": {
            "bus": "Music",
            "asset_uri": "res://audio/music/thermal_lock_alarm.wav",
            "bpm": 128,
            "bars": 4,
            "trigger": "thermal_lock_active",
        },
    }
    doc = {
        "contract_version": 1,
        "manifest_id": "exoshell-audio-l2-clinical-industrial",
        "tier": "L2_3D_BLOCKOUT",
        "fallback_tier": "L0_GREYBOX",
        "backend_hint": "godot-native-bus",
        "bus_layout_resource": "res://audio/buses/exoshell_bus_layout.tres",
        "cues": cues,
        "adaptive_stems": stems,
    }
    MANIFEST_L2_PATH.parent.mkdir(parents=True, exist_ok=True)
    MANIFEST_L2_PATH.write_text(json.dumps(doc, indent=2) + "\n", encoding="utf-8")


def verify_audio_pack() -> int:
    errors: list[str] = []
    # Check 100% of SfxCueId active variants (1..=23)
    if len(SFX_CUE_REGISTRY) != 23:
        errors.append(f"Expected 23 active SfxCueId entries, got {len(SFX_CUE_REGISTRY)}")

    for cid, name, _bus, _key, filename in SFX_CUE_REGISTRY:
        wav_path = SFX_DIR / filename
        if not wav_path.is_file():
            errors.append(f"Missing SFX WAV for SfxCueId({cid}, {name}): {wav_path}")
            continue
        with wave.open(str(wav_path), "rb") as wf:
            if wf.getnchannels() != 2 or wf.getsampwidth() != 2 or wf.getframerate() != SAMPLE_RATE:
                errors.append(f"Invalid WAV format in {wav_path.name}")
            nframes = wf.getnframes()
            if nframes <= 0:
                errors.append(f"Empty WAV file {wav_path.name}")
                continue
            raw = wf.readframes(nframes)
            samples = struct.unpack(f"<{nframes * 2}h", raw)
            peak = max(abs(s) for s in samples)
            if peak < 200:
                errors.append(f"Near-silent WAV file {wav_path.name} (peak={peak})")

    expected_stem_frames = int(round((4.0 * 4.0 * 60.0 / 128.0) * SAMPLE_RATE))
    for stem_name in ADAPTIVE_STEM_NAMES:
        wav_path = MUSIC_DIR / f"{stem_name}.wav"
        if not wav_path.is_file():
            errors.append(f"Missing adaptive music stem: {wav_path}")
            continue
        with wave.open(str(wav_path), "rb") as wf:
            if wf.getnframes() != expected_stem_frames:
                errors.append(
                    f"Stem {stem_name} frame mismatch: {wf.getnframes()} != {expected_stem_frames}"
                )

    if not MANIFEST_L2_PATH.is_file():
        errors.append(f"Missing L2 audio manifest: {MANIFEST_L2_PATH}")
    else:
        doc = json.loads(MANIFEST_L2_PATH.read_text(encoding="utf-8"))
        if len(doc.get("cues", {})) != 23:
            errors.append(f"L2 audio manifest cues count != 23")
        if set(doc.get("adaptive_stems", {}).keys()) != set(ADAPTIVE_STEM_NAMES):
            errors.append("L2 audio manifest missing adaptive stem declarations")

    if errors:
        for e in errors:
            print(f"FAIL: {e}", file=sys.stderr)
        return 1

    print(
        f"PASS: Clinical-industrial WAV pack verified (23/23 SfxCueId WAVs + "
        f"4/4 128 BPM phase-locked adaptive stems @ {SAMPLE_RATE} Hz stereo)."
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL Clinical-Industrial Audio Pack Generator")
    parser.add_argument("--verify", action="store_true", help="Verify existing WAV pack without regenerating")
    args = parser.parse_args()

    if args.verify:
        return verify_audio_pack()

    for _cid, name, _bus, _key, filename in SFX_CUE_REGISTRY:
        left, right = synthesize_sfx_cue(name)
        write_wav_stereo(SFX_DIR / filename, left, right)

    generate_adaptive_music_stems()
    write_l2_manifest()
    return verify_audio_pack()


if __name__ == "__main__":
    raise SystemExit(main())
