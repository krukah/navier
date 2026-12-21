use std::collections::HashMap;

use async_trait::async_trait;
use base::{Cloid, Universe, WallClock};
use hyperliquid::{AgentWallet, Network, Tif, account_state, all_mids, cancel_orders, open_orders, place_order};
use tui::{AccountSnapshot, OrderRequest, OrderTif, Position, RestingOrder, Venue};
use venue::VenueError;

use crate::app_error::AppError;
use crate::clock::SystemWall;
use crate::env::Env;
use crate::session::Session;

/// The hyperliquid-backed cockpit [`Venue`]: on-demand REST reads plus signed one-shot writes. Reads
/// need the account address; writes also need the agent key, without which the cockpit is read-only.
pub(crate) struct HlVenue {
    network: Network,
    info_url: String,
    account: String,
    universe: Universe,
    wallet: Option<AgentWallet>,
}

impl HlVenue {
    /// Validate the universe, read the account address, and load the agent key if present.
    pub(crate) async fn connect(session: Session) -> Result<Self, AppError> {
        let network = session.network();
        let universe = session.universe().await?;
        let account = Env::AccountAddress.read()?;
        let wallet = match Env::AgentKey.read() {
            Ok(key) => Some(AgentWallet::from_hex(&key, network)?),
            Err(_) => None,
        };
        Ok(Self {
            network,
            info_url: session.info_url(),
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
        Ok(AccountSnapshot::new(state.account_value(), state.margin_ratio(), positions))
    }

    async fn resting(&self) -> Result<Vec<RestingOrder>, VenueError> {
        let orders = open_orders(&self.info_url, &self.account)
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        Ok(orders.iter().map(|o| RestingOrder::new(o.coin(), o.oid())).collect())
    }

    async fn submit(&self, order: &OrderRequest) -> Result<String, VenueError> {
        let wallet = self.wallet()?;
        let nonce = SystemWall.now_unix_ms().millis();
        let cloid = Cloid::new(u128::from(nonce));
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
