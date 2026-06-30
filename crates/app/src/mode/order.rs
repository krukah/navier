//! The `order` subcommand (operator, run once): place a single order outside the engine. The live
//! quoting path is `Alo`-only; this is the manual-execution primitive that can also take liquidity
//! (`--ioc`, the default) — for unwinding, testing, or freeing rate-limit budget. Dry-run unless
//! `--submit`. The funded agent key comes from `$NAVIER_AGENT_KEY`, never a CLI arg.

use anyhow::{Context, Result, bail};
use base::{Cloid, WallClock};
use hyperliquid::{AgentWallet, Tif, all_mids, place_order};

use crate::clock::SystemWall;
use crate::session::{network_universe, take_network};

/// `navier order [testnet|mainnet] <coin> <buy|sell> <size> [--px <limit>] [--alo] [--reduce-only]
/// [--slippage <frac>] [--submit]`. Without `--px`, a marketable price is derived from the mid
/// (crossed by `--slippage`, default `0.02`). Default TIF is `Ioc` (taker); `--alo` posts a maker
/// order instead. Dry-run unless `--submit`.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, args) = take_network(args);
    let positional: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [coin, side, size] = positional.as_slice() else {
        bail!(
            "usage: navier order [testnet|mainnet] <coin> <buy|sell> <size> [--px <limit>] [--alo] [--reduce-only] [--submit]"
        );
    };
    let coin = (*coin).clone();
    let is_buy = match side.to_lowercase().as_str() {
        "buy" | "b" => true,
        "sell" | "a" | "s" => false,
        other => bail!("unknown side {other:?} — expected buy|sell"),
    };
    let size: f64 = size.parse().context("size must be a number")?;
    let reduce_only = args.iter().any(|a| a == "--reduce-only");
    let tif = if args.iter().any(|a| a == "--alo") {
        Tif::Alo
    } else {
        Tif::Ioc
    };
    let slippage = flag_value(&args, "--slippage")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.02_f64);
    let submit = args.iter().any(|a| a == "--submit");

    let agent_key = std::env::var("NAVIER_AGENT_KEY").context(
        "set NAVIER_AGENT_KEY to the approved agent private key (`navier agent --submit`)",
    )?;

    let info_url = format!("{}/info", network.rest_url());
    let universe = network_universe(network, std::slice::from_ref(&coin)).await?;
    let instrument = universe
        .instruments()
        .iter()
        .find(|i| i.coin() == coin)
        .context("coin not in universe")?;

    // Use the explicit limit when given; otherwise cross the mid by `slippage` for a marketable IOC.
    let raw_px = match flag_value(&args, "--px") {
        Some(px) => px.parse().context("--px must be a number")?,
        None => {
            let mid = *all_mids(&info_url)
                .await?
                .get(&coin)
                .context("coin mid missing from allMids")?;
            if is_buy {
                mid * (1.0 + slippage)
            } else {
                mid * (1.0 - slippage)
            }
        }
    };
    // Round away from the cross (buy up, sell down) so a marketable limit still crosses.
    let px = if is_buy {
        instrument.price(raw_px).up()?
    } else {
        instrument.price(raw_px).down()?
    };
    let sz = instrument.qty(size).nearest()?;

    println!("network:  {network:?}");
    println!(
        "action:   {} {size} {coin} {}{} @ {}",
        if is_buy { "BUY" } else { "SELL" },
        if reduce_only { "reduce-only " } else { "" },
        match tif {
            Tif::Ioc => "IOC",
            Tif::Alo => "ALO",
            Tif::Gtc => "GTC",
        },
        px.as_f64(),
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
        reduce_only,
        tif,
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
