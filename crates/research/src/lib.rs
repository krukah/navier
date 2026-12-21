//! `research` — the offline Rust research layer: reads recorded data and fits the parameters
//! the strategies consume. It decodes the tier-1 journal via the canonical `record` decoder and
//! reads the `navier signals` CSV; it never recomputes hot-path accumulators. The heavy
//! columnar/DB deps are quarantined in this leaf, which `app` does not depend on.

mod calibration;
mod cli;
mod data;
pub mod microprice;
mod num;
mod research_error;
pub mod viz;

pub use calibration::*;
pub use cli::*;
pub use data::*;
pub use research_error::*;
