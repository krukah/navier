//! Live-session wiring shared by the binaries: network selection, the validated universe, the
//! spawned WS reader, and the Prometheus scrape address. Endpoints are **always** derived from
//! [`Network`] (never hardcoded), so every subcommand reaches testnet and mainnet the same way.

use anyhow::{Result, anyhow};
use base::Universe;
use hyperliquid::Network;
use venue::MarketEvent;

use crate::clock::MonoClock;
use crate::clock::SystemWall;

pub(crate) const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];

/// Pull an optional `testnet`/`mainnet` keyword out of the positional args, returning the
/// resolved network and the remaining args (the keyword removed, flags and other positionals
/// untouched). Default is **testnet** — mainnet is always opt-in, the same rule `trade` uses, so
/// no subcommand can silently hit mainnet. Endpoints come from the [`Network`], giving
/// testnet/mainnet parity for free.
pub(crate) fn take_network(mut args: Vec<String>) -> (Network, Vec<String>) {
    match args.iter().position(|a| a == "mainnet" || a == "testnet") {
        Some(i) => {
            let network = if args.remove(i) == "mainnet" {
                Network::Mainnet
            } else {
                Network::Testnet
            };
            (network, args)
        }
        None => (Network::Testnet, args),
    }
}

/// The Prometheus scrape address the live subcommands serve `/metrics` on:
/// `NAVIER_METRICS_ADDR` (host:port) or the default `127.0.0.1:9100`.
pub(crate) fn metrics_addr() -> std::net::SocketAddr {
    std::env::var("NAVIER_METRICS_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::net::SocketAddr::from(([127, 0, 0, 1], 9100)))
}

/// Build the session universe for `network`: fetch its `meta` perp list and validate the default
/// [`COINS`] against it (ADR-0005). Asset indices are network-specific, so the universe must be
/// built against the network being used.
pub(crate) async fn configured_universe(network: Network) -> Result<Universe> {
    universe_from(network, &COINS).await
}

/// As [`configured_universe`], but with an explicit `coins` set (from `config/trade.toml`) — the
/// live `trade` loop validates the configured universe against the network it trades on.
pub(crate) async fn network_universe(network: Network, coins: &[String]) -> Result<Universe> {
    let coins: Vec<&str> = coins.iter().map(String::as_str).collect();
    universe_from(network, &coins).await
}

async fn universe_from(network: Network, coins: &[&str]) -> Result<Universe> {
    let info = format!("{}/info", network.rest_url());
    let meta = hyperliquid::fetch_universe(&info).await?;
    let selected = coins
        .iter()
        .map(|coin| {
            meta.iter()
                .find(|i| i.coin() == *coin)
                .cloned()
                .ok_or_else(|| anyhow!("{coin} not in HL meta universe"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Universe::new(selected))
}

/// Spawn the WS reader on `network`'s ws endpoint, resolving and subscribing `universe`'s coins
/// and pushing normalized events to `sink`.
pub(crate) fn spawn_reader<S>(network: Network, universe: Universe, sink: S)
where
    S: FnMut(MarketEvent) + Send + 'static,
{
    tokio::spawn(async move {
        let coins = universe.coins();
        let resolve = move |coin: &str| universe.resolve(coin);
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, sink)
            .run(network.ws_url(), &coins)
            .await;
    });
}
