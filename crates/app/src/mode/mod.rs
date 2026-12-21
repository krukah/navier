//! The CLI run-modes, one per subcommand. `tape`/`record`/`probe`/`config` drive the live venue;
//! `replay`/`signals`/`backtest` are offline; `agent`/`faucet`/`order`/`flatten` are one-shot
//! operator actions; `trade` is the live loop and `tui` the manual cockpit.

mod agent;
mod backtest;
mod config;
mod faucet;
mod flatten;
mod hl_venue;
mod order;
mod probe;
mod record;
mod replay;
mod signals;
mod tape;
mod trade;
mod tui;

pub(crate) use agent::*;
pub(crate) use backtest::*;
pub(crate) use config::*;
pub(crate) use faucet::*;
pub(crate) use flatten::*;
pub(crate) use order::*;
pub(crate) use probe::*;
pub(crate) use record::*;
pub(crate) use replay::*;
pub(crate) use signals::*;
pub(crate) use tape::*;
pub(crate) use trade::*;
pub(crate) use tui::*;
