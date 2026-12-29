//! `AssetManifest` indirection for audio cues (`WS5`).
//!
//! Combat and routing code never hardcode filesystem paths to audio stems.
//! Every [`SfxRoute`] resolves through [`AudioAssetManifest::resolve`], cleanly
//! falling back to procedural placeholder synthesis in `L0_GREYBOX` or whenever
//! higher-tier audio stems are not yet registered.

use std::collections::BTreeMap;

use exoshell_contracts::AssetTier;

use crate::SfxRoute;
use crate::synth::ProceduralSynthProfile;

/// Result of resolving an [`SfxRoute`] through [`AudioAssetManifest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedAudioAsset {
    /// `L0_GREYBOX` (or missing higher-tier stem) procedural synthesis fallback.
    ProceduralFallback {
        /// Logical `AssetManifest` cue identifier.
        manifest_key: &'static str,
        /// Active asset tier at resolution time.
        tier: AssetTier,
        /// Procedural waveform profile used to synthesize placeholder PCM.
        profile: ProceduralSynthProfile,
    },
    /// Higher-tier (`L1`..`L4`) manifest-backed audio stream URI with procedural safety fallback.
    ManifestStream {
        /// Logical `AssetManifest` cue identifier.
        manifest_key: &'static str,
        /// Active asset tier at resolution time.
        tier: AssetTier,
        /// Logical resource URI from the manifest (e.g. `res://...` or bank event URI).
        asset_uri: String,
        /// Procedural placeholder profile preserved for graceful runtime fallback.
        fallback_profile: ProceduralSynthProfile,
    },
}

impl ResolvedAudioAsset {
    /// Returns `true` when resolution selected the zero-file procedural placeholder path.
    #[inline]
    #[must_use]
    pub const fn is_procedural_fallback(&self) -> bool {
        matches!(self, Self::ProceduralFallback { .. })
    }

    /// Returns the procedural synthesis profile (primary in `L0`, fallback in `L1`..`L4`).
    #[inline]
    #[must_use]
    pub const fn procedural_profile(&self) -> ProceduralSynthProfile {
        match self {
            Self::ProceduralFallback { profile, .. } => *profile,
            Self::ManifestStream {
                fallback_profile, ..
            } => *fallback_profile,
        }
    }

    /// Returns the logical `AssetManifest` key for this resolved cue.
    #[inline]
    #[must_use]
    pub const fn manifest_key(&self) -> &'static str {
        match self {
            Self::ProceduralFallback { manifest_key, .. }
            | Self::ManifestStream { manifest_key, .. } => manifest_key,
        }
    }

    /// Returns the registered asset URI when resolved to a higher-tier manifest stream.
    #[inline]
    #[must_use]
    pub fn asset_uri(&self) -> Option<&str> {
        match self {
            Self::ProceduralFallback { .. } => None,
            Self::ManifestStream { asset_uri, .. } => Some(asset_uri.as_str()),
        }
    }
}

/// Deterministic `AssetManifest` lookup table mapping logical cue keys to stream URIs.
///
/// Uses an ordered [`BTreeMap`] (never `HashMap`) to guarantee deterministic iteration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioAssetManifest {
    tier: AssetTier,
    entries: BTreeMap<String, String>,
}

impl Default for AudioAssetManifest {
    fn default() -> Self {
        Self::new(AssetTier::L0Greybox)
    }
}

impl AudioAssetManifest {
    /// Construct an empty audio manifest at the requested [`AssetTier`].
    #[must_use]
    pub fn new(tier: AssetTier) -> Self {
        Self {
            tier,
            entries: BTreeMap::new(),
        }
    }

    /// Return the active [`AssetTier`].
    #[inline]
    #[must_use]
    pub const fn tier(&self) -> AssetTier {
        self.tier
    }

    /// Update the active [`AssetTier`].
    #[inline]
    pub fn set_tier(&mut self, tier: AssetTier) {
        self.tier = tier;
    }

    /// Register a logical `manifest_key` -> `asset_uri` override for higher tiers (`L1`..`L4`).
    pub fn register(&mut self, manifest_key: impl Into<String>, asset_uri: impl Into<String>) {
        let key = manifest_key.into();
        let uri = asset_uri.into();
        if !key.is_empty() && !uri.is_empty() {
            self.entries.insert(key, uri);
        }
    }

    /// Number of explicitly registered higher-tier audio stem entries.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no external audio stems are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolve a routed cue through `AssetManifest` indirection.
    ///
    /// - In `AssetTier::L0Greybox`, ALWAYS resolves to [`ResolvedAudioAsset::ProceduralFallback`].
    /// - In higher tiers (`L1`..`L4`), resolves to [`ResolvedAudioAsset::ManifestStream`] when
    ///   registered, or cleanly falls back to [`ResolvedAudioAsset::ProceduralFallback`] when absent.
    #[must_use]
    pub fn resolve(&self, route: SfxRoute) -> ResolvedAudioAsset {
        if self.tier != AssetTier::L0Greybox
            && let Some(uri) = self.entries.get(route.manifest_key)
            && !uri.is_empty()
        {
            return ResolvedAudioAsset::ManifestStream {
                manifest_key: route.manifest_key,
                tier: self.tier,
                asset_uri: uri.clone(),
                fallback_profile: route.synth,
            };
        }

        ResolvedAudioAsset::ProceduralFallback {
            manifest_key: route.manifest_key,
            tier: self.tier,
            profile: route.synth,
        }
    }
}
