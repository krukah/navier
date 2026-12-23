//! `navier`: the composition root. Injects the concrete `hyperliquid` venue into the engine and
//! owns config, CLI, and process lifecycle; the only crate that depends on `hyperliquid`.
//!
//! The run-modes live in `mode` (one per subcommand), shared live wiring in `session`, the OS
//! clock adapters in `clock`, and config loading in `calibration` and `trade_config`.

mod app_error;
mod calibration;
mod cli;
mod cli_args;
mod clock;
mod command;
mod env;
mod from_decimal;
mod mode;
mod session;
mod token;
mod trade_config;

#[cfg(test)]
mod tests;

pub use app_error::AppError;
pub use cli::Cli;
