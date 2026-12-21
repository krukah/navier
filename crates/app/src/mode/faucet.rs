//! The `faucet` subcommand (operator, testnet): claim the testnet drip of 1,000 mock USDC. An
//! unsigned `claimDrip` info POST, gated by a prior mainnet deposit on the same address. No key is
//! read; nothing is signed.

use std::io::Write;

use hyperliquid::Info;

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::env::Env;

/// `navier faucet [testnet|mainnet] [--address 0x..]`; the address defaults to the environment's.
pub(crate) struct Faucet;

impl Faucet {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let network = args.network();
        let address = match args.flag("--address") {
            Some(address) => address.to_owned(),
            None => Env::AccountAddress.read()?,
        };
        let mut out = std::io::stdout().lock();
        writeln!(out, "claiming testnet drip for {address} via {}/info …", network.rest_url())?;
        writeln!(out, "response: {}", Info::new(network).claim_drip(&address).await?)?;
        Ok(())
    }
}
