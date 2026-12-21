//! Load the calibration artifact (`config/calibration.toml`) into a signal [`SubstrateConfig`].
//!
//! The file is keyed by coin symbol and resolved through the session [`Universe`]; coins absent
//! from it are skipped. What the file omits falls back to [`SubstrateConfig::default`]. The
//! `[ofi_impact]` block is fit provenance and is not consumed here.

mod microprice;
mod multi_level;
mod sigma_halflives;
mod windows;

use std::collections::BTreeMap;
use std::path::Path;

use base::{Notional, SCALE_DECIMALS, Universe};
use serde::Deserialize;
use signal::SubstrateConfig;

use microprice::Microprice;
use multi_level::MultiLevel;
use sigma_halflives::SigmaHalflives;
use windows::Windows;

use crate::app_error::AppError;

/// The calibration TOML — only the fields that drive [`SubstrateConfig`]; unknown sections are
/// ignored by serde.
#[derive(Debug, Deserialize)]
pub(crate) struct Calibration {
    #[serde(default)]
    vpin_bucket_usd: BTreeMap<String, i64>,
    multi_level: Option<MultiLevel>,
    sigma_halflife_secs: Option<SigmaHalflives>,
    windows: Option<Windows>,
    microprice: Option<Microprice>,
}

impl Calibration {
    pub(crate) const NS_PER_SEC: u64 = 1_000_000_000;

    /// Parse the calibration artifact at `path`.
    pub(crate) fn load(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| AppError::Read {
            path: path.to_owned(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| AppError::Parse {
            path: path.to_owned(),
            source,
        })
    }

    /// Notional (USDC) from an integer-dollar bucket value (TOML integers are `i64`; a bucket fits).
    pub(crate) fn bucket(usd: i64) -> Notional {
        Notional::from_mantissa(i128::from(usd) * 10i128.pow(SCALE_DECIMALS))
    }

    /// The calibrated VPIN buckets, keyed by coin symbol (notional USDC) — for inspection.
    pub(crate) fn vpin_buckets(&self) -> &BTreeMap<String, i64> {
        &self.vpin_bucket_usd
    }

    /// Build the `SubstrateConfig`: the global priors the file specifies (else the defaults), then
    /// the per-asset VPIN buckets and microprice tables resolved through `universe`.
    pub(crate) fn to_substrate_config(&self, universe: &Universe) -> SubstrateConfig {
        let mut config = SubstrateConfig::default();
        if let Some(m) = self.multi_level() {
            config = m.apply(config);
        }
        if let Some(h) = self.sigma_halflife_secs() {
            config = h.apply(config);
        }
        if let Some(w) = self.windows() {
            config = w.apply(config);
        }
        for (coin, usd) in self.vpin_bucket_usd() {
            if let Some(asset) = universe.resolve(coin) {
                config = config.with_vpin_bucket(asset, Self::bucket(*usd));
            }
        }
        if let Some(m) = self.microprice() {
            config = m.apply(config, universe);
        }
        config
    }

    const fn microprice(&self) -> Option<&Microprice> {
        self.microprice.as_ref()
    }

    const fn multi_level(&self) -> Option<&MultiLevel> {
        self.multi_level.as_ref()
    }

    const fn sigma_halflife_secs(&self) -> Option<&SigmaHalflives> {
        self.sigma_halflife_secs.as_ref()
    }

    const fn vpin_bucket_usd(&self) -> &BTreeMap<String, i64> {
        &self.vpin_bucket_usd
    }

    const fn windows(&self) -> Option<&Windows> {
        self.windows.as_ref()
    }
}
