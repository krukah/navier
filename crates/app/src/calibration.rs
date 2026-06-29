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
use signal::{Micro, SubstrateConfig};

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
    microprice: Option<Microprice>,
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

/// The fitted Stoikov microprice `g(I)` tables (SIGNALS §2.3). `horizon_secs` is fit provenance,
/// not consumed; `bins` validates each table's length; `g` holds the per-asset adjustment array
/// (low→high imbalance, in USDC), keyed by coin symbol and resolved through the universe.
#[derive(Debug, Deserialize)]
struct Microprice {
    bins: u8,
    #[serde(default)]
    g: BTreeMap<String, Vec<f64>>,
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
        if let Some(m) = &self.microprice {
            for (coin, g) in &m.g {
                // Skip a malformed table (wrong length) rather than feed a partial anchor — the
                // substrate falls back to weighted-mid for that asset (SIGNALS §2.3 safety).
                match universe.resolve(coin) {
                    Some(asset) if g.len() == m.bins as usize => {
                        config = config.with_microprice(asset, Micro::new(g.clone()));
                    }
                    _ => {}
                }
            }
        }
        config
    }
}

// kept inline: exercises private `notional` and `NS_PER_SEC`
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

[microprice]
horizon_secs = 1
bins = 4
[microprice.g]
BTC = [-2.0, -1.0, 1.0, 2.0]      # 4 bins, resolved → applied
SOL = [0.0, 1.0]                  # wrong length (≠ bins) → skipped, weighted-mid fallback
DOGE = [-1.0, 0.0, 0.0, 1.0]      # not in the universe → skipped
"#;

    /// BTC at index 0, SOL at index 5 (mirroring the real HL meta gaps); no ETH/DOGE.
    fn universe() -> Universe {
        Universe::new(vec![
            Instrument::builder(AssetId::new(0), "BTC")
                .sz_decimals(5)
                .max_leverage(50)
                .build(),
            Instrument::builder(AssetId::new(5), "SOL")
                .sz_decimals(2)
                .max_leverage(20)
                .build(),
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
        // BTC's 4-bin g(I) table is applied; SOL's wrong-length table is skipped (fallback).
        let btc = config.microprice(AssetId::new(0)).unwrap();
        assert_eq!(btc.adjust(0.1), Some(-2.0)); // bin 0
        assert_eq!(btc.adjust(0.9), Some(2.0)); // bin 3
        assert!(config.microprice(AssetId::new(5)).is_none());
    }
}
