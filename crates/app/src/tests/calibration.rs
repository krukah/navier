use base::{AssetId, Instrument, Universe};
use signal::SubstrateConfig;

use crate::calibration::Calibration;

const TOML: &str = r"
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
";

/// The parsed [`TOML`] and the universe it resolves against.
struct Fixture;

impl Fixture {
    fn calibration() -> Calibration {
        toml::from_str(TOML).unwrap()
    }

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
}

#[test]
fn resolves_buckets_by_symbol_and_applies_global_priors() {
    let config = Fixture::calibration().to_substrate_config(&Fixture::universe());
    let ns = Calibration::NS_PER_SEC;
    assert_eq!(config.levels(), 5);
    assert_eq!(config.ofi_window(), 10 * ns);
    assert_eq!(config.halflives(), [10 * ns, 60 * ns, 1800 * ns]);
    // Buckets resolved to the universe's AssetIds (BTC→0, SOL→5), in notional USDC.
    assert_eq!(config.vpin_bucket(AssetId::new(0)), Calibration::bucket(46_411_681));
    assert_eq!(config.vpin_bucket(AssetId::new(5)), Calibration::bucket(3_313_728));
    // BTC's 4-bin g(I) table is applied; SOL's wrong-length table is skipped (fallback).
    let btc = config.microprice(AssetId::new(0)).unwrap();
    assert_eq!(btc.adjust(0.1), Some(-2.0));
    assert_eq!(btc.adjust(0.9), Some(2.0));
    assert!(config.microprice(AssetId::new(5)).is_none());
}

#[test]
fn an_unknown_asset_falls_back_to_the_default_bucket() {
    let config = Fixture::calibration().to_substrate_config(&Fixture::universe());
    let eth = AssetId::new(1); // not in the universe; DOGE never resolved
    assert_eq!(config.vpin_bucket(eth), SubstrateConfig::default().vpin_bucket(eth));
}
