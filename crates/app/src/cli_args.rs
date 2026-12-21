use hyperliquid::Network;

use crate::app_error::AppError;
use crate::command::Command;

/// The arguments after the subcommand name.
pub(crate) struct CliArgs(Vec<String>);

impl CliArgs {
    pub(crate) fn new(args: Vec<String>) -> Self {
        Self(args)
    }

    /// Remove an optional `testnet`/`mainnet` keyword and return the network. Mainnet is always
    /// opt-in, so no subcommand can silently hit it.
    pub(crate) fn network(&mut self) -> hyperliquid::Network {
        let Self(args) = self;
        match args.iter().position(|a| a == "mainnet" || a == "testnet") {
            Some(i) if args.remove(i) == "mainnet" => Network::Mainnet,
            _ => Network::Testnet,
        }
    }

    /// Whether the bare switch `flag` (e.g. `--submit`) is present.
    pub(crate) fn has(&self, flag: &str) -> bool {
        let Self(args) = self;
        args.iter().any(|a| a == flag)
    }

    /// The value following `flag`, if present.
    pub(crate) fn flag(&self, flag: &str) -> Option<&str> {
        let Self(args) = self;
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }

    /// As [`CliArgs::flag`], parsed as a number.
    pub(crate) fn number(&self, flag: &str) -> Result<Option<f64>, AppError> {
        self.flag(flag)
            .map(|value| value.parse().map_err(|_| AppError::NotANumber(value.into())))
            .transpose()
    }

    /// The positional arguments: everything that is neither a `--flag` nor the value of one of the
    /// `valued` flags.
    pub(crate) fn positional(&self, valued: &[&str]) -> Vec<&str> {
        let Self(args) = self;
        let mut out = Vec::new();
        let mut skip = false;
        for arg in args {
            if std::mem::take(&mut skip) {
                continue;
            }
            if arg.starts_with("--") {
                skip = valued.contains(&arg.as_str());
            } else {
                out.push(arg.as_str());
            }
        }
        out
    }

    /// The `N` leading positionals, or the subcommand's usage error.
    pub(crate) fn exactly<const N: usize>(&self, command: Command, valued: &[&str]) -> Result<[&str; N], AppError> {
        <[&str; N]>::try_from(self.positional(valued)).map_err(|_| AppError::Usage(command))
    }

    pub(crate) fn into_inner(self) -> Vec<String> {
        let Self(args) = self;
        args
    }
}
