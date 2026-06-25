//! The `clearinghouseState` info query: account margin summary + open positions, for the live
//! trader's observability poll (control plane, never the hot path). Venue strings are parsed to
//! plain `f64` at the edge — these feed Grafana gauges, not the order path.

mod position;
mod state;

pub use position::*;
pub use state::*;
