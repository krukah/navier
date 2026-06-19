//! Load the calibration artifact (`config/calibration.toml`) into a signal [`SubstrateConfig`].
//!
//! The file is keyed by **coin symbol**; the substrate keys by `AssetId`, so resolution needs
//! the session [`Universe`] (validated against HL `meta` at startup, ADR-0005). The file is
//! authoritative for everything it specifies; [`SubstrateConfig::default`] (SIGNALS §10 priors) is
//! the fallback for anything it omits. Coins absent from the active universe are skipped — a
//! harmless unused override. The `[ofi_impact]` β block is calibration provenance for a future
//! strategy and is not consumed here.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use base::{Notional, SCALE_DECIMALS, Universe};
use serde::Deserialize;
use signal::SubstrateConfig;

const NS_PER_SEC: u64 = 1_000_000_000;

/// The calibration TOML — only the fields that drive [`SubstrateConfig`]; unknown sections
/// (`[ofi_impact]`, comments) are ignored by serde.
#[derive(Debug, Deserialize)]
pub(crate) struct Calibration {
    #[serde(default)]
    vpin_bucket_usd: BTreeMap<String, i64>,
    multi_level: Option<MultiLevel>,
    sigma_halflife_secs: Option<SigmaHalflives>,
    windows: Option<Windows>,
}

#[derive(Debug, Deserialize)]
struct MultiLevel {
    levels: u8,
    rho: f64,
}

#[derive(Debug, Deserialize)]
struct SigmaHalflives {
    quote: u64,
    risk: u64,
    carry: u64,
}

#[derive(Debug, Deserialize)]
struct Windows {
    vpin_buckets: u8,
    ofi_window_secs: u64,
}

/// Notional (USDC) from an integer-dollar bucket value (TOML integers are `i64`; a bucket fits).
fn notional(usd: i64) -> Notional {
    Notional::from_mantissa(usd as i128 * 10i128.pow(SCALE_DECIMALS))
}

impl Calibration {
    /// Parse the calibration artifact at `path`.
    pub(crate) fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading calibration {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parsing calibration {}", path.display()))
    }

    /// The calibrated VPIN buckets, keyed by coin symbol (notional USDC) — for inspection.
    pub(crate) fn vpin_buckets(&self) -> &BTreeMap<String, i64> {
        &self.vpin_bucket_usd
    }

    /// Build the `SubstrateConfig`: the global priors the file specifies (else the §10 defaults),
    /// then the per-asset VPIN buckets resolved through `universe`. Coins not in the universe are
    /// skipped (their override is simply not applied).
    pub(crate) fn to_substrate_config(&self, universe: &Universe) -> SubstrateConfig {
        let mut config = SubstrateConfig::default();
        if let Some(m) = &self.multi_level {
            config = config.with_levels(m.levels).with_rho(m.rho);
        }
        if let Some(h) = &self.sigma_halflife_secs {
            config = config.with_halflives([
                h.quote * NS_PER_SEC,
                h.risk * NS_PER_SEC,
                h.carry * NS_PER_SEC,
            ]);
        }
        if let Some(w) = &self.windows {
            config = config
                .with_vpin_window(w.vpin_buckets)
                .with_ofi_window(w.ofi_window_secs * NS_PER_SEC);
        }
        for (coin, usd) in &self.vpin_bucket_usd {
            if let Some(asset) = universe.resolve(coin) {
                config = config.with_vpin_bucket(asset, notional(*usd));
            }
        }
        config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{AssetId, Instrument};

    const TOML: &str = r#"
[vpin_bucket_usd]
BTC = 46_411_681
SOL = 3_313_728
DOGE = 1_000_000     # not in the test universe → skipped

[multi_level]
levels = 5
rho = 0.5

[sigma_halflife_secs]
quote = 10
risk = 60
carry = 1800

[windows]
vpin_buckets = 50
ofi_window_secs = 10

[ofi_impact]              # provenance only — ignored by the loader
window_secs = 10
"#;

    /// BTC at index 0, SOL at index 5 (mirroring the real HL meta gaps); no ETH/DOGE.
    fn universe() -> Universe {
        Universe::new(vec![
            Instrument::new(AssetId::new(0), "BTC", 5, 50),
            Instrument::new(AssetId::new(5), "SOL", 2, 20),
        ])
    }

    #[test]
    fn resolves_buckets_by_symbol_and_applies_global_priors() {
        let cal: Calibration = toml::from_str(TOML).unwrap();
        let config = cal.to_substrate_config(&universe());
        // Globals loaded from the file.
        assert_eq!(config.levels(), 5);
        assert_eq!(config.ofi_window(), 10 * NS_PER_SEC);
        assert_eq!(
            config.halflives(),
            [10 * NS_PER_SEC, 60 * NS_PER_SEC, 1800 * NS_PER_SEC]
        );
        // Buckets resolved to the universe's AssetIds (BTC→0, SOL→5), in notional USDC.
        assert_eq!(config.vpin_bucket(AssetId::new(0)), notional(46_411_681));
        assert_eq!(config.vpin_bucket(AssetId::new(5)), notional(3_313_728));
    }

    #[test]
    fn an_unknown_asset_falls_back_to_the_default_bucket() {
        let cal: Calibration = toml::from_str(TOML).unwrap();
        let config = cal.to_substrate_config(&universe());
        let eth = AssetId::new(1); // not in the universe; DOGE never resolved
        assert_eq!(
            config.vpin_bucket(eth),
            SubstrateConfig::default().vpin_bucket(eth)
        );
    }
}
