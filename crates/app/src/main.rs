//! `app` — composition root and binaries.
//!
//! Injects a concrete `venue` implementation into the engine and owns config, CLI, and
//! process lifecycle. The **only** crate that depends on `hyperliquid` (ADR-0001).
//!
//! Phase-1 binaries: `tape` (live read→ring→engine, rendered), `record` (capture the feed
//! to a journal), `replay` (read a journal back). The instrument set is validated against
//! the HL `meta` universe at startup (ADR-0005).
//!
//! This file is the CLI surface only — argument dispatch and `usage`. The run-modes live in
//! [`mode`] (one module each), shared wiring in [`session`], the OS clock adapters in
//! [`clock`], and config loading in [`calibration`].

mod calibration;
mod clock;
mod mode;
mod session;
mod trade_config;

#[cfg(test)]
mod tests;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    // Structured logging for every subcommand (to stderr, so stdout stays clean for data
    // output). Live subcommands additionally serve the Prometheus endpoint (CONVENTIONS §5,
    // docs/OBSERVABILITY.md). The guard is held for the process lifetime.
    let telemetry = vitals::Guard::init(vitals::Config::logs_only());
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("tape") => mode::tape::run(args.collect()).await,
        Some("record") => mode::record::run(args.collect()).await,
        Some("replay") => match args.next() {
            Some(path) => mode::replay::run(path),
            None => usage(),
        },
        Some("signals") => match (args.next(), args.next()) {
            (Some(path), Some(out)) => mode::signals::run(path, out),
            _ => usage(),
        },
        Some("archive") => match (args.next(), args.next()) {
            (Some(dir), Some(out)) => mode::signals::archive(dir, out),
            _ => usage(),
        },
        Some("probe") => mode::probe::run(args.collect()).await,
        Some("config") => mode::config::run(args.collect()).await,
        Some("backtest") => mode::backtest::run(args.collect()).await,
        Some("agent") => mode::agent::run(args.collect()).await,
        Some("faucet") => mode::faucet::run(args.collect()).await,
        Some("order") => mode::order::run(args.collect()).await,
        Some("flatten") => mode::flatten::run(args.collect()).await,
        Some("trade") => mode::trade::run(args.collect()).await,
        Some("tui") => mode::tui::run(args.collect()).await,
        _ => usage(),
    }
    .map(|()| std::mem::drop(telemetry))
}

fn usage() -> Result<()> {
    eprintln!("{USAGE}");
    Ok(())
}

const USAGE: &str = "navier — usage (network defaults to testnet; pass mainnet to opt in):\n  navier tape [testnet|mainnet] [secs]            live tape via read→ring→engine\n  navier record [testnet|mainnet] <file> [secs]  record the live feed to a journal\n  navier replay <file>         read a journal back and verify every frame\n  navier signals <file> <csv>  replay a journal → signal-output CSV (calibration input)\n  navier archive <dir> <csv>  replay the l2Book archive → signal-output CSV\n  navier config [testnet|mainnet] <toml>         load a calibration TOML → resolved SubstrateConfig (against live meta)\n  navier backtest [testnet|mainnet] <journal> [--fills maker|taker] [--out csv]  replay a journal through the full pipeline → P&L\n  navier agent [testnet|mainnet] [--name N] [--agent-address 0x..] [--submit]  authorize an agent wallet ($NAVIER_MASTER_KEY; mints one unless --agent-address; dry-run unless --submit)\n  navier faucet [testnet] [--address 0x..]  claim the testnet drip → 1,000 mock USDC ($NAVIER_ACCOUNT_ADDRESS unless --address)\n  navier order [testnet|mainnet] <coin> <buy|sell> <size> [--px L] [--alo] [--reduce-only] [--submit]  one manual order ($NAVIER_AGENT_KEY; IOC taker by default; dry-run unless --submit)\n  navier flatten [testnet|mainnet] <coin> [--slippage F] [--submit]  close a position with a marketable reduce-only IOC ($NAVIER_AGENT_KEY + $NAVIER_ACCOUNT_ADDRESS; dry-run unless --submit)\n  navier trade [testnet|mainnet] [--config config/trade.toml]  LIVE loop: read→engine→sign→send ($NAVIER_AGENT_KEY + $NAVIER_ACCOUNT_ADDRESS; places real orders)\n  navier tui [testnet|mainnet] [--mock]  interactive manual-execution cockpit ($NAVIER_ACCOUNT_ADDRESS to read, +$NAVIER_AGENT_KEY to trade; --mock runs offline)";
