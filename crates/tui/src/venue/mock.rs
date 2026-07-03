//! An in-memory [`Venue`] with canned data, so the whole cockpit runs offline — no keys, no
//! network. The default home while building UI, and the fixture for tests.

use super::{AccountSnapshot, OrderRequest, Position, RestingOrder, Venue};
use async_trait::async_trait;
use base::{AssetId, Instrument, Universe};
use std::collections::HashMap;
use venue::VenueError;

/// A stub venue backed by static data. Reads return the canned snapshot; writes echo a fake ack.
pub struct MockVenue {
    universe: Universe,
}

impl Default for MockVenue {
    fn default() -> Self {
        Self::new()
    }
}

impl MockVenue {
    /// Build the mock with a small BTC/ETH/SOL universe.
    pub fn new() -> Self {
        let universe = Universe::new(vec![
            Instrument::builder(AssetId::new(0), "BTC")
                .sz_decimals(5)
                .max_leverage(40)
                .build(),
            Instrument::builder(AssetId::new(1), "ETH")
                .sz_decimals(4)
                .max_leverage(25)
                .build(),
            Instrument::builder(AssetId::new(2), "SOL")
                .sz_decimals(2)
                .max_leverage(20)
                .build(),
        ]);
        Self { universe }
    }
}

#[async_trait]
impl Venue for MockVenue {
    fn universe(&self) -> &Universe {
        &self.universe
    }

    async fn mids(&self) -> Result<HashMap<String, f64>, VenueError> {
        Ok(HashMap::from([
            ("BTC".to_string(), 62_150.0),
            ("ETH".to_string(), 1_578.4),
            ("SOL".to_string(), 142.65),
        ]))
    }

    async fn snapshot(&self) -> Result<AccountSnapshot, VenueError> {
        Ok(AccountSnapshot::new(
            12_840.55,
            0.18,
            vec![Position::new("ETH", -3.66, 1_602.1, -86.2)],
        ))
    }

    async fn resting(&self) -> Result<Vec<RestingOrder>, VenueError> {
        Ok(vec![
            RestingOrder::new("ETH", 1_001),
            RestingOrder::new("ETH", 1_002),
        ])
    }

    async fn submit(&self, order: &OrderRequest) -> Result<String, VenueError> {
        Ok(format!(
            "mock ack: {} {} {} @ {} [{}]",
            if order.is_buy() { "BUY" } else { "SELL" },
            order.sz().as_f64(),
            order.instrument().coin(),
            order.px().as_f64(),
            order.tif().label(),
        ))
    }

    async fn cancel(&self, coin: &str, oid: u64) -> Result<String, VenueError> {
        Ok(format!("mock ack: cancel {coin} #{oid}"))
    }
}
