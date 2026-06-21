//! The `faucet` subcommand (operator, testnet): claim the testnet drip — 1,000 mock USDC to the
//! account address. An unsigned `claimDrip` info POST (HYPERLIQUID onboarding), gated by a prior
//! **mainnet** deposit on the same address. The address comes from `--address 0x..` or
//! `$NAVIER_ACCOUNT_ADDRESS`. No key is read; nothing is signed.

use anyhow::{Context, Result, bail};
use hyperliquid::{Network, claim_drip};

/// `navier faucet [testnet|mainnet] [--address 0x..]`. Defaults to testnet (mainnet has no faucet).
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let network = match args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
    {
        Some("mainnet") => Network::Mainnet,
        Some("testnet") | None => Network::Testnet,
        Some(other) => bail!("unknown network {other:?} — expected testnet|mainnet"),
    };
    let address = flag_value(&args, "--address")
        .map(Ok)
        .unwrap_or_else(|| std::env::var("NAVIER_ACCOUNT_ADDRESS"))
        .context("pass --address 0x.. or set NAVIER_ACCOUNT_ADDRESS to the account to fund")?;

    println!(
        "claiming testnet drip for {address} via {}/info …",
        network.rest_url()
    );
    println!("response: {}", claim_drip(network, &address).await?);
    Ok(())
}

/// The value following `flag` in `args`, if present.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
