//! Deterministic procedural placeholder PCM synthesizer for `L0_GREYBOX` audio (`WS5`).
//!
//! Generates industrial grimdark placeholder waveforms (whooshes, heavy mechanical hits,
//! metallic clangs, pneumatic dashes, meltdown sirens/steam, super swells) directly in memory
//! so Phase 1 greybox builds have zero missing external audio file dependencies.

use exoshell_contracts::{BASIS_POINTS_ONE, FIXED_ONE};

/// Default arena half-width in world units used to normalize Q16.16 emitter X to stereo pan.
pub const ARENA_PAN_HALF_WIDTH_UNITS: i32 = 8;

/// Minimum allowed playback pitch scale in basis points (`0.50x`).
pub const MIN_PITCH_SCALE_BPS: u16 = 5_000;

/// Maximum allowed playback pitch scale in basis points (`2.00x`).
pub const MAX_PITCH_SCALE_BPS: u16 = 20_000;

/// Pitch multiplier applied to `hitstop_sensitive` cues during active hit-stop frames (`0.92x`).
pub const HITSTOP_PITCH_SCALE_BPS: u16 = 9_200;

/// Floor volume in decibels returned when linear gain is effectively silent.
pub const SILENT_VOLUME_DB: f32 = -80.0;

/// Procedural oscillator / generator topology for L0 placeholder audio cues.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WaveformKind {
    /// Clean sinusoidal oscillator (sub-bass impact weight, smooth resonance).
    Sine,
    /// Triangle oscillator (metallic/telemetry resonance, announcer tones).
    Triangle,
    /// Sawtooth oscillator (harsh industrial buzz, meltdown sirens, super swells).
    Sawtooth,
    /// Square oscillator (sharp digital stingers, throw tech / UI clicks).
    Square,
    /// Deterministic filtered pseudo-noise (whooshes, steam vents, pneumatic bursts).
    Noise,
    /// Inharmonic FM metallic synthesis (Perfect Deflect clang, steel blocks, footsteps).
    MetallicFm,
}

impl WaveformKind {
    /// Canonical lowercase string key shared with GDScript synth profiles.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sine => "sine",
            Self::Triangle => "triangle",
            Self::Sawtooth => "sawtooth",
            Self::Square => "square",
            Self::Noise => "noise",
            Self::MetallicFm => "metallic_fm",
        }
    }
}

/// Complete procedural synthesis profile for a single [`exoshell_contracts::SfxCueId`].
///
/// All parameters are fixed integers so profiles are `const`-constructible, `Copy`,
/// and auditable without floating-point drift.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ProceduralSynthProfile {
    /// Primary oscillator / noise generator type.
    pub waveform: WaveformKind,
    /// Starting fundamental frequency in Hz.
    pub base_freq_hz: u16,
    /// Ending fundamental frequency in Hz (linear pitch sweep over cue duration).
    pub end_freq_hz: u16,
    /// Modulator frequency in Hz (`MetallicFm`) or brightness hint (`Noise`).
    pub mod_freq_hz: u16,
    /// Modulation index or noise-layer blend in basis points (`0..=10_000`).
    pub mod_depth_bps: u16,
    /// Total duration of one placeholder shot or loop buffer in milliseconds.
    pub duration_ms: u16,
    /// ADSR attack time in milliseconds.
    pub attack_ms: u16,
    /// ADSR decay time in milliseconds.
    pub decay_ms: u16,
    /// ADSR sustain amplitude in basis points (`0..=10_000`).
    pub sustain_bps: u16,
    /// ADSR release time in milliseconds.
    pub release_ms: u16,
    /// Nominal cue gain in basis points (`0..=10_000`).
    pub base_gain_bps: u16,
    /// Maximum intensity-driven pitch shift span in basis points (centered around `5_000` bps).
    pub pitch_intensity_span_bps: u16,
    /// Whether this cue is a sustained loop (`KineticGuardHum`, `MeltdownSteamLoop`).
    pub looping: bool,
}

impl ProceduralSynthProfile {
    /// Validate that profile invariants are well-formed for safe synthesis.
    #[inline]
    pub const fn is_valid(&self) -> bool {
        self.base_freq_hz > 0
            && self.end_freq_hz > 0
            && self.duration_ms > 0
            && self.base_gain_bps > 0
            && self.base_gain_bps <= BASIS_POINTS_ONE
            && self.sustain_bps <= BASIS_POINTS_ONE
            && self.mod_depth_bps <= BASIS_POINTS_ONE
            && self.pitch_intensity_span_bps <= BASIS_POINTS_ONE
    }
}

/// Resolved presentation-boundary mix parameters derived from an [`exoshell_contracts::SfxEvent`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ResolvedPlaybackParams {
    /// Input intensity clamped to `0..=10_000` basis points.
    pub clamped_intensity_bps: u16,
    /// Effective gain in basis points after combining cue base gain and event intensity.
    pub effective_gain_bps: u16,
    /// Linear gain in `[0.0, 1.0]`.
    pub gain_linear: f32,
    /// Gain in decibels (`[-80.0, 0.0]`) for Godot `AudioStreamPlayer.volume_db`.
    pub volume_db: f32,
    /// Playback pitch scale in basis points (`10_000 == 1.0x`, clamped to `5_000..=20_000`).
    pub pitch_scale_bps: u16,
    /// Linear pitch scale (`[0.5, 2.0]`) for Godot `AudioStreamPlayer.pitch_scale`.
    pub pitch_scale: f32,
    /// Stereo pan in basis points (`-10_000` = hard left, `0` = center, `+10_000` = hard right).
    pub pan_bps: i16,
    /// Normalized stereo pan in `[-1.0, 1.0]`.
    pub pan: f32,
    /// Whether hit-stop pitch tension modulation was applied.
    pub hitstop_modulated: bool,
}

/// Convert basis-point intensity, Q16.16 emitter X, and hit-stop state into safe playback parameters.
#[must_use]
pub fn resolve_playback_params(
    profile: ProceduralSynthProfile,
    hitstop_sensitive: bool,
    intensity_bps: u16,
    world_x_fixed: i32,
    hitstop_active: bool,
) -> ResolvedPlaybackParams {
    let clamped_intensity_bps = intensity_bps.min(BASIS_POINTS_ONE);
    let bps_one = u32::from(BASIS_POINTS_ONE);

    let effective_gain_bps = ((u32::from(profile.base_gain_bps) * u32::from(clamped_intensity_bps)
        + (bps_one / 2))
        / bps_one) as u16;
    let gain_linear = f32::from(effective_gain_bps) / f32::from(BASIS_POINTS_ONE);
    let volume_db = linear_gain_to_db(gain_linear);

    // Intensity shifts pitch slightly around the 5_000 bps midpoint.
    let centered_intensity = i32::from(clamped_intensity_bps) - 5_000;
    let span = i32::from(profile.pitch_intensity_span_bps);
    let delta_bps = (centered_intensity * span) / i32::from(BASIS_POINTS_ONE);
    let mut pitch_bps = (i32::from(BASIS_POINTS_ONE) + delta_bps).clamp(
        i32::from(MIN_PITCH_SCALE_BPS),
        i32::from(MAX_PITCH_SCALE_BPS),
    ) as u16;

    let hitstop_modulated = hitstop_active && hitstop_sensitive;
    if hitstop_modulated {
        let scaled = (u32::from(pitch_bps) * u32::from(HITSTOP_PITCH_SCALE_BPS)) / bps_one;
        pitch_bps = (scaled as u16).clamp(MIN_PITCH_SCALE_BPS, MAX_PITCH_SCALE_BPS);
    }
    let pitch_scale = f32::from(pitch_bps) / f32::from(BASIS_POINTS_ONE);

    let pan_bps = fixed_x_to_pan_bps(world_x_fixed);
    let pan = f32::from(pan_bps) / f32::from(BASIS_POINTS_ONE);

    ResolvedPlaybackParams {
        clamped_intensity_bps,
        effective_gain_bps,
        gain_linear,
        volume_db,
        pitch_scale_bps: pitch_bps,
        pitch_scale,
        pan_bps,
        pan,
        hitstop_modulated,
    }
}

/// Convert a linear gain (`0.0..=1.0`) into decibels clamped to `[SILENT_VOLUME_DB, 0.0]`.
#[inline]
#[must_use]
pub fn linear_gain_to_db(gain_linear: f32) -> f32 {
    if !gain_linear.is_finite() || gain_linear <= 0.0001 {
        SILENT_VOLUME_DB
    } else {
        (20.0 * gain_linear.clamp(0.0001, 1.0).log10()).clamp(SILENT_VOLUME_DB, 0.0)
    }
}

/// Convert a Q16.16 horizontal world position into stereo pan basis points (`-10_000..=10_000`).
#[inline]
#[must_use]
pub fn fixed_x_to_pan_bps(world_x_fixed: i32) -> i16 {
    let half_width_fixed = i64::from(ARENA_PAN_HALF_WIDTH_UNITS) * i64::from(FIXED_ONE);
    let scaled = (i64::from(world_x_fixed) * i64::from(BASIS_POINTS_ONE)) / half_width_fixed;
    scaled.clamp(-i64::from(BASIS_POINTS_ONE), i64::from(BASIS_POINTS_ONE)) as i16
}

/// Synthesize a deterministic mono PCM buffer (`f32` samples in `[-1.0, 1.0]`).
///
/// Uses a deterministic xorshift32 PRNG for noise components so output is bit-reproducible
/// across platforms and CI test runs.
#[must_use]
pub fn synthesize_pcm_mono(
    profile: ProceduralSynthProfile,
    params: ResolvedPlaybackParams,
    sample_rate_hz: u32,
) -> Vec<f32> {
    let rate = sample_rate_hz.clamp(8_000, 96_000);
    let total_samples =
        ((u64::from(profile.duration_ms) * u64::from(rate)) / 1_000).max(1) as usize;
    let mut buffer = Vec::with_capacity(total_samples);

    let inv_rate = 1.0 / (rate as f32);
    let start_freq = f32::from(profile.base_freq_hz) * params.pitch_scale;
    let end_freq = f32::from(profile.end_freq_hz) * params.pitch_scale;
    let mod_freq = f32::from(profile.mod_freq_hz) * params.pitch_scale;
    let mod_depth = f32::from(profile.mod_depth_bps) / f32::from(BASIS_POINTS_ONE);
    let sustain_level = f32::from(profile.sustain_bps) / f32::from(BASIS_POINTS_ONE);

    let attack_samples = ((u64::from(profile.attack_ms) * u64::from(rate)) / 1_000) as usize;
    let decay_samples = ((u64::from(profile.decay_ms) * u64::from(rate)) / 1_000) as usize;
    let release_samples =
        (((u64::from(profile.release_ms) * u64::from(rate)) / 1_000) as usize).min(total_samples);
    let release_start = total_samples.saturating_sub(release_samples);

    let mut phase: f32 = 0.0;
    let mut mod_phase: f32 = 0.0;
    let mut prng_state: u32 = 0x9E37_79B9
        ^ (u32::from(profile.base_freq_hz) << 16)
        ^ u32::from(profile.end_freq_hz)
        ^ (u32::from(profile.mod_freq_hz) << 8);
    if prng_state == 0 {
        prng_state = 0x6D2B_79F5;
    }
    let mut lp_state: f32 = 0.0;

    let tau = core::f32::consts::TAU;
    let denom = (total_samples.saturating_sub(1)).max(1) as f32;

    for i in 0..total_samples {
        let progress = (i as f32) / denom;
        let freq = start_freq + (end_freq - start_freq) * progress;
        phase = (phase + freq * inv_rate).fract();
        mod_phase = (mod_phase + mod_freq * inv_rate).fract();

        let env = evaluate_adsr(
            i,
            attack_samples,
            decay_samples,
            release_start,
            release_samples,
            sustain_level,
        );

        let raw = match profile.waveform {
            WaveformKind::Sine => (phase * tau).sin(),
            WaveformKind::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
            WaveformKind::Sawtooth => 2.0 * phase - 1.0,
            WaveformKind::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            WaveformKind::Noise => {
                let white = next_deterministic_noise(&mut prng_state);
                let alpha = (freq / (rate as f32 * 0.5)).clamp(0.02, 0.95);
                lp_state += alpha * (white - lp_state);
                lp_state * (1.0 - mod_depth) + white * mod_depth
            }
            WaveformKind::MetallicFm => {
                let modulator = (mod_phase * tau).sin() * (mod_depth * 6.0);
                let carrier = (phase * tau + modulator).sin();
                let overtone = ((phase * 2.756).fract() * tau).sin() * 0.35;
                let noise = next_deterministic_noise(&mut prng_state) * 0.12;
                (carrier + overtone + noise) * 0.72
            }
        };

        let sample = (raw * env * params.gain_linear).clamp(-1.0, 1.0);
        buffer.push(sample);
    }

    buffer
}

/// Synthesize a deterministic equal-power stereo PCM buffer (`[left, right]` pairs in `[-1.0, 1.0]`).
#[must_use]
pub fn synthesize_pcm_stereo(
    profile: ProceduralSynthProfile,
    params: ResolvedPlaybackParams,
    sample_rate_hz: u32,
) -> Vec<[f32; 2]> {
    let mono = synthesize_pcm_mono(profile, params, sample_rate_hz);
    let angle = (params.pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * core::f32::consts::PI;
    let left_gain = angle.cos();
    let right_gain = angle.sin();

    mono.into_iter()
        .map(|s| {
            [
                (s * left_gain).clamp(-1.0, 1.0),
                (s * right_gain).clamp(-1.0, 1.0),
            ]
        })
        .collect()
}

#[inline]
fn evaluate_adsr(
    sample_idx: usize,
    attack_samples: usize,
    decay_samples: usize,
    release_start: usize,
    release_samples: usize,
    sustain_level: f32,
) -> f32 {
    let base_env = if attack_samples > 0 && sample_idx < attack_samples {
        (sample_idx as f32) / (attack_samples as f32)
    } else if decay_samples > 0 && sample_idx < attack_samples + decay_samples {
        let t = (sample_idx - attack_samples) as f32 / (decay_samples as f32);
        1.0 + (sustain_level - 1.0) * t
    } else {
        sustain_level
    };

    if release_samples > 0 && sample_idx >= release_start {
        let rel_t = ((sample_idx - release_start) as f32 / (release_samples as f32)).min(1.0);
        base_env * (1.0 - rel_t)
    } else {
        base_env
    }
}

#[inline]
fn next_deterministic_noise(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    // Map upper 24 bits deterministically to [-1.0, 1.0].
    let unit = ((x >> 8) as f32) / ((1u32 << 24) as f32);
    unit * 2.0 - 1.0
}
