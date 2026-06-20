use base::{AssetId, Instrument, Universe};
use signal::SubstrateConfig;

use crate::calibration::Calibration;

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
fn an_unknown_asset_falls_back_to_the_default_bucket() {
    let cal: Calibration = toml::from_str(TOML).unwrap();
    let config = cal.to_substrate_config(&universe());
    let eth = AssetId::new(1); // not in the universe; DOGE never resolved
    assert_eq!(
        config.vpin_bucket(eth),
        SubstrateConfig::default().vpin_bucket(eth)
    );
}
