//! The `probe` subcommand: dump the first few raw WS frames for a channel/coin, for verifying wire
//! shapes against the live venue.

use std::io::Write;

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::command::Command;

/// `navier probe [testnet|mainnet] <channel> <coin>`.
pub(crate) struct Probe;

impl Probe {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let network = args.network();
        let [channel, coin] = args.exactly(Command::Probe, &[])?;
        let frames = hyperliquid::probe_frames(network.ws_url(), channel, coin, 3).await?;
        let mut out = std::io::stdout().lock();
        for frame in frames {
            writeln!(out, "{frame}")?;
        }
        Ok(())
    }
}
