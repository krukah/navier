//! Live-session wiring shared by the binaries: the venue endpoints, the validated universe,
//! the spawned WS reader, and the Prometheus scrape address.

use anyhow::{Result, anyhow};
use base::Universe;
use hyperliquid::Network;
use venue::MarketEvent;

use crate::clock::MonoClock;
use crate::clock::SystemWall;

pub(crate) const HL_WS: &str = "wss://api.hyperliquid.xyz/ws";
const HL_INFO: &str = "https://api.hyperliquid.xyz/info";
pub(crate) const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];

/// The Prometheus scrape address the live subcommands serve `/metrics` on:
/// `NAVIER_METRICS_ADDR` (host:port) or the default `127.0.0.1:9100`.
pub(crate) fn metrics_addr() -> std::net::SocketAddr {
    std::env::var("NAVIER_METRICS_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::net::SocketAddr::from(([127, 0, 0, 1], 9100)))
}

/// Build the session universe: fetch the HL `meta` perp list and validate the configured
/// coins against it (ADR-0005). Fails fast if a configured coin is not listed.
pub(crate) async fn configured_universe() -> Result<Universe> {
    universe_from(HL_INFO, &COINS).await
}

/// As [`configured_universe`], but against `network`'s `info` endpoint and an explicit `coins` set
/// (from `config/trade.toml`) — asset indices are network-specific, so the live `trade` loop must
/// validate against the network it trades on.
pub(crate) async fn network_universe(network: Network, coins: &[String]) -> Result<Universe> {
    let coins: Vec<&str> = coins.iter().map(String::as_str).collect();
    universe_from(&format!("{}/info", network.rest_url()), &coins).await
}

async fn universe_from(info: &str, coins: &[&str]) -> Result<Universe> {
    let meta = hyperliquid::fetch_universe(info).await?;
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

/// Spawn the WS reader on the control plane, resolving and subscribing `universe`'s coins
/// and pushing normalized events to `sink`.
pub(crate) fn spawn_reader<S>(universe: Universe, sink: S)
where
    S: FnMut(MarketEvent) + Send + 'static,
{
    tokio::spawn(async move {
        let coins = universe.coins();
        let resolve = move |coin: &str| universe.resolve(coin);
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, sink)
            .run(HL_WS, &coins)
            .await;
    });
}
