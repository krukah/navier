//! The `Venue` seam: the async port the cockpit programs against. `app` provides the
//! hyperliquid-backed impl (the only place naming the exchange); tests and offline runs use
//! [`MockVenue`]. The UI is generic over `dyn Venue` and never names a concrete client.

mod dto;
mod mock;

pub use dto::{AccountSnapshot, OrderRequest, OrderTif, Position, RestingOrder};
pub use mock::MockVenue;

use async_trait::async_trait;
use base::Universe;
use std::collections::HashMap;
use venue::VenueError;

/// The read/write surface the cockpit needs from a venue. Reads are on-demand REST snapshots
/// (no live feed — a manual console polls); writes are one-shot signed actions.
#[async_trait]
pub trait Venue: Send + Sync {
    /// The tradable instrument set — drives the coin selector and price/size rounding.
    fn universe(&self) -> &Universe;

    /// Current mid prices by coin (`allMids`), for marketable pricing and mark display.
    async fn mids(&self) -> Result<HashMap<String, f64>, VenueError>;

    /// Authoritative account snapshot — value, margin health, open positions.
    async fn snapshot(&self) -> Result<AccountSnapshot, VenueError>;

    /// The account's resting orders (`openOrders`).
    async fn resting(&self) -> Result<Vec<RestingOrder>, VenueError>;

    /// Submit a validated manual order, returning the raw venue response.
    async fn submit(&self, order: &OrderRequest) -> Result<String, VenueError>;

    /// Cancel a resting order by `(coin, oid)`, returning the raw venue response.
    async fn cancel(&self, coin: &str, oid: u64) -> Result<String, VenueError>;
}
