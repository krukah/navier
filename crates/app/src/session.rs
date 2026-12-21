//! Live-session wiring shared by the binaries. Endpoints are always derived from [`Network`]
//! (never hardcoded), so every subcommand reaches testnet and mainnet the same way.

use std::net::SocketAddr;

use base::Universe;
use hyperliquid::Network;
use venue::MarketEvent;

use crate::app_error::AppError;
use crate::clock::{MonoClock, SystemWall};

/// The default perps the read-only live subcommands follow.
pub(crate) const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];

/// One live session against a [`Network`].
#[derive(Clone, Copy)]
pub(crate) struct Session {
    network: Network,
}

impl Session {
    pub(crate) fn new(network: Network) -> Self {
        Self { network }
    }

    pub(crate) fn network(self) -> Network {
        self.network
    }

    /// The REST `info` endpoint.
    pub(crate) fn info_url(self) -> String {
        format!("{}/info", self.network.rest_url())
    }

    /// The Prometheus scrape address the live subcommands serve `/metrics` on:
    /// `NAVIER_METRICS_ADDR` (host:port) or the default `127.0.0.1:9100`.
    pub(crate) fn metrics_addr() -> SocketAddr {
        std::env::var("NAVIER_METRICS_ADDR")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 9100)))
    }

    /// The default [`COINS`], validated against this network's `meta` perp list. Asset indices are
    /// network-specific, so the universe must be built against the network in use.
    pub(crate) async fn universe(self) -> Result<Universe, AppError> {
        self.universe_from(&COINS).await
    }

    /// As [`Session::universe`], but with an explicit `coins` set.
    pub(crate) async fn universe_of(self, coins: &[String]) -> Result<Universe, AppError> {
        let coins = coins.iter().map(String::as_str).collect::<Vec<_>>();
        self.universe_from(&coins).await
    }

    async fn universe_from(self, coins: &[&str]) -> Result<Universe, AppError> {
        let meta = hyperliquid::fetch_universe(&self.info_url()).await?;
        let selected = coins
            .iter()
            .map(|coin| {
                meta.iter()
                    .find(|i| i.coin() == *coin)
                    .cloned()
                    .ok_or_else(|| AppError::NotListed((*coin).into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Universe::new(selected))
    }

    /// Spawn the WS reader, subscribing `universe`'s coins and pushing normalized events to `sink`.
    pub(crate) fn spawn_reader<S>(self, universe: Universe, sink: S)
    where
        S: FnMut(MarketEvent) + Send + 'static,
    {
        tokio::spawn(async move {
            let coins = universe.coins();
            let resolve = move |coin: &str| universe.resolve(coin);
            hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, sink)
                .run(self.network.ws_url(), &coins)
                .await;
        });
    }
}
