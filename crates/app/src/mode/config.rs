//! The `config` subcommand: load a calibration TOML, resolve its per-asset VPIN buckets against
//! the live HL universe, and print the `SubstrateConfig` the engine `Pipeline` would run with —
//! the calibration-wiring check (there is no live `Pipeline` binary yet; this exercises the
//! loader end-to-end). RESEARCH §1.5.

use anyhow::{Context, Result};

use crate::calibration::Calibration;
use crate::session::{configured_universe, take_network};

/// `navier config [testnet|mainnet] <path>` — load `path`, resolve it against the live universe,
/// and print the resolved `SubstrateConfig`.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, rest) = take_network(args);
    let path = rest
        .into_iter()
        .next()
        .context("usage: navier config [testnet|mainnet] <path>")?;
    let universe = configured_universe(network).await?;
    let calibration = Calibration::load(&path)?;
    let config = calibration.to_substrate_config(&universe);
    println!("{path} → SubstrateConfig (universe {:?})", universe.coins());
    println!(
        "  levels {}  rho {}  vpin_window {}  ofi_window {}ns  halflives {:?}ns",
        config.levels(),
        config.rho(),
        config.vpin_window(),
        config.ofi_window(),
        config.halflives(),
    );
    for coin in calibration.vpin_buckets().keys() {
        match universe.resolve(coin) {
            Some(asset) => println!(
                "  vpin_bucket {coin:<5} (asset {:>2}) = ${:.0}",
                asset.index(),
                config.vpin_bucket(asset).as_f64()
            ),
            None => println!("  vpin_bucket {coin:<5}  — skipped (not in universe)"),
        }
    }
    Ok(())
}
