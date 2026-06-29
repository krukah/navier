//! `base` — the shared domain vocabulary.
//!
//! Root of the crate DAG (see `docs/ARCHITECTURE.md`): zero I/O, no internal
//! dependencies, and the single source of the types every other crate speaks. The
//! same types flow through live, sim, and research, which is the structural basis for
//! the parity invariant (ADR-0003).
//!
//! Vocabulary is grouped into submodules but re-exported flat — callers say `base::Pxx`,
//! never `base::pxx::Pxx`:
//! - [`Pxx`], [`Qty`], [`Notional`] — fixed-point, venue-aware money/size newtypes.
//!   Never `f64` on the order path (CONVENTIONS §1).
//! - [`Side`], [`SignedQty`] — direction and signed inventory.
//! - [`Level`] — one aggregated book rung; [`Exec`] — a trade/fill/order `(price, size)`;
//!   [`Priced`] — the shared read interface over both; [`TargetBook`]/[`TargetLevel`] —
//!   the composed venue-facing book.
//! - [`AssetId`], [`Instrument`], [`Universe`], [`Cloid`], [`Oid`], [`StrategyId`] —
//!   identities and per-instrument venue metadata.
//! - [`Clock`]/[`MonoInstant`] and [`WallClock`]/[`WallMs`] — injectable time, so sim
//!   drives a virtual clock and tests mock it (CONVENTIONS §3).
//! - [`CoreError`] — the crate's typed error.
//!
//! One type per leaf module (CONVENTIONS §10); each group's `mod.rs` is a pure facade
//! re-exporting its leaves, and this file re-exports the groups as the flat vocabulary.

mod book;
mod error;
mod fixed;
mod ident;
mod instrument;
mod margin;
mod notional;
mod pxx;
mod qty;
mod side;
mod time;

#[cfg(test)]
mod tests;

pub use book::*;
pub use error::*;
pub use fixed::*;
pub use ident::*;
pub use instrument::*;
pub use margin::*;
pub use notional::*;
pub use pxx::*;
pub use qty::*;
pub use side::*;
pub use time::*;
