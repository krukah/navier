//! The in-memory matching venue for backtests: tracks our own resting orders and fills them
//! against the replayed public trade tape, with no-look-ahead action latency.

mod kind;
mod resting_sim;
mod sim;

pub use kind::*;
pub use sim::*;
