//! The CLI run-modes — one module per subcommand, each a single entry point dispatched from
//! `main`. `tape`/`record`/`probe`/`config` are live (drive the venue); `replay`/`signals`/
//! `backtest` are offline (read a journal or the archive); `agent` is the operator's
//! one-shot agent-wallet authorization (dry-run unless `--submit`); `faucet` claims the testnet
//! drip; `trade` is the live loop.

pub(crate) mod agent;
pub(crate) mod backtest;
pub(crate) mod config;
pub(crate) mod faucet;
pub(crate) mod flatten;
pub(crate) mod order;
pub(crate) mod probe;
pub(crate) mod record;
pub(crate) mod replay;
pub(crate) mod signals;
pub(crate) mod tape;
pub(crate) mod trade;
pub(crate) mod tui;
