//! The signal substrate: per-instrument accumulators folded into [`Features`].

mod asset;
mod config;
mod fold;

pub use config::*;
pub use fold::*;
