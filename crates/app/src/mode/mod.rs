//! The CLI run-modes — one module per subcommand, each a single entry point dispatched from
//! `main`. `tape`/`record`/`probe`/`config` are live (drive the venue); `replay`/`signals`/
//! `backtest` are offline (read a journal or the archive).

pub(crate) mod backtest;
pub(crate) mod config;
pub(crate) mod probe;
pub(crate) mod record;
pub(crate) mod replay;
pub(crate) mod signals;
pub(crate) mod tape;
