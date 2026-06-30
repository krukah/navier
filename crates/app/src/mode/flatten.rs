//! The `flatten` subcommand (operator, run once): close an open position with a single marketable
//! reduce-only IOC. Unwinds inventory the live loop left stranded (e.g. after a rate-limit stall),
//! and the taker volume restores address rate-limit budget (HL frees 1 request per USDC traded).
//! Dry-run unless `--submit`. The funded agent key comes from `$NAVIER_AGENT_KEY`, never a CLI arg.

use anyhow::{Context, Result};
use base::{Cloid, WallClock};
use hyperliquid::{AgentWallet, Tif, account_state, all_mids, place_order};

use crate::clock::SystemWall;
use crate::session::{network_universe, take_network};

/// `navier flatten [testnet|mainnet] <coin> [--slippage <frac>] [--submit]`. Reads the account's
/// `coin` position and sends an opposing reduce-only IOC sized to flatten it, priced through the mid
/// by `--slippage` (default `0.02` = 2%) so it crosses. Dry-run unless `--submit`.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, args) = take_network(args);
    let coin = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .context("usage: navier flatten [testnet|mainnet] <coin> [--slippage <frac>] [--submit]")?;
    let slippage = flag_value(&args, "--slippage")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.02_f64);
    let submit = args.iter().any(|a| a == "--submit");

    let agent_key = std::env::var("NAVIER_AGENT_KEY").context(
        "set NAVIER_AGENT_KEY to the approved agent private key (`navier agent --submit`)",
    )?;
    let account = std::env::var("NAVIER_ACCOUNT_ADDRESS")
        .context("set NAVIER_ACCOUNT_ADDRESS to the funded master account address")?;

    let info_url = format!("{}/info", network.rest_url());
    let state = account_state(&info_url, &account).await?;
    let szi = state
        .positions()
        .iter()
        .find(|p| p.coin() == coin)
        .map(|p| p.szi())
        .unwrap_or(0.0);
    if szi == 0.0 {
        println!("no open {coin} position — nothing to flatten");
        return Ok(());
    }

    // Short → buy to close; long → sell to close. Size is the absolute position.
    let is_buy = szi < 0.0;
    let size = szi.abs();
    let universe = network_universe(network, std::slice::from_ref(&coin)).await?;
    let instrument = universe
        .instruments()
        .iter()
        .find(|i| i.coin() == coin)
        .context("coin not in universe")?;
    let mids = all_mids(&info_url).await?;
    let mid = *mids.get(&coin).context("coin mid missing from allMids")?;
    let raw_px = if is_buy {
        mid * (1.0 + slippage)
    } else {
        mid * (1.0 - slippage)
    };
    // Round away from the mid (buy up, sell down) so the limit still crosses after rounding.
    let px = if is_buy {
        instrument.price(raw_px).up()?
    } else {
        instrument.price(raw_px).down()?
    };
    let sz = instrument.qty(size).nearest()?;

    println!("network:  {network:?}");
    println!("account:  {account}");
    println!("position: {coin} szi={szi}");
    println!(
        "action:   {} {size} {coin} reduce-only IOC @ {} (mid {mid}, {:.1}% slip)",
        if is_buy { "BUY" } else { "SELL" },
        px.as_f64(),
        slippage * 100.0,
    );

    if !submit {
        println!(
            "\n(dry run — re-run with --submit to send to {}/exchange)",
            network.rest_url()
        );
        return Ok(());
    }

    let wallet = AgentWallet::from_hex(&agent_key, network)?;
    let nonce = SystemWall.now_unix_ms().millis();
    let cloid = Cloid::new(nonce as u128);
    println!("\nsubmitting to {}/exchange …", network.rest_url());
    let response = place_order(
        &wallet,
        network,
        instrument.asset().index(),
        is_buy,
        px,
        sz,
        true,
        Tif::Ioc,
        cloid,
        nonce,
    )
    .await?;
    println!("response: {response}");
    Ok(())
}

/// The value following `flag` in `args`, if present.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
