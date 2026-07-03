//! The `tui` subcommand (operator, interactive): launch the terminal cockpit for manual execution.
//! This is the composition root's only job here — build the hyperliquid-backed [`Venue`] and hand
//! it to the UI crate, which knows nothing about the exchange. `--mock` runs the whole cockpit
//! offline (no keys, no network) against canned data.
//!
//! Reads (`allMids`/account/`openOrders`) need `$NAVIER_ACCOUNT_ADDRESS`; submitting/cancelling
//! additionally needs `$NAVIER_AGENT_KEY` (absent → the cockpit is read-only).

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use async_trait::async_trait;
use base::{Cloid, Universe, WallClock};
use hyperliquid::{
    AgentWallet, Network, Tif, account_state, all_mids, cancel_orders, open_orders, place_order,
};
use tui::{AccountSnapshot, MockVenue, OrderRequest, OrderTif, Position, RestingOrder, Venue};
use venue::VenueError;

use crate::clock::SystemWall;
use crate::session::{configured_universe, take_network};

/// `navier tui [testnet|mainnet] [--mock]`. Opens the cockpit against the network's REST venue,
/// or against an in-memory mock with `--mock`.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, args) = take_network(args);
    if args.iter().any(|a| a == "--mock") {
        return tui::run(Arc::new(MockVenue::new()))
            .await
            .map_err(|e| anyhow!(e.to_string()));
    }
    let venue = HlVenue::connect(network).await?;
    tui::run(Arc::new(venue))
        .await
        .map_err(|e| anyhow!(e.to_string()))
}

/// The hyperliquid-backed [`Venue`]: on-demand REST reads plus signed one-shot writes. The only
/// type in the cockpit path that names the exchange (CONVENTIONS §2).
struct HlVenue {
    network: Network,
    info_url: String,
    account: String,
    universe: Universe,
    /// Present when `$NAVIER_AGENT_KEY` is set — its absence makes the cockpit read-only.
    wallet: Option<AgentWallet>,
}

impl HlVenue {
    /// Build the venue for `network`: validate the universe, read the account address, and load the
    /// agent key if present.
    async fn connect(network: Network) -> Result<Self> {
        let info_url = format!("{}/info", network.rest_url());
        let universe = configured_universe(network).await?;
        let account = std::env::var("NAVIER_ACCOUNT_ADDRESS")
            .context("set NAVIER_ACCOUNT_ADDRESS to the funded master account address")?;
        let wallet = match std::env::var("NAVIER_AGENT_KEY") {
            Ok(key) => Some(AgentWallet::from_hex(&key, network)?),
            Err(_) => None,
        };
        Ok(Self {
            network,
            info_url,
            account,
            universe,
            wallet,
        })
    }

    /// The signing wallet, or a `Rejected` error naming the missing key (read-only mode).
    fn wallet(&self) -> Result<&AgentWallet, VenueError> {
        self.wallet
            .as_ref()
            .ok_or_else(|| VenueError::Rejected("read-only: set NAVIER_AGENT_KEY to trade".into()))
    }
}

#[async_trait]
impl Venue for HlVenue {
    fn universe(&self) -> &Universe {
        &self.universe
    }

    async fn mids(&self) -> Result<HashMap<String, f64>, VenueError> {
        all_mids(&self.info_url)
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))
    }

    async fn snapshot(&self) -> Result<AccountSnapshot, VenueError> {
        let state = account_state(&self.info_url, &self.account)
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        let positions = state
            .positions()
            .iter()
            .map(|p| Position::new(p.coin(), p.szi(), p.entry_px(), p.unrealized_pnl()))
            .collect();
        Ok(AccountSnapshot::new(
            state.account_value(),
            state.margin_ratio(),
            positions,
        ))
    }

    async fn resting(&self) -> Result<Vec<RestingOrder>, VenueError> {
        let orders = open_orders(&self.info_url, &self.account)
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        Ok(orders
            .iter()
            .map(|o| RestingOrder::new(o.coin(), o.oid()))
            .collect())
    }

    async fn submit(&self, order: &OrderRequest) -> Result<String, VenueError> {
        let wallet = self.wallet()?;
        let nonce = SystemWall.now_unix_ms().millis();
        let cloid = Cloid::new(nonce as u128);
        let tif = match order.tif() {
            OrderTif::Alo => Tif::Alo,
            OrderTif::Ioc => Tif::Ioc,
            OrderTif::Gtc => Tif::Gtc,
        };
        place_order(
            wallet,
            self.network,
            order.instrument().asset().index(),
            order.is_buy(),
            order.px(),
            order.sz(),
            order.reduce_only(),
            tif,
            cloid,
            nonce,
        )
        .await
    }

    async fn cancel(&self, coin: &str, oid: u64) -> Result<String, VenueError> {
        let wallet = self.wallet()?;
        let asset = self
            .universe
            .resolve(coin)
            .ok_or_else(|| VenueError::Rejected(format!("{coin} not in universe")))?
            .index();
        let nonce = SystemWall.now_unix_ms().millis();
        cancel_orders(wallet, self.network, &[(asset, oid)], nonce).await
    }
}
