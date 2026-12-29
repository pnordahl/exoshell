#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! **EXOSHELL** event-driven audio router (`WS5`).
//!
//! Phase 1 routes 100% of frozen [`SfxCueId`] events through Godot 4.8+'s native
//! `AudioServer` bus topology (`Master` -> `Combat`, `System`, `Ambience`, `Voice`)
//! behind the thin, swap-ready [`AudioBackend`] trait so FMOD/Wwise can swap in
//! during Phase 2/3 with zero combat-code changes.
//!
//! All audio cue lookups respect [`AudioAssetManifest`] indirection, cleanly falling
//! back to deterministic procedural placeholder waveforms in `L0_GREYBOX`.

pub mod manifest;
pub mod synth;

use exoshell_contracts::{
    BASIS_POINTS_ONE, FrameSnapshot, MAX_SFX_EVENTS, SfxCueId, SfxEvent, TICK_RATE_HZ,
};

pub use manifest::{AudioAssetManifest, ResolvedAudioAsset};
pub use synth::{
    ARENA_PAN_HALF_WIDTH_UNITS, HITSTOP_PITCH_SCALE_BPS, MAX_PITCH_SCALE_BPS, MIN_PITCH_SCALE_BPS,
    ProceduralSynthProfile, ResolvedPlaybackParams, SILENT_VOLUME_DB, WaveformKind,
    fixed_x_to_pan_bps, linear_gain_to_db, resolve_playback_params, synthesize_pcm_mono,
    synthesize_pcm_stereo,
};

/// Canonical root bus name in Godot `AudioServer`.
pub const MASTER_BUS_NAME: &str = "Master";

/// Maximum simultaneous tracked voices in [`SfxRouter`] across all buses.
pub const MAX_TRACKED_VOICES: usize = 32;

/// Total count of [`SfxCueId`] variants (`None` + 23 active cues).
const CUE_SLOT_COUNT: usize = SfxCueId::ALL.len();

/// Logical Godot `AudioServer` bus assignment for Wave 1 mixing.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum AudioBus {
    /// Core combat strikes, blocks, throws, and movement foley.
    Combat,
    /// Universal system alerts (Overclock, Perfect Deflect, Meltdown, Supers).
    System,
    /// Stage industrial ambience and environmental loops.
    Ambience,
    /// Announcer and character voice cues.
    Voice,
}

impl AudioBus {
    /// Complete ordered list of child buses routed into [`MASTER_BUS_NAME`].
    pub const ALL: &'static [Self] = &[Self::Combat, Self::System, Self::Ambience, Self::Voice];

    /// Canonical Godot `AudioServer` bus name.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::System => "System",
            Self::Ambience => "Ambience",
            Self::Voice => "Voice",
        }
    }

    /// Parent bus target in the Wave 1 topology (always `"Master"`).
    #[inline]
    #[must_use]
    pub const fn parent_bus_name(self) -> &'static str {
        MASTER_BUS_NAME
    }

    /// Default bus fader level in decibels matching `buses/exoshell_bus_layout.tres`.
    #[inline]
    #[must_use]
    pub const fn default_volume_db(self) -> f32 {
        match self {
            Self::Combat => 0.0,
            Self::System => -1.0,
            Self::Ambience => -8.0,
            Self::Voice => 1.0,
        }
    }

    /// Maximum simultaneous voices permitted on this bus before priority voice stealing.
    #[inline]
    #[must_use]
    pub const fn max_polyphony(self) -> u8 {
        match self {
            Self::Combat => 12,
            Self::System => 8,
            Self::Ambience => 4,
            Self::Voice => 2,
        }
    }
}

/// Static bus specification entry for Godot `AudioServer` bus topology verification.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BusSpec {
    /// Child bus enum identifier.
    pub bus: AudioBus,
    /// Bus name inside `AudioServer`.
    pub name: &'static str,
    /// Send target bus name (`"Master"`).
    pub send: &'static str,
    /// Default volume in decibels.
    pub default_volume_db: f32,
    /// Per-bus polyphony cap.
    pub max_polyphony: u8,
}

/// Canonical Wave 1 Godot `AudioServer` bus topology (`Master` -> `Combat`, `System`, `Ambience`, `Voice`).
pub const DEFAULT_BUS_TOPOLOGY: [BusSpec; 4] = [
    BusSpec {
        bus: AudioBus::Combat,
        name: "Combat",
        send: MASTER_BUS_NAME,
        default_volume_db: 0.0,
        max_polyphony: 12,
    },
    BusSpec {
        bus: AudioBus::System,
        name: "System",
        send: MASTER_BUS_NAME,
        default_volume_db: -1.0,
        max_polyphony: 8,
    },
    BusSpec {
        bus: AudioBus::Ambience,
        name: "Ambience",
        send: MASTER_BUS_NAME,
        default_volume_db: -8.0,
        max_polyphony: 4,
    },
    BusSpec {
        bus: AudioBus::Voice,
        name: "Voice",
        send: MASTER_BUS_NAME,
        default_volume_db: 1.0,
        max_polyphony: 2,
    },
];

/// Voice-stealing priority tier when bus polyphony limits are reached.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum CuePriority {
    /// Ambient foley and light whiffs; first candidates for voice stealing.
    Low = 1,
    /// Standard combat impacts, blocks, and heavier whiffs.
    Normal = 2,
    /// Heavy impacts, throws, dashes, armor charges, and sustained system states.
    High = 3,
    /// Match-defining cues: Counter-Hit, Perfect Deflect, Breach Connect, Meltdown, Supers, Announcer.
    Critical = 4,
}

/// Resolved routing descriptor returned for each active [`SfxCueId`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SfxRoute {
    /// Source frozen [`SfxCueId`].
    pub cue: SfxCueId,
    /// Target logical audio bus.
    pub bus: AudioBus,
    /// `AssetManifest` cue identifier (never a hardcoded OS filesystem path).
    pub manifest_key: &'static str,
    /// Whether the cue should freeze/pitch-hold during logical hit-stop.
    pub hitstop_sensitive: bool,
    /// Voice-stealing priority tier.
    pub priority: CuePriority,
    /// Maximum simultaneous instances of this cue allowed before oldest instance is stolen.
    pub max_polyphony: u8,
    /// Minimum 60 FPS simulation frames between retriggers of the same cue.
    pub cooldown_frames: u16,
    /// Procedural placeholder synthesis profile used in `L0_GREYBOX` and missing-asset fallback.
    pub synth: ProceduralSynthProfile,
}

/// Fully resolved trigger command delivered to an [`AudioBackend`].
#[derive(Clone, Debug, PartialEq)]
pub struct AudioTriggerCommand {
    /// Monotonic router voice ID assigned to this playback instance.
    pub voice_id: u32,
    /// Simulation frame on which this cue was triggered.
    pub frame_number: u64,
    /// Resolved static route metadata.
    pub route: SfxRoute,
    /// `AssetManifest` resolution (`ProceduralFallback` in `L0_GREYBOX`).
    pub asset: ResolvedAudioAsset,
    /// Scaled gain/pitch/pan presentation parameters.
    pub playback: ResolvedPlaybackParams,
    /// Raw Q16.16 horizontal emitter coordinate.
    pub world_x_fixed: i32,
}

/// Thin audio backend adapter trait (Wave 1: Godot native bus; Phase 2/3: FMOD/Wwise).
pub trait AudioBackend {
    /// Trigger a resolved sound route with normalized basis-point gain (`0..=10_000`)
    /// and Q16.16 horizontal emitter coordinate for stereo panning.
    fn trigger(&mut self, route: SfxRoute, intensity_bps: u16, world_x_fixed: i32);

    /// Trigger a fully resolved playback command with `AssetManifest` resolution,
    /// scaled gain/pitch/pan, and voice slot identity.
    ///
    /// Production backends (Godot `AudioServer`, FMOD Studio, Wwise) override this
    /// method; minimal test stubs inherit the [`Self::trigger`] fallback.
    fn trigger_command(&mut self, command: &AudioTriggerCommand) {
        self.trigger(
            command.route,
            command.playback.clamped_intensity_bps,
            command.world_x_fixed,
        );
    }

    /// Notify backend of the current logical hit-stop remaining frames for audio hold/modulation.
    fn set_hitstop_state(&mut self, _hitstop_frames_remaining: u16) {}

    /// Stop a previously triggered voice when stolen by polyphony management.
    fn stop_voice(&mut self, _voice_id: u32) {}

    /// Human-readable adapter backend identifier (`"godot-native-bus"`, `"fmod-studio"`, `"wwise"`).
    fn backend_name(&self) -> &'static str {
        "godot-native-bus"
    }
}

/// Exhaustive mapper from frozen [`SfxCueId`] to logical bus, `AssetManifest` key,
/// priority/polyphony/cooldown rules, and procedural placeholder synth profile.
///
/// Using a total `match` with no wildcard arm guarantees compile-time failure
/// whenever a new [`SfxCueId`] is added without an audio route.
#[inline]
#[must_use]
pub const fn route_for_cue(cue: SfxCueId) -> Option<SfxRoute> {
    match cue {
        SfxCueId::None => None,
        SfxCueId::WhooshLight => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_light",
            hitstop_sensitive: false,
            priority: CuePriority::Low,
            max_polyphony: 3,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Noise,
                base_freq_hz: 1_900,
                end_freq_hz: 620,
                mod_freq_hz: 400,
                mod_depth_bps: 2_500,
                duration_ms: 85,
                attack_ms: 8,
                decay_ms: 40,
                sustain_bps: 3_000,
                release_ms: 35,
                base_gain_bps: 5_500,
                pitch_intensity_span_bps: 1_400,
                looping: false,
            },
        }),
        SfxCueId::WhooshMedium => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_medium",
            hitstop_sensitive: false,
            priority: CuePriority::Normal,
            max_polyphony: 3,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Noise,
                base_freq_hz: 1_350,
                end_freq_hz: 380,
                mod_freq_hz: 300,
                mod_depth_bps: 3_000,
                duration_ms: 125,
                attack_ms: 10,
                decay_ms: 55,
                sustain_bps: 3_500,
                release_ms: 50,
                base_gain_bps: 6_500,
                pitch_intensity_span_bps: 1_200,
                looping: false,
            },
        }),
        SfxCueId::WhooshHeavy => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_heavy",
            hitstop_sensitive: false,
            priority: CuePriority::Normal,
            max_polyphony: 2,
            cooldown_frames: 3,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Noise,
                base_freq_hz: 900,
                end_freq_hz: 210,
                mod_freq_hz: 180,
                mod_depth_bps: 3_500,
                duration_ms: 180,
                attack_ms: 14,
                decay_ms: 75,
                sustain_bps: 4_000,
                release_ms: 70,
                base_gain_bps: 7_500,
                pitch_intensity_span_bps: 1_000,
                looping: false,
            },
        }),
        SfxCueId::HitLight => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_light",
            hitstop_sensitive: true,
            priority: CuePriority::Normal,
            max_polyphony: 4,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Sine,
                base_freq_hz: 260,
                end_freq_hz: 95,
                mod_freq_hz: 120,
                mod_depth_bps: 1_500,
                duration_ms: 95,
                attack_ms: 2,
                decay_ms: 45,
                sustain_bps: 2_500,
                release_ms: 40,
                base_gain_bps: 7_500,
                pitch_intensity_span_bps: 1_200,
                looping: false,
            },
        }),
        SfxCueId::HitMedium => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_medium",
            hitstop_sensitive: true,
            priority: CuePriority::Normal,
            max_polyphony: 3,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Triangle,
                base_freq_hz: 200,
                end_freq_hz: 68,
                mod_freq_hz: 95,
                mod_depth_bps: 2_200,
                duration_ms: 145,
                attack_ms: 2,
                decay_ms: 65,
                sustain_bps: 3_000,
                release_ms: 60,
                base_gain_bps: 8_500,
                pitch_intensity_span_bps: 1_000,
                looping: false,
            },
        }),
        SfxCueId::HitHeavy => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_heavy",
            hitstop_sensitive: true,
            priority: CuePriority::High,
            max_polyphony: 3,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Sawtooth,
                base_freq_hz: 155,
                end_freq_hz: 44,
                mod_freq_hz: 70,
                mod_depth_bps: 3_500,
                duration_ms: 230,
                attack_ms: 3,
                decay_ms: 95,
                sustain_bps: 3_500,
                release_ms: 95,
                base_gain_bps: 9_500,
                pitch_intensity_span_bps: 900,
                looping: false,
            },
        }),
        SfxCueId::CounterHit => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.counter_hit",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 2,
            cooldown_frames: 3,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 680,
                end_freq_hz: 190,
                mod_freq_hz: 1_040,
                mod_depth_bps: 6_500,
                duration_ms: 280,
                attack_ms: 2,
                decay_ms: 110,
                sustain_bps: 4_000,
                release_ms: 120,
                base_gain_bps: 9_500,
                pitch_intensity_span_bps: 800,
                looping: false,
            },
        }),
        SfxCueId::BlockLight => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.block_light",
            hitstop_sensitive: true,
            priority: CuePriority::Normal,
            max_polyphony: 4,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 520,
                end_freq_hz: 310,
                mod_freq_hz: 860,
                mod_depth_bps: 4_200,
                duration_ms: 100,
                attack_ms: 2,
                decay_ms: 48,
                sustain_bps: 2_500,
                release_ms: 40,
                base_gain_bps: 7_200,
                pitch_intensity_span_bps: 1_200,
                looping: false,
            },
        }),
        SfxCueId::BlockHeavy => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.block_heavy",
            hitstop_sensitive: true,
            priority: CuePriority::High,
            max_polyphony: 3,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 360,
                end_freq_hz: 145,
                mod_freq_hz: 640,
                mod_depth_bps: 5_500,
                duration_ms: 175,
                attack_ms: 2,
                decay_ms: 80,
                sustain_bps: 3_200,
                release_ms: 70,
                base_gain_bps: 8_600,
                pitch_intensity_span_bps: 1_000,
                looping: false,
            },
        }),
        SfxCueId::ThrowConnect => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.throw_connect",
            hitstop_sensitive: true,
            priority: CuePriority::High,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Square,
                base_freq_hz: 220,
                end_freq_hz: 75,
                mod_freq_hz: 110,
                mod_depth_bps: 3_000,
                duration_ms: 190,
                attack_ms: 3,
                decay_ms: 80,
                sustain_bps: 3_500,
                release_ms: 75,
                base_gain_bps: 8_800,
                pitch_intensity_span_bps: 800,
                looping: false,
            },
        }),
        SfxCueId::ThrowTech => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.throw_tech",
            hitstop_sensitive: true,
            priority: CuePriority::High,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Square,
                base_freq_hz: 760,
                end_freq_hz: 420,
                mod_freq_hz: 380,
                mod_depth_bps: 4_000,
                duration_ms: 165,
                attack_ms: 2,
                decay_ms: 60,
                sustain_bps: 3_500,
                release_ms: 70,
                base_gain_bps: 8_500,
                pitch_intensity_span_bps: 800,
                looping: false,
            },
        }),
        SfxCueId::KineticGuardHum => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.kinetic_guard_hum",
            hitstop_sensitive: false,
            priority: CuePriority::High,
            max_polyphony: 1,
            cooldown_frames: 6,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Triangle,
                base_freq_hz: 135,
                end_freq_hz: 142,
                mod_freq_hz: 270,
                mod_depth_bps: 3_200,
                duration_ms: 320,
                attack_ms: 25,
                decay_ms: 60,
                sustain_bps: 7_000,
                release_ms: 80,
                base_gain_bps: 6_800,
                pitch_intensity_span_bps: 600,
                looping: true,
            },
        }),
        SfxCueId::PerfectDeflectClang => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.perfect_deflect_clang",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 2,
            cooldown_frames: 2,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 1_120,
                end_freq_hz: 780,
                mod_freq_hz: 1_760,
                mod_depth_bps: 8_200,
                duration_ms: 360,
                attack_ms: 2,
                decay_ms: 130,
                sustain_bps: 4_500,
                release_ms: 160,
                base_gain_bps: 10_000,
                pitch_intensity_span_bps: 600,
                looping: false,
            },
        }),
        SfxCueId::SurgeDashBurst => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.surge_dash_burst",
            hitstop_sensitive: false,
            priority: CuePriority::High,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Noise,
                base_freq_hz: 1_600,
                end_freq_hz: 240,
                mod_freq_hz: 520,
                mod_depth_bps: 5_000,
                duration_ms: 210,
                attack_ms: 5,
                decay_ms: 90,
                sustain_bps: 3_500,
                release_ms: 85,
                base_gain_bps: 8_600,
                pitch_intensity_span_bps: 1_000,
                looping: false,
            },
        }),
        SfxCueId::BreachImpactCharge => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.breach_impact_charge",
            hitstop_sensitive: false,
            priority: CuePriority::High,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Sawtooth,
                base_freq_hz: 180,
                end_freq_hz: 620,
                mod_freq_hz: 360,
                mod_depth_bps: 5_000,
                duration_ms: 340,
                attack_ms: 20,
                decay_ms: 100,
                sustain_bps: 6_500,
                release_ms: 90,
                base_gain_bps: 8_400,
                pitch_intensity_span_bps: 700,
                looping: false,
            },
        }),
        SfxCueId::BreachImpactConnect => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.breach_impact_connect",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 310,
                end_freq_hz: 52,
                mod_freq_hz: 590,
                mod_depth_bps: 8_500,
                duration_ms: 420,
                attack_ms: 2,
                decay_ms: 160,
                sustain_bps: 4_500,
                release_ms: 180,
                base_gain_bps: 10_000,
                pitch_intensity_span_bps: 600,
                looping: false,
            },
        }),
        SfxCueId::MeltdownAlarm => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.meltdown_alarm",
            hitstop_sensitive: false,
            priority: CuePriority::Critical,
            max_polyphony: 1,
            cooldown_frames: 12,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Sawtooth,
                base_freq_hz: 880,
                end_freq_hz: 440,
                mod_freq_hz: 1_320,
                mod_depth_bps: 6_000,
                duration_ms: 440,
                attack_ms: 12,
                decay_ms: 140,
                sustain_bps: 7_000,
                release_ms: 130,
                base_gain_bps: 9_200,
                pitch_intensity_span_bps: 500,
                looping: false,
            },
        }),
        SfxCueId::MeltdownSteamLoop => Some(SfxRoute {
            cue,
            bus: AudioBus::Ambience,
            manifest_key: "sfx.ambience.meltdown_steam_loop",
            hitstop_sensitive: false,
            priority: CuePriority::High,
            max_polyphony: 1,
            cooldown_frames: 10,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Noise,
                base_freq_hz: 2_400,
                end_freq_hz: 1_900,
                mod_freq_hz: 800,
                mod_depth_bps: 6_500,
                duration_ms: 500,
                attack_ms: 40,
                decay_ms: 100,
                sustain_bps: 7_500,
                release_ms: 120,
                base_gain_bps: 6_200,
                pitch_intensity_span_bps: 600,
                looping: true,
            },
        }),
        SfxCueId::SuperActivateL1 => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l1",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 1,
            cooldown_frames: 8,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Sawtooth,
                base_freq_hz: 220,
                end_freq_hz: 660,
                mod_freq_hz: 440,
                mod_depth_bps: 5_500,
                duration_ms: 450,
                attack_ms: 15,
                decay_ms: 140,
                sustain_bps: 6_500,
                release_ms: 160,
                base_gain_bps: 9_500,
                pitch_intensity_span_bps: 500,
                looping: false,
            },
        }),
        SfxCueId::SuperActivateL2 => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l2",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 1,
            cooldown_frames: 8,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 196,
                end_freq_hz: 784,
                mod_freq_hz: 588,
                mod_depth_bps: 7_200,
                duration_ms: 560,
                attack_ms: 18,
                decay_ms: 160,
                sustain_bps: 7_000,
                release_ms: 190,
                base_gain_bps: 9_800,
                pitch_intensity_span_bps: 500,
                looping: false,
            },
        }),
        SfxCueId::SuperActivateL3 => Some(SfxRoute {
            cue,
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l3",
            hitstop_sensitive: true,
            priority: CuePriority::Critical,
            max_polyphony: 1,
            cooldown_frames: 10,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 110,
                end_freq_hz: 880,
                mod_freq_hz: 440,
                mod_depth_bps: 9_000,
                duration_ms: 720,
                attack_ms: 20,
                decay_ms: 220,
                sustain_bps: 7_800,
                release_ms: 240,
                base_gain_bps: 10_000,
                pitch_intensity_span_bps: 400,
                looping: false,
            },
        }),
        SfxCueId::FootstepMetal => Some(SfxRoute {
            cue,
            bus: AudioBus::Combat,
            manifest_key: "sfx.foley.footstep_metal",
            hitstop_sensitive: false,
            priority: CuePriority::Low,
            max_polyphony: 2,
            cooldown_frames: 4,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::MetallicFm,
                base_freq_hz: 390,
                end_freq_hz: 150,
                mod_freq_hz: 740,
                mod_depth_bps: 4_800,
                duration_ms: 70,
                attack_ms: 2,
                decay_ms: 30,
                sustain_bps: 2_000,
                release_ms: 28,
                base_gain_bps: 4_800,
                pitch_intensity_span_bps: 1_500,
                looping: false,
            },
        }),
        SfxCueId::RoundAnnounce => Some(SfxRoute {
            cue,
            bus: AudioBus::Voice,
            manifest_key: "sfx.voice.round_announce",
            hitstop_sensitive: false,
            priority: CuePriority::Critical,
            max_polyphony: 1,
            cooldown_frames: 12,
            synth: ProceduralSynthProfile {
                waveform: WaveformKind::Triangle,
                base_freq_hz: 330,
                end_freq_hz: 495,
                mod_freq_hz: 660,
                mod_depth_bps: 3_000,
                duration_ms: 520,
                attack_ms: 15,
                decay_ms: 140,
                sustain_bps: 7_200,
                release_ms: 180,
                base_gain_bps: 9_500,
                pitch_intensity_span_bps: 400,
                looping: false,
            },
        }),
    }
}

/// Summary metrics returned by [`SfxRouter::dispatch_frame`] and [`SfxRouter::dispatch_snapshot`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct DispatchReport {
    /// Number of events successfully triggered on the backend.
    pub triggered: usize,
    /// Number of events skipped due to `SfxCueId::None` or unknown cue IDs.
    pub ignored: usize,
    /// Number of events suppressed by per-cue cooldown windows.
    pub suppressed_cooldown: usize,
    /// Number of events dropped because the target bus was saturated with higher-priority voices.
    pub suppressed_polyphony: usize,
    /// Number of active voices stolen to satisfy per-cue or per-bus polyphony caps.
    pub stolen_voices: usize,
}

#[derive(Copy, Clone, Debug)]
struct ActiveVoice {
    voice_id: u32,
    cue: SfxCueId,
    bus: AudioBus,
    priority: CuePriority,
    started_frame: u64,
    end_frame: u64,
}

/// Stateful event-driven router managing `AssetManifest` indirection, cooldowns,
/// per-cue and per-bus polyphony caps, priority voice stealing, and hit-stop sync.
pub struct SfxRouter {
    manifest: AudioAssetManifest,
    next_voice_id: u32,
    last_trigger_frame: [Option<u64>; CUE_SLOT_COUNT],
    active_voices: [Option<ActiveVoice>; MAX_TRACKED_VOICES],
    last_hitstop_frames: u16,
}

impl Default for SfxRouter {
    fn default() -> Self {
        Self::new(AudioAssetManifest::default())
    }
}

impl SfxRouter {
    /// Construct a new router backed by `manifest` (defaults to `L0_GREYBOX` procedural fallback).
    #[must_use]
    pub fn new(manifest: AudioAssetManifest) -> Self {
        Self {
            manifest,
            next_voice_id: 1,
            last_trigger_frame: [None; CUE_SLOT_COUNT],
            active_voices: [None; MAX_TRACKED_VOICES],
            last_hitstop_frames: 0,
        }
    }

    /// Borrow the active [`AudioAssetManifest`].
    #[inline]
    #[must_use]
    pub const fn manifest(&self) -> &AudioAssetManifest {
        &self.manifest
    }

    /// Mutably borrow the active [`AudioAssetManifest`] (e.g. to switch tiers or register stems).
    #[inline]
    pub fn manifest_mut(&mut self) -> &mut AudioAssetManifest {
        &mut self.manifest
    }

    /// Clear all active voice slots and cooldown timers (e.g. on round reset).
    pub fn reset(&mut self) {
        self.last_trigger_frame = [None; CUE_SLOT_COUNT];
        self.active_voices = [None; MAX_TRACKED_VOICES];
        self.last_hitstop_frames = 0;
    }

    /// Count currently active voices across all buses.
    #[must_use]
    pub fn active_voice_count(&self) -> usize {
        self.active_voices.iter().filter(|v| v.is_some()).count()
    }

    /// Count currently active voices on a specific [`AudioBus`].
    #[must_use]
    pub fn active_voice_count_on_bus(&self, bus: AudioBus) -> usize {
        self.active_voices
            .iter()
            .filter_map(|v| *v)
            .filter(|v| v.bus == bus)
            .count()
    }

    /// Stateless convenience dispatcher preserved for simple direct event slices.
    pub fn dispatch<B: AudioBackend>(backend: &mut B, events: &[SfxEvent]) -> usize {
        let mut dispatched = 0;
        for event in events {
            let Some(cue) = SfxCueId::from_u16(event.sound_cue_id) else {
                continue;
            };
            if let Some(route) = route_for_cue(cue) {
                let clamped = event.intensity_bps.min(BASIS_POINTS_ONE);
                backend.trigger(route, clamped, event.location.x);
                dispatched += 1;
            }
        }
        dispatched
    }

    /// Dispatch all valid [`SfxEvent`]s contained in an immutable [`FrameSnapshot`].
    pub fn dispatch_snapshot<B: AudioBackend>(
        &mut self,
        backend: &mut B,
        snapshot: &FrameSnapshot,
    ) -> DispatchReport {
        let count = usize::from(snapshot.sfx_event_count).min(MAX_SFX_EVENTS);
        let hitstop_remaining = snapshot
            .fighters
            .iter()
            .map(|f| f.hitstop_remaining)
            .max()
            .unwrap_or(0);
        self.dispatch_frame(
            backend,
            snapshot.frame_number,
            hitstop_remaining,
            &snapshot.sfx_events[..count],
        )
    }

    /// Dispatch a frame's [`SfxEvent`] slice with full cooldown, polyphony, priority stealing,
    /// `AssetManifest` resolution, and hit-stop modulation.
    pub fn dispatch_frame<B: AudioBackend>(
        &mut self,
        backend: &mut B,
        frame_number: u64,
        hitstop_remaining: u16,
        events: &[SfxEvent],
    ) -> DispatchReport {
        self.expire_finished_voices(frame_number);
        self.reconcile_rollback_timers(frame_number);

        if hitstop_remaining != self.last_hitstop_frames {
            backend.set_hitstop_state(hitstop_remaining);
            self.last_hitstop_frames = hitstop_remaining;
        }

        let hitstop_active = hitstop_remaining > 0;
        let mut report = DispatchReport::default();

        for event in events {
            let Some(cue) = SfxCueId::from_u16(event.sound_cue_id) else {
                report.ignored += 1;
                continue;
            };
            let Some(route) = route_for_cue(cue) else {
                report.ignored += 1;
                continue;
            };

            let cue_idx = cue as usize;
            if let Some(last_frame) = self.last_trigger_frame[cue_idx]
                && frame_number.saturating_sub(last_frame) < u64::from(route.cooldown_frames)
            {
                report.suppressed_cooldown += 1;
                continue;
            }

            // Enforce per-cue polyphony by stealing oldest instance of this cue.
            if self.count_active_for_cue(cue) >= usize::from(route.max_polyphony)
                && let Some(stolen_id) = self.steal_oldest_for_cue(cue)
            {
                backend.stop_voice(stolen_id);
                report.stolen_voices += 1;
            }

            // Enforce per-bus polyphony via priority-aware voice stealing.
            if self.active_voice_count_on_bus(route.bus) >= usize::from(route.bus.max_polyphony()) {
                if let Some(stolen_id) = self.steal_on_bus(route.bus, route.priority) {
                    backend.stop_voice(stolen_id);
                    report.stolen_voices += 1;
                } else {
                    report.suppressed_polyphony += 1;
                    continue;
                }
            }

            // Enforce global tracked-voice slab capacity.
            let slot_idx = match self.find_free_slot() {
                Some(idx) => idx,
                None => match self.steal_global(route.priority) {
                    Some((idx, stolen_id)) => {
                        backend.stop_voice(stolen_id);
                        report.stolen_voices += 1;
                        idx
                    }
                    None => {
                        report.suppressed_polyphony += 1;
                        continue;
                    }
                },
            };

            let voice_id = self.next_voice_id;
            self.next_voice_id = self.next_voice_id.wrapping_add(1).max(1);

            let duration_frames = duration_ms_to_frames(route.synth.duration_ms);
            self.active_voices[slot_idx] = Some(ActiveVoice {
                voice_id,
                cue,
                bus: route.bus,
                priority: route.priority,
                started_frame: frame_number,
                end_frame: frame_number.saturating_add(duration_frames),
            });
            self.last_trigger_frame[cue_idx] = Some(frame_number);

            let asset = self.manifest.resolve(route);
            let playback = resolve_playback_params(
                route.synth,
                route.hitstop_sensitive,
                event.intensity_bps,
                event.location.x,
                hitstop_active,
            );
            let command = AudioTriggerCommand {
                voice_id,
                frame_number,
                route,
                asset,
                playback,
                world_x_fixed: event.location.x,
            };

            backend.trigger_command(&command);
            report.triggered += 1;
        }

        report
    }

    fn expire_finished_voices(&mut self, frame_number: u64) {
        for slot in &mut self.active_voices {
            if let Some(voice) = *slot
                && (frame_number >= voice.end_frame || frame_number < voice.started_frame)
            {
                *slot = None;
            }
        }
    }

    fn reconcile_rollback_timers(&mut self, frame_number: u64) {
        for ts in &mut self.last_trigger_frame {
            if let Some(last) = *ts
                && frame_number < last
            {
                *ts = None;
            }
        }
    }

    fn count_active_for_cue(&self, cue: SfxCueId) -> usize {
        self.active_voices
            .iter()
            .filter_map(|v| *v)
            .filter(|v| v.cue == cue)
            .count()
    }

    fn steal_oldest_for_cue(&mut self, cue: SfxCueId) -> Option<u32> {
        let idx = self
            .active_voices
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|voice| (i, voice)))
            .filter(|(_, voice)| voice.cue == cue)
            .min_by_key(|(_, voice)| (voice.started_frame, voice.voice_id))
            .map(|(i, _)| i)?;
        let stolen = self.active_voices[idx].take()?;
        Some(stolen.voice_id)
    }

    fn steal_on_bus(&mut self, bus: AudioBus, incoming_priority: CuePriority) -> Option<u32> {
        let idx = self
            .active_voices
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|voice| (i, voice)))
            .filter(|(_, voice)| voice.bus == bus && voice.priority <= incoming_priority)
            .min_by_key(|(_, voice)| (voice.priority, voice.started_frame, voice.voice_id))
            .map(|(i, _)| i)?;
        let stolen = self.active_voices[idx].take()?;
        Some(stolen.voice_id)
    }

    fn steal_global(&mut self, incoming_priority: CuePriority) -> Option<(usize, u32)> {
        let idx = self
            .active_voices
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|voice| (i, voice)))
            .filter(|(_, voice)| voice.priority <= incoming_priority)
            .min_by_key(|(_, voice)| (voice.priority, voice.started_frame, voice.voice_id))
            .map(|(i, _)| i)?;
        let stolen = self.active_voices[idx].take()?;
        Some((idx, stolen.voice_id))
    }

    fn find_free_slot(&self) -> Option<usize> {
        self.active_voices.iter().position(Option::is_none)
    }
}

#[inline]
const fn duration_ms_to_frames(duration_ms: u16) -> u64 {
    let frames = ((duration_ms as u64) * (TICK_RATE_HZ as u64)).div_ceil(1_000);
    if frames == 0 { 1 } else { frames }
}

/// Recording Wave 1 backend stub mirroring Godot `AudioServer` bus dispatch.
#[derive(Default)]
pub struct GodotAudioBusStub {
    /// Recorded dispatched `(bus, manifest_key, intensity_bps)` tuples.
    pub dispatched: Vec<(AudioBus, &'static str, u16)>,
    /// Full resolved playback commands recorded via [`AudioBackend::trigger_command`].
    pub commands: Vec<AudioTriggerCommand>,
    /// Voice IDs stopped via priority/polyphony voice stealing.
    pub stopped_voices: Vec<u32>,
    /// History of hit-stop remaining frame notifications.
    pub hitstop_updates: Vec<u16>,
}

impl AudioBackend for GodotAudioBusStub {
    fn trigger(&mut self, route: SfxRoute, intensity_bps: u16, _world_x_fixed: i32) {
        self.dispatched
            .push((route.bus, route.manifest_key, intensity_bps));
    }

    fn trigger_command(&mut self, command: &AudioTriggerCommand) {
        self.dispatched.push((
            command.route.bus,
            command.route.manifest_key,
            command.playback.clamped_intensity_bps,
        ));
        self.commands.push(command.clone());
    }

    fn set_hitstop_state(&mut self, hitstop_frames_remaining: u16) {
        self.hitstop_updates.push(hitstop_frames_remaining);
    }

    fn stop_voice(&mut self, voice_id: u32) {
        self.stopped_voices.push(voice_id);
    }
}

/// Headless procedural PCM backend used to verify L0 greybox waveform synthesis in Rust.
pub struct ProceduralPcmBackend {
    sample_rate_hz: u32,
    /// Rendered stereo buffers paired with their originating trigger commands.
    pub rendered: Vec<(AudioTriggerCommand, Vec<[f32; 2]>)>,
}

impl ProceduralPcmBackend {
    /// Create a procedural backend rendering at `sample_rate_hz` (e.g. `22_050` or `44_100`).
    #[must_use]
    pub const fn new(sample_rate_hz: u32) -> Self {
        Self {
            sample_rate_hz,
            rendered: Vec::new(),
        }
    }
}

impl AudioBackend for ProceduralPcmBackend {
    fn trigger(&mut self, route: SfxRoute, intensity_bps: u16, world_x_fixed: i32) {
        let playback = resolve_playback_params(
            route.synth,
            route.hitstop_sensitive,
            intensity_bps,
            world_x_fixed,
            false,
        );
        let command = AudioTriggerCommand {
            voice_id: (self.rendered.len() as u32) + 1,
            frame_number: 0,
            route,
            asset: ResolvedAudioAsset::ProceduralFallback {
                manifest_key: route.manifest_key,
                tier: exoshell_contracts::AssetTier::L0Greybox,
                profile: route.synth,
            },
            playback,
            world_x_fixed,
        };
        let pcm = synthesize_pcm_stereo(route.synth, playback, self.sample_rate_hz);
        self.rendered.push((command, pcm));
    }

    fn trigger_command(&mut self, command: &AudioTriggerCommand) {
        let profile = command.asset.procedural_profile();
        let pcm = synthesize_pcm_stereo(profile, command.playback, self.sample_rate_hz);
        self.rendered.push((command.clone(), pcm));
    }

    fn backend_name(&self) -> &'static str {
        "procedural-pcm-l0"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoshell_contracts::{AssetTier, FIXED_ONE, Vec2Fixed};

    #[test]
    fn sfx_cue_enum_exhaustiveness_100_percent() {
        let mut backend = GodotAudioBusStub::default();
        let mut expected_active = 0usize;

        for &cue in SfxCueId::ALL {
            let route = route_for_cue(cue);
            if cue == SfxCueId::None {
                assert!(route.is_none());
            } else {
                let r = route.expect("every non-None SfxCueId must resolve to an SfxRoute");
                assert_eq!(r.cue, cue);
                assert!(!r.manifest_key.is_empty());
                assert!(r.max_polyphony >= 1);
                assert!(
                    r.synth.is_valid(),
                    "invalid synth profile for cue {:?}",
                    cue
                );
                assert!(
                    !r.manifest_key.contains('/') && !r.manifest_key.contains('\\'),
                    "manifest_key must be logical ID, never a file path: {}",
                    r.manifest_key
                );
                expected_active += 1;
            }

            let evt = SfxEvent {
                sound_cue_id: cue as u16,
                intensity_bps: 8_000,
                location: Vec2Fixed::ZERO,
            };
            SfxRouter::dispatch(&mut backend, &[evt]);
        }

        assert_eq!(backend.dispatched.len(), expected_active);
        assert_eq!(expected_active, SfxCueId::ALL.len() - 1);
    }

    #[test]
    fn every_cue_scales_and_synthesizes_cleanly_without_panics() {
        let mut router = SfxRouter::default();
        let mut pcm_backend = ProceduralPcmBackend::new(22_050);

        let test_intensities = [0u16, 2_500, 5_000, 10_000, u16::MAX];
        let test_x_positions = [
            -12 * FIXED_ONE,
            -4 * FIXED_ONE,
            0,
            4 * FIXED_ONE,
            12 * FIXED_ONE,
        ];
        let mut frame = 100u64;

        for &cue in SfxCueId::ALL {
            for (&intensity, &x) in test_intensities.iter().zip(test_x_positions.iter()) {
                let evt = SfxEvent {
                    sound_cue_id: cue as u16,
                    intensity_bps: intensity,
                    location: Vec2Fixed::from_raw(x, 0),
                };
                let report = router.dispatch_frame(&mut pcm_backend, frame, 0, &[evt]);
                frame += 20;

                if cue == SfxCueId::None {
                    assert_eq!(report.triggered, 0);
                    assert_eq!(report.ignored, 1);
                } else {
                    assert_eq!(report.triggered, 1);
                    let (cmd, samples) = pcm_backend.rendered.last().expect("PCM rendered");
                    assert!(cmd.asset.is_procedural_fallback());
                    assert!(cmd.playback.clamped_intensity_bps <= BASIS_POINTS_ONE);
                    assert!((0.0..=1.0).contains(&cmd.playback.gain_linear));
                    assert!((SILENT_VOLUME_DB..=0.0).contains(&cmd.playback.volume_db));
                    assert!((0.5..=2.0).contains(&cmd.playback.pitch_scale));
                    assert!((-1.0..=1.0).contains(&cmd.playback.pan));
                    assert!(!samples.is_empty());

                    let mut peak = 0.0f32;
                    for &[l, r] in samples {
                        assert!(l.is_finite() && r.is_finite());
                        assert!((-1.0..=1.0).contains(&l));
                        assert!((-1.0..=1.0).contains(&r));
                        peak = peak.max(l.abs()).max(r.abs());
                    }

                    if intensity == 0 {
                        assert_eq!(cmd.playback.effective_gain_bps, 0);
                        assert!((peak - 0.0).abs() <= f32::EPSILON);
                    } else {
                        assert!(
                            peak > 0.001,
                            "cue {:?} produced silent PCM at intensity {}",
                            cue,
                            intensity
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bus_topology_covers_all_four_buses_routed_to_master() {
        assert_eq!(DEFAULT_BUS_TOPOLOGY.len(), AudioBus::ALL.len());
        for spec in DEFAULT_BUS_TOPOLOGY {
            assert_eq!(spec.send, MASTER_BUS_NAME);
            assert_eq!(spec.name, spec.bus.as_str());
            assert_eq!(spec.bus.parent_bus_name(), MASTER_BUS_NAME);
            assert!(spec.max_polyphony >= 2);
        }

        // Verify every AudioBus has at least one SfxCueId mapped to it.
        for &bus in AudioBus::ALL {
            let count = SfxCueId::ALL
                .iter()
                .filter_map(|&cue| route_for_cue(cue))
                .filter(|r| r.bus == bus)
                .count();
            assert!(
                count >= 1,
                "AudioBus::{:?} must have at least one mapped SfxCueId",
                bus
            );
        }

        // Spot-check critical bus assignments.
        assert_eq!(
            route_for_cue(SfxCueId::HitHeavy).unwrap().bus,
            AudioBus::Combat
        );
        assert_eq!(
            route_for_cue(SfxCueId::PerfectDeflectClang).unwrap().bus,
            AudioBus::System
        );
        assert_eq!(
            route_for_cue(SfxCueId::MeltdownSteamLoop).unwrap().bus,
            AudioBus::Ambience
        );
        assert_eq!(
            route_for_cue(SfxCueId::RoundAnnounce).unwrap().bus,
            AudioBus::Voice
        );
    }

    #[test]
    fn cooldown_and_rollback_frame_reconciliation() {
        let mut router = SfxRouter::default();
        let mut backend = GodotAudioBusStub::default();
        let evt = SfxEvent {
            sound_cue_id: SfxCueId::MeltdownAlarm as u16,
            intensity_bps: 9_000,
            location: Vec2Fixed::ZERO,
        };

        // Frame 100 triggers cleanly.
        let r1 = router.dispatch_frame(&mut backend, 100, 0, &[evt]);
        assert_eq!(r1.triggered, 1);

        // Frame 105 is inside the 12-frame cooldown window -> suppressed.
        let r2 = router.dispatch_frame(&mut backend, 105, 0, &[evt]);
        assert_eq!(r2.triggered, 0);
        assert_eq!(r2.suppressed_cooldown, 1);

        // Frame 112 exits cooldown -> triggers again.
        let r3 = router.dispatch_frame(&mut backend, 112, 0, &[evt]);
        assert_eq!(r3.triggered, 1);

        // Rollback jump backward to frame 108 resets future timer cleanly.
        let r4 = router.dispatch_frame(&mut backend, 108, 0, &[evt]);
        assert_eq!(r4.triggered, 1);
    }

    #[test]
    fn per_cue_and_per_bus_polyphony_priority_stealing() {
        let mut router = SfxRouter::default();
        let mut backend = GodotAudioBusStub::default();

        // Voice bus has max_polyphony = 2, RoundAnnounce has max_polyphony = 1.
        // Trigger RoundAnnounce twice past cooldown while first voice is still active.
        let announce = SfxEvent {
            sound_cue_id: SfxCueId::RoundAnnounce as u16,
            intensity_bps: 10_000,
            location: Vec2Fixed::ZERO,
        };
        let r1 = router.dispatch_frame(&mut backend, 10, 0, &[announce]);
        let r2 = router.dispatch_frame(&mut backend, 25, 0, &[announce]);
        assert_eq!(r1.triggered, 1);
        assert_eq!(r2.triggered, 1);
        assert_eq!(r2.stolen_voices, 1);
        assert_eq!(backend.stopped_voices.len(), 1);
        assert_eq!(router.active_voice_count_on_bus(AudioBus::Voice), 1);

        // Fill Combat bus (max_polyphony = 12) with overlapping cues, then push a Low-priority
        // footstep vs High-priority HitHeavy to verify priority preservation.
        router.reset();
        backend.stopped_voices.clear();
        backend.commands.clear();

        // Saturate Combat bus (max_polyphony = 12) before any voices expire (all durations >= 6 frames).
        // Pack Normal/High priority Combat cues tightly across frames 100..104:
        //   HitHeavy (High, cap 3): frames 100, 102, 104 -> 3 voices (end >= 114)
        //   BlockHeavy (High, cap 3): frames 100, 102, 104 -> 3 voices (end >= 111)
        //   ThrowConnect (High, cap 2): frames 100, 104 -> 2 voices (end >= 112)
        //   SurgeDashBurst (High, cap 2): frames 100, 104 -> 2 voices (end >= 113)
        //   WhooshHeavy (Normal, cap 2): frames 100, 103 -> 2 voices (end >= 111)
        // Total = 12 active voices on Combat bus at frame 104!
        let schedule: &[(u64, SfxCueId)] = &[
            (100, SfxCueId::HitHeavy),
            (100, SfxCueId::BlockHeavy),
            (100, SfxCueId::ThrowConnect),
            (100, SfxCueId::SurgeDashBurst),
            (100, SfxCueId::WhooshHeavy),
            (102, SfxCueId::HitHeavy),
            (102, SfxCueId::BlockHeavy),
            (103, SfxCueId::WhooshHeavy),
            (104, SfxCueId::HitHeavy),
            (104, SfxCueId::BlockHeavy),
            (104, SfxCueId::ThrowConnect),
            (104, SfxCueId::SurgeDashBurst),
        ];
        for &(f, cue) in schedule {
            let evt = SfxEvent {
                sound_cue_id: cue as u16,
                intensity_bps: 9_000,
                location: Vec2Fixed::ZERO,
            };
            let rep = router.dispatch_frame(&mut backend, f, 0, &[evt]);
            assert_eq!(rep.triggered, 1, "failed to schedule {:?}", cue);
        }
        assert_eq!(router.active_voice_count_on_bus(AudioBus::Combat), 12);

        // Low-priority FootstepMetal cannot steal Normal/High voices -> suppressed!
        let footstep = SfxEvent {
            sound_cue_id: SfxCueId::FootstepMetal as u16,
            intensity_bps: 7_000,
            location: Vec2Fixed::ZERO,
        };
        let low_report = router.dispatch_frame(&mut backend, 105, 0, &[footstep]);
        assert_eq!(low_report.triggered, 0);
        assert_eq!(low_report.suppressed_polyphony, 1);

        // High-priority HitHeavy CAN steal a Normal-priority WhooshHeavy -> triggered + stolen!
        let heavy = SfxEvent {
            sound_cue_id: SfxCueId::HitHeavy as u16,
            intensity_bps: 10_000,
            location: Vec2Fixed::ZERO,
        };
        let high_report = router.dispatch_frame(&mut backend, 106, 0, &[heavy]);
        assert_eq!(high_report.triggered, 1);
        assert!(high_report.stolen_voices >= 1);

        // Advancing well past all voice durations expires every Combat voice cleanly.
        router.dispatch_frame(&mut backend, 200, 0, &[]);
        assert_eq!(router.active_voice_count_on_bus(AudioBus::Combat), 0);
    }

    #[test]
    fn hitstop_and_snapshot_dispatch_modulate_pitch_and_pan() {
        let mut router = SfxRouter::default();
        let mut backend = GodotAudioBusStub::default();

        let mut snapshot = FrameSnapshot {
            frame_number: 240,
            sfx_event_count: 2,
            ..FrameSnapshot::default()
        };
        snapshot.fighters[0].hitstop_remaining = 10;
        snapshot.sfx_events[0] = SfxEvent {
            sound_cue_id: SfxCueId::HitMedium as u16,
            intensity_bps: 8_000,
            location: Vec2Fixed::from_int(-4, 1),
        };
        snapshot.sfx_events[1] = SfxEvent {
            sound_cue_id: SfxCueId::WhooshLight as u16,
            intensity_bps: 6_000,
            location: Vec2Fixed::from_int(4, 1),
        };

        let report = router.dispatch_snapshot(&mut backend, &snapshot);
        assert_eq!(report.triggered, 2);
        assert_eq!(backend.hitstop_updates, vec![10]);

        let hit_cmd = &backend.commands[0];
        let whoosh_cmd = &backend.commands[1];

        assert!(hit_cmd.playback.hitstop_modulated);
        assert!(hit_cmd.playback.pan < -0.4);
        assert!(!whoosh_cmd.playback.hitstop_modulated);
        assert!(whoosh_cmd.playback.pan > 0.4);
    }

    #[test]
    fn asset_manifest_indirection_and_l0_fallback() {
        let route = route_for_cue(SfxCueId::PerfectDeflectClang).unwrap();

        // L0_GREYBOX always uses procedural fallback even if a higher-tier stem is registered.
        let mut manifest = AudioAssetManifest::new(AssetTier::L0Greybox);
        manifest.register(
            "sfx.system.perfect_deflect_clang",
            "res://audio_stems/perfect_deflect.ogg",
        );
        let l0 = manifest.resolve(route);
        assert!(l0.is_procedural_fallback());
        assert_eq!(l0.asset_uri(), None);

        // Switching to L2_BLOCKOUT resolves registered key to ManifestStream,
        // while unregistered cues still fall back cleanly to procedural synthesis.
        manifest.set_tier(AssetTier::L2Blockout3D);
        let l2_hit = manifest.resolve(route);
        assert!(!l2_hit.is_procedural_fallback());
        assert_eq!(
            l2_hit.asset_uri(),
            Some("res://audio_stems/perfect_deflect.ogg")
        );

        let unregistered = route_for_cue(SfxCueId::HitHeavy).unwrap();
        let l2_fallback = manifest.resolve(unregistered);
        assert!(l2_fallback.is_procedural_fallback());
    }

    #[test]
    fn unknown_cue_id_is_ignored_without_panicking() {
        let mut router = SfxRouter::default();
        let mut backend = GodotAudioBusStub::default();
        let bad = SfxEvent {
            sound_cue_id: 9999,
            intensity_bps: 5_000,
            location: Vec2Fixed::ZERO,
        };
        let report = router.dispatch_frame(&mut backend, 1, 0, &[bad]);
        assert_eq!(report.triggered, 0);
        assert_eq!(report.ignored, 1);
    }

    #[test]
    fn godot_bus_layout_manifest_and_gdscript_parity() {
        let bus_layout = include_str!("../buses/exoshell_bus_layout.tres");
        let manifest_l0 = include_str!("../manifests/audio_manifest_l0.json");
        let gdscript = include_str!("../scripts/sfx_bus_adapter.gd");

        assert!(bus_layout.contains("bus/0/name = &\"Master\""));
        for spec in DEFAULT_BUS_TOPOLOGY {
            assert!(
                bus_layout.contains(&format!("&\"{}\"", spec.name)),
                "bus layout missing {}",
                spec.name
            );
            assert!(
                gdscript.contains(&format!("\"{}\"", spec.name)),
                "sfx_bus_adapter.gd missing bus {}",
                spec.name
            );
        }
        assert!(bus_layout.contains("send = &\"Master\""));
        assert!(manifest_l0.contains("\"tier\": \"L0_GREYBOX\""));

        for &cue in SfxCueId::ALL {
            if let Some(route) = route_for_cue(cue) {
                assert!(
                    manifest_l0.contains(route.manifest_key),
                    "audio_manifest_l0.json missing manifest_key {}",
                    route.manifest_key
                );
                assert!(
                    gdscript.contains(route.manifest_key),
                    "sfx_bus_adapter.gd missing manifest_key {}",
                    route.manifest_key
                );
            }
        }
    }
}
