//! `base` — the shared domain vocabulary.
//!
//! Root of the crate DAG (see `docs/ARCHITECTURE.md`): zero I/O, no internal
//! dependencies, and the single source of the types every other crate speaks. The
//! same types flow through live, sim, and research, which is the structural basis for
//! the parity invariant (ADR-0003).
//!
//! What lives here:
//! - [`Price`], [`Qty`], [`Notional`] — fixed-point, venue-aware money/size newtypes.
//!   Never `f64` on the order path (CONVENTIONS §1).
//! - [`Side`], [`SignedQty`] — direction and signed inventory.
//! - [`Level`] — one aggregated book rung; [`Exec`] — a trade/fill/order `(price, size)`.
//! - [`Priced`] — the shared price/size read interface over `Exec` and `Level`.
//! - [`AssetId`], [`Instrument`], [`Cloid`], [`Oid`], [`StrategyId`] — identities and
//!   per-instrument venue metadata.
//! - [`Clock`] / [`WallClock`] — injectable time, so sim drives a virtual clock and
//!   tests mock it (CONVENTIONS §3).
//! - [`CoreError`] — the crate's typed error.
//!
//! One type per module (CONVENTIONS §10); this file is the table of contents that
//! re-exports them as the flat crate vocabulary.

mod asset_id;
mod clock;
mod cloid;
mod error;
mod exec;
mod instrument;
mod level;
mod manual_clock;
mod mono_instant;
mod notional;
mod oid;
mod price;
mod price_quote;
mod priced;
mod qty;
mod qty_quote;
mod rounding;
mod scale;
mod side;
mod signed_qty;
mod strategy_id;
mod target_book;
mod target_level;
mod universe;
mod wall_clock;
mod wall_ms;

pub use asset_id::AssetId;
pub use clock::Clock;
pub use cloid::Cloid;
pub use error::CoreError;
pub use exec::Exec;
pub use instrument::{Instrument, MAX_DECIMALS, MAX_SIG_FIGS};
pub use level::Level;
pub use manual_clock::ManualClock;
pub use mono_instant::MonoInstant;
pub use notional::{MIN_NOTIONAL_USD, Notional};
pub use oid::Oid;
pub use price::Price;
pub use price_quote::PriceQuote;
pub use priced::Priced;
pub use qty::Qty;
pub use qty_quote::QtyQuote;
pub use rounding::Rounding;
pub use scale::SCALE_DECIMALS;
pub use side::Side;
pub use signed_qty::SignedQty;
pub use strategy_id::StrategyId;
pub use target_book::TargetBook;
pub use target_level::TargetLevel;
pub use universe::Universe;
pub use wall_clock::WallClock;
pub use wall_ms::WallMs;
