//! The normalized, venue-agnostic DTOs in `base` vocabulary: the inbound [`MarketEvent`]
//! stream, the outbound [`OrderPlan`]/[`OrderAction`]/[`PlaceOrder`] commands, and the
//! [`Trade`]/[`AccountSnapshot`] payloads.

mod account_snapshot;
mod feedback;
mod market_event;
mod order_action;
mod order_plan;
mod place_order;
mod trade;

pub use account_snapshot::*;
pub use feedback::*;
pub use market_event::*;
pub use order_action::*;
pub use order_plan::*;
pub use place_order::*;
pub use trade::*;
