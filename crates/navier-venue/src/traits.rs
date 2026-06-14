//! The three venue traits the engine and sim depend on. SKETCH (ADR-0004): signatures
//! are illustrative and will be refined when the rings and control plane are wired.

use crate::command::OrderPlan;
use crate::error::VenueError;
use crate::event::{AccountSnapshot, MarketEvent};

/// Inbound market + account data, normalized to `navier-core` vocabulary. The concrete
/// implementation drives normalized [`MarketEvent`]s toward the ingress ring.
pub trait MarketDataSource {
    /// Pull the next available normalized event, if any. (The eventual hot-path shape
    /// drains into a pre-sized buffer; this single-event form is the Phase-0 sketch.)
    fn poll(&mut self) -> Option<MarketEvent>;
}

/// Outbound order actions. `navier-hyperliquid` serializes/signs and sends; `navier-sim`
/// simulates matching against the replayed book.
pub trait ExecutionSink {
    /// Submit an `OrderPlan` for execution.
    fn submit(&mut self, plan: &OrderPlan) -> Result<(), VenueError>;
}

/// Authoritative position/margin/open-order state, queried for reconciliation on every
/// (re)connect.
pub trait AccountState {
    /// Take an authoritative snapshot of account state.
    fn snapshot(&self) -> AccountSnapshot;
}
