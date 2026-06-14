//! `navier-core` — the shared domain vocabulary.
//!
//! Root of the crate DAG (see `docs/ARCHITECTURE.md`): zero I/O, no `navier-*`
//! dependencies, and the single source of the types every other crate speaks. The
//! same types flow through live, sim, and research, which is the structural basis for
//! the parity invariant (ADR-0003).
//!
//! What lives here:
//! - [`Price`], [`Qty`], [`Notional`] — fixed-point, venue-aware money/size newtypes.
//!   Never `f64` on the order path (CONVENTIONS §1).
//! - [`Side`], [`SignedQty`] — direction and signed inventory.
//! - [`Level`] — one aggregated `(price, size)` rung, shared by book and venue.
//! - [`AssetId`], [`Instrument`], [`Cloid`], [`Oid`], [`StrategyId`] — identities and
//!   per-instrument venue metadata.
//! - [`Clock`] / [`WallClock`] — injectable time, so sim drives a virtual clock and
//!   tests mock it (CONVENTIONS §3).
//! - [`CoreError`] — the crate's typed error.
//!
//! This is a table of contents only; logic lives in the modules (CONVENTIONS §0).

mod error;
mod ids;
mod instrument;
mod level;
mod money;
mod side;
mod time;

pub use error::CoreError;
pub use ids::{AssetId, Cloid, Oid, StrategyId};
pub use instrument::{Instrument, MAX_DECIMALS, MAX_SIG_FIGS};
pub use level::Level;
pub use money::{MIN_NOTIONAL_USD, Notional, Price, Qty, Rounding, SCALE_DECIMALS};
pub use side::{Side, SignedQty};
pub use time::{Clock, ManualClock, MonoInstant, WallClock, WallMs};
