//! Inbound market + account data source trait. SKETCH (ADR-0004).

use crate::market_event::MarketEvent;

/// Inbound market + account data, normalized to `base` vocabulary. The concrete
/// implementation drives normalized [`MarketEvent`]s toward the ingress ring.
pub trait MarketDataSource {
    /// Pull the next available normalized event, if any. (The eventual hot-path shape
    /// drains into a pre-sized buffer; this single-event form is the Phase-0 sketch.)
    fn poll(&mut self) -> Option<MarketEvent>;
}
