//! `signal` — composable feature computation over book/trade/funding streams (microprice, OFI,
//! CVD, VPIN, σ, funding), producing the read-only [`Snapshot`]. Signal definitions are the parity
//! contract: one Rust definition shared by live, `sim` replay, and `research`. Allocation-free on
//! the hot path; depends only on `base` and `book`. See `docs/SIGNALS.md`.

mod features;
mod funding;
mod signals;
mod snapshot;
mod stats;
mod substrate;
mod units;

#[cfg(test)]
mod tests;

pub use features::*;
pub use funding::*;
pub use signals::*;
pub use snapshot::*;
pub use stats::*;
pub use substrate::*;
