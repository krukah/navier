//! `base` — the shared domain vocabulary: zero I/O, no internal dependencies, root of the crate
//! DAG. The same types flow through live, sim and research, which underpins their parity.
//!
//! Grouped into submodules but re-exported flat: callers say `base::Pxx`, never
//! `base::pxx::Pxx`. Money and size are fixed-point newtypes — never `f64` on the order path.

mod book;
mod cross_margin;
mod error;
mod fixed;
mod ident;
mod instrument;
mod notional;
mod pxx;
mod qty;
mod side;
mod time;

#[cfg(test)]
mod tests;

pub use book::*;
pub use cross_margin::*;
pub use error::*;
pub use fixed::*;
pub use ident::*;
pub use instrument::*;
pub use notional::*;
pub use pxx::*;
pub use qty::*;
pub use side::*;
pub use time::*;
