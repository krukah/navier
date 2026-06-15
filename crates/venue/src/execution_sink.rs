//! Outbound order-action sink trait. SKETCH (ADR-0004).

use crate::error::VenueError;
use crate::order_plan::OrderPlan;

/// Outbound order actions. `hyperliquid` serializes/signs and sends; `sim`
/// simulates matching against the replayed book.
pub trait ExecutionSink {
    /// Submit an `OrderPlan` for execution.
    fn submit(&mut self, plan: &OrderPlan) -> Result<(), VenueError>;
}
