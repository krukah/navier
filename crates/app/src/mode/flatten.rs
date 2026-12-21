//! The `flatten` subcommand (operator, run once): close an open position with one marketable
//! reduce-only IOC. Unwinds inventory the live loop left stranded, and the taker volume restores
//! address rate-limit budget. Dry-run unless `--submit`; keys come from the environment.

use std::io::Write;

use base::{Cloid, WallClock};
use hyperliquid::{AgentWallet, Tif, account_state, all_mids, place_order};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::clock::SystemWall;
use crate::command::Command;
use crate::env::Env;
use crate::session::Session;
use crate::token::Token;

/// `navier flatten [testnet|mainnet] <coin> [--slippage <frac>] [--submit]`: send an opposing
/// reduce-only IOC sized to the account's `coin` position, priced through the mid by `--slippage`
/// (default 2%) so it crosses.
pub(crate) struct Flatten;

impl Flatten {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let network = session.network();
        let [coin] = args.exactly(Command::Flatten, &["--slippage"])?;
        let coin = coin.to_owned();
        let slippage = args.number("--slippage")?.unwrap_or(0.02);
        let agent_key = Env::AgentKey.read()?;
        let account = Env::AccountAddress.read()?;
        let mut out = std::io::stdout().lock();

        let state = account_state(&session.info_url(), &account).await?;
        let szi = state
            .positions()
            .iter()
            .find(|p| p.coin() == coin)
            .map_or(0.0, hyperliquid::AccountPosition::szi);
        if szi == 0.0 {
            writeln!(out, "no open {coin} position — nothing to flatten")?;
            return Ok(());
        }

        // Short → buy to close; long → sell to close. Size is the absolute position.
        let is_buy = szi < 0.0;
        let size = szi.abs();
        let universe = session.universe_of(std::slice::from_ref(&coin)).await?;
        let instrument = universe
            .instruments()
            .iter()
            .find(|i| i.coin() == coin)
            .ok_or_else(|| AppError::NotListed(coin.as_str().into()))?;
        let mids = all_mids(&session.info_url()).await?;
        let mid = *mids
            .get(&coin)
            .ok_or_else(|| AppError::NoMid(Token::from(coin.as_str())))?;
        // Round away from the mid (buy up, sell down) so the limit still crosses after rounding.
        let px = if is_buy {
            instrument.price(mid * (1.0 + slippage)).up()?
        } else {
            instrument.price(mid * (1.0 - slippage)).down()?
        };
        let sz = instrument.qty(size).nearest()?;

        writeln!(out, "network:  {network:?}")?;
        writeln!(out, "account:  {account}")?;
        writeln!(out, "position: {coin} szi={szi}")?;
        writeln!(
            out,
            "action:   {} {size} {coin} reduce-only IOC @ {} (mid {mid}, {:.1}% slip)",
            if is_buy { "BUY" } else { "SELL" },
            px.as_f64(),
            slippage * 100.0,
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
        let response = place_order(&wallet, network, asset, is_buy, px, sz, true, Tif::Ioc, cloid, nonce).await?;
        writeln!(out, "response: {response}")?;
        Ok(())
    }
}
