//! The `order` subcommand (operator, run once): place a single order outside the engine. The live
//! quoting path is `Alo`-only; this manual primitive can also take liquidity (IOC, the default) for
//! unwinding, testing, or freeing rate-limit budget. Dry-run unless `--submit`.

use std::io::Write;

use base::{Cloid, WallClock};
use hyperliquid::{AgentWallet, Tif, all_mids, place_order};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::clock::SystemWall;
use crate::command::Command;
use crate::env::Env;
use crate::session::Session;

/// `navier order [testnet|mainnet] <coin> <buy|sell> <size> [--px <limit>] [--slippage <frac>]
/// [--alo] [--reduce-only] [--submit]`. Without `--px`, a marketable price crosses the mid by
/// `--slippage` (default 2%).
pub(crate) struct Order;

impl Order {
    const VALUED: [&str; 2] = ["--px", "--slippage"];

    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let network = session.network();
        let [coin, side, size] = args.exactly(Command::Order, &Self::VALUED)?;
        let coin = coin.to_owned();
        let is_buy = match side.to_lowercase().as_str() {
            "buy" | "b" => true,
            "sell" | "a" | "s" => false,
            _ => return Err(AppError::UnknownSide(side.into())),
        };
        let size: f64 = size.parse().map_err(|_| AppError::NotANumber(size.into()))?;
        let reduce_only = args.has("--reduce-only");
        let tif = if args.has("--alo") { Tif::Alo } else { Tif::Ioc };
        let slippage = args.number("--slippage")?.unwrap_or(0.02);
        let agent_key = Env::AgentKey.read()?;

        let universe = session.universe_of(std::slice::from_ref(&coin)).await?;
        let instrument = universe
            .instruments()
            .iter()
            .find(|i| i.coin() == coin)
            .ok_or_else(|| AppError::NotListed(coin.as_str().into()))?;
        let raw_px = if let Some(px) = args.number("--px")? {
            px
        } else {
            let mids = all_mids(&session.info_url()).await?;
            let mid = *mids.get(&coin).ok_or_else(|| AppError::NoMid(coin.as_str().into()))?;
            if is_buy { mid * (1.0 + slippage) } else { mid * (1.0 - slippage) }
        };
        // Round away from the cross (buy up, sell down) so a marketable limit still crosses.
        let px = if is_buy {
            instrument.price(raw_px).up()?
        } else {
            instrument.price(raw_px).down()?
        };
        let sz = instrument.qty(size).nearest()?;

        let mut out = std::io::stdout().lock();
        writeln!(out, "network:  {network:?}")?;
        writeln!(
            out,
            "action:   {} {size} {coin} {}{} @ {}",
            if is_buy { "BUY" } else { "SELL" },
            if reduce_only { "reduce-only " } else { "" },
            match tif {
                Tif::Ioc => "IOC",
                Tif::Alo => "ALO",
                Tif::Gtc => "GTC",
            },
            px.as_f64(),
        )?;
        if !args.has("--submit") {
            writeln!(out, "\n(dry run — re-run with --submit to send to {}/exchange)", network.rest_url())?;
            return Ok(());
        }

        let wallet = AgentWallet::from_hex(&agent_key, network)?;
        let nonce = SystemWall.now_unix_ms().millis();
        let cloid = Cloid::new(u128::from(nonce));
        writeln!(out, "\nsubmitting to {}/exchange …", network.rest_url())?;
        let asset = instrument.asset().index();
        let response = place_order(&wallet, network, asset, is_buy, px, sz, reduce_only, tif, cloid, nonce).await?;
        writeln!(out, "response: {response}")?;
        Ok(())
    }
}
