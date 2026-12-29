#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! **PENANCE** event-driven audio router (`WS5`).
//!
//! Wave 1 routes all [`SfxEvent`]s through Godot 4.8+'s native `AudioServer`
//! bus topology behind the [`AudioBackend`] trait so FMOD/Wwise can swap in
//! during Phase 2/3 with zero combat-code changes.

use penance_contracts::{BASIS_POINTS_ONE, SfxCueId, SfxEvent};

/// Logical Godot `AudioServer` bus assignment for Wave 1 mixing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

/// Resolved routing descriptor returned for each [`SfxCueId`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SfxRoute {
    /// Target logical audio bus.
    pub bus: AudioBus,
    /// `AssetManifest` cue identifier (never a hardcoded OS filesystem path).
    pub manifest_key: &'static str,
    /// Whether the cue should freeze/pitch-hold during logical hit-stop.
    pub hitstop_sensitive: bool,
}

/// Thin audio backend adapter trait (Wave 1: Godot native bus; Phase 2/3: FMOD/Wwise).
pub trait AudioBackend {
    /// Trigger a resolved sound route with normalized basis-point gain (`0..=10_000`)
    /// and Q16.16 horizontal emitter coordinate for stereo panning.
    fn trigger(&mut self, route: SfxRoute, intensity_bps: u16, world_x_fixed: i32);
}

/// Exhaustive mapper from frozen [`SfxCueId`] to logical bus & `AssetManifest` key.
///
/// Using a total `match` with no wildcard arm guarantees compile-time failure
/// whenever a new [`SfxCueId`] is added without an audio route.
#[inline]
pub const fn route_for_cue(cue: SfxCueId) -> Option<SfxRoute> {
    match cue {
        SfxCueId::None => None,
        SfxCueId::WhooshLight => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_light",
            hitstop_sensitive: false,
        }),
        SfxCueId::WhooshMedium => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_medium",
            hitstop_sensitive: false,
        }),
        SfxCueId::WhooshHeavy => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.whoosh_heavy",
            hitstop_sensitive: false,
        }),
        SfxCueId::HitLight => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_light",
            hitstop_sensitive: true,
        }),
        SfxCueId::HitMedium => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_medium",
            hitstop_sensitive: true,
        }),
        SfxCueId::HitHeavy => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.hit_heavy",
            hitstop_sensitive: true,
        }),
        SfxCueId::CounterHit => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.counter_hit",
            hitstop_sensitive: true,
        }),
        SfxCueId::BlockLight => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.block_light",
            hitstop_sensitive: true,
        }),
        SfxCueId::BlockHeavy => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.block_heavy",
            hitstop_sensitive: true,
        }),
        SfxCueId::ThrowConnect => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.throw_connect",
            hitstop_sensitive: true,
        }),
        SfxCueId::ThrowTech => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.throw_tech",
            hitstop_sensitive: true,
        }),
        SfxCueId::KineticGuardHum => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.kinetic_guard_hum",
            hitstop_sensitive: false,
        }),
        SfxCueId::PerfectDeflectClang => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.perfect_deflect_clang",
            hitstop_sensitive: true,
        }),
        SfxCueId::SurgeDashBurst => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.combat.surge_dash_burst",
            hitstop_sensitive: false,
        }),
        SfxCueId::BreachImpactCharge => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.breach_impact_charge",
            hitstop_sensitive: false,
        }),
        SfxCueId::BreachImpactConnect => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.breach_impact_connect",
            hitstop_sensitive: true,
        }),
        SfxCueId::MeltdownAlarm => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.meltdown_alarm",
            hitstop_sensitive: false,
        }),
        SfxCueId::MeltdownSteamLoop => Some(SfxRoute {
            bus: AudioBus::Ambience,
            manifest_key: "sfx.ambience.meltdown_steam_loop",
            hitstop_sensitive: false,
        }),
        SfxCueId::SuperActivateL1 => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l1",
            hitstop_sensitive: true,
        }),
        SfxCueId::SuperActivateL2 => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l2",
            hitstop_sensitive: true,
        }),
        SfxCueId::SuperActivateL3 => Some(SfxRoute {
            bus: AudioBus::System,
            manifest_key: "sfx.system.super_l3",
            hitstop_sensitive: true,
        }),
        SfxCueId::FootstepMetal => Some(SfxRoute {
            bus: AudioBus::Combat,
            manifest_key: "sfx.foley.footstep_metal",
            hitstop_sensitive: false,
        }),
        SfxCueId::RoundAnnounce => Some(SfxRoute {
            bus: AudioBus::Voice,
            manifest_key: "sfx.voice.round_announce",
            hitstop_sensitive: false,
        }),
    }
}

/// Stateless router dispatching slices of immutable [`SfxEvent`]s to an [`AudioBackend`].
#[derive(Default)]
pub struct SfxRouter;

impl SfxRouter {
    /// Dispatch a slice of [`SfxEvent`]s to `backend`, returning the count triggered.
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
}

/// Recording Wave 1 backend stub mirroring Godot `AudioServer` bus dispatch.
#[derive(Default)]
pub struct GodotAudioBusStub {
    /// Recorded dispatched `(bus, manifest_key, intensity_bps)` tuples.
    pub dispatched: Vec<(AudioBus, &'static str, u16)>,
}

impl AudioBackend for GodotAudioBusStub {
    fn trigger(&mut self, route: SfxRoute, intensity_bps: u16, _world_x_fixed: i32) {
        self.dispatched
            .push((route.bus, route.manifest_key, intensity_bps));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use penance_contracts::Vec2Fixed;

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
                assert!(!r.manifest_key.is_empty());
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
    }
}
