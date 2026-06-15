//! `venue` — the venue abstraction.
//!
//! Pure traits + normalized DTOs, all in `base` vocabulary. The engine and the
//! simulator program against *these* (`MarketDataSource`, `ExecutionSink`,
//! `AccountState`) and never against a concrete exchange; `hyperliquid` and
//! `sim` implement them, and only `app` selects which (ADR-0001,
//! ARCHITECTURE "Venue abstraction"). Nothing here knows Hyperliquid exists.
//!
//! Everything below is a **SKETCH** (ADR-0004): the shapes are illustrative, not
//! field-level binding, and will be refined when the read/write paths land in Phases
//! 1 and 3.

mod account_snapshot;
mod account_state;
mod error;
mod execution_sink;
mod market_data_source;
mod market_event;
mod order_action;
mod order_plan;
mod place_order;
mod trade;

pub use account_snapshot::AccountSnapshot;
pub use account_state::AccountState;
pub use error::VenueError;
pub use execution_sink::ExecutionSink;
pub use market_data_source::MarketDataSource;
pub use market_event::MarketEvent;
pub use order_action::OrderAction;
pub use order_plan::OrderPlan;
pub use place_order::PlaceOrder;
pub use trade::Trade;
