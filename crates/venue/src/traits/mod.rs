//! The venue abstraction seams the engine and sim program against: [`MarketDataSource`]
//! (inbound feed), [`ExecutionSink`] (outbound commands), [`AccountState`] (positions /
//! balances). Implemented by `hyperliquid` and `sim`; only `app` selects which.

mod account_state;
mod execution_sink;
mod market_data_source;

pub use account_state::*;
pub use execution_sink::*;
pub use market_data_source::*;
