//! The `config` subcommand: load a calibration TOML, resolve it against the live HL universe, and
//! print the `SubstrateConfig` the engine `Pipeline` would run with — the calibration-wiring check.

use std::io::Write;

use crate::app_error::AppError;
use crate::calibration::Calibration;
use crate::cli_args::CliArgs;
use crate::command::Command;
use crate::session::Session;

/// `navier config [testnet|mainnet] <path>`.
pub(crate) struct Config;

impl Config {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let [path] = args.exactly(Command::Config, &[])?;
        let universe = session.universe().await?;
        let calibration = Calibration::load(path)?;
        let config = calibration.to_substrate_config(&universe);
        let mut out = std::io::stdout().lock();
        writeln!(out, "{path} → SubstrateConfig (universe {:?})", universe.coins())?;
        writeln!(
            out,
            "  levels {}  rho {}  vpin_window {}  ofi_window {}ns  halflives {:?}ns",
            config.levels(),
            config.rho(),
            config.vpin_window(),
            config.ofi_window(),
            config.halflives(),
        )?;
        for coin in calibration.vpin_buckets().keys() {
            match universe.resolve(coin) {
                Some(asset) => writeln!(
                    out,
                    "  vpin_bucket {coin:<5} (asset {:>2}) = ${:.0}",
                    asset.index(),
                    config.vpin_bucket(asset).as_f64()
                )?,
                None => writeln!(out, "  vpin_bucket {coin:<5}  — skipped (not in universe)")?,
            }
        }
        Ok(())
    }
}
