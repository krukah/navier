//! Unit tests in a tree that mirrors the source modules, one file per source module. Tests reach
//! the crate's `pub(crate)` surface only, so the standalone layout costs no visibility.

mod backtest;
mod calibration;
mod resync;
mod spin_loop;
mod trade_config;
