//! `sim`: the event-driven simulator. Replays recorded data through the same `signal` /
//! `strategy` / `risk` / `oms` paths used live, via an in-memory venue and a virtual clock.
//! [`JournalSource`] replays a journal, [`SimVenue`] fills against the recorded tape under the
//! cost models ([`MakerFill`], [`Fees`], [`Funding`], [`Latency`]), and [`Replay`] is the
//! parity harness whose [`FeatureRow`] trajectory live and sim runs must agree on.

mod account;
mod float;
mod ledger;
mod model;
mod replay;
mod report;
mod venue;

#[cfg(test)]
mod tests;

pub use ledger::*;
pub use model::*;
pub use replay::*;
pub use report::*;
pub use venue::*;
