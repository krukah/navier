//! `navier-venue` — the venue abstraction.
//!
//! Pure traits + normalized DTOs, all in `navier-core` vocabulary. The engine and the
//! simulator program against *these* (`MarketDataSource`, `ExecutionSink`,
//! `AccountState`) and never against a concrete exchange; `navier-hyperliquid` and
//! `navier-sim` implement them, and only `navier-app` selects which (ADR-0001,
//! ARCHITECTURE "Venue abstraction"). Nothing here knows Hyperliquid exists.
//!
//! Everything below is a **SKETCH** (ADR-0004): the shapes are illustrative, not
//! field-level binding, and will be refined when the read/write paths land in Phases
//! 1 and 3.

mod command;
mod error;
mod event;
mod traits;

pub use command::{OrderAction, OrderPlan, PlaceOrder};
pub use error::VenueError;
pub use event::{AccountSnapshot, BookLevel, MarketEvent, Trade};
pub use traits::{AccountState, ExecutionSink, MarketDataSource};
