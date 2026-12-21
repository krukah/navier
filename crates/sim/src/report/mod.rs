//! The backtest P&L summary: a plain report DTO with a human-readable `Display`.

mod asset;
mod equity_curve;
mod summary;

pub use asset::*;
pub(crate) use equity_curve::*;
pub use summary::*;
