//! Outbound order-action sink trait. A sketch.

use crate::dto::OrderPlan;
use crate::error::VenueError;

/// Outbound order actions. `hyperliquid` serializes/signs and sends; `sim`
/// simulates matching against the replayed book.
pub trait ExecutionSink {
    /// Submit an `OrderPlan` for execution.
    fn submit(&mut self, plan: &OrderPlan) -> Result<(), VenueError>;
}
