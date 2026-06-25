//! The in-memory matching venue for backtests (RESEARCH §2–3): tracks our own resting orders
//! and fills them against the replayed public trade tape, with no-look-ahead action latency.

mod kind;
mod sim;

pub use kind::*;
pub use sim::*;
