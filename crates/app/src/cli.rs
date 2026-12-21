use std::io::Write;

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::command::Command;

/// The `navier` command line: a subcommand name and its arguments.
pub(crate) struct Cli {
    command: Option<Command>,
    args: CliArgs,
}

impl Cli {
    pub(crate) fn from_env() -> Self {
        let mut args = std::env::args().skip(1);
        let command = args.next().as_deref().and_then(Command::parse);
        Self {
            command,
            args: CliArgs::new(args.collect()),
        }
    }

    /// Run the subcommand, or print the usage when none was recognized.
    pub(crate) async fn run(self) -> Result<(), AppError> {
        let Self { command, args } = self;
        match command {
            Some(command) => command.run(args).await,
            None => Self::usage(),
        }
    }

    fn usage() -> Result<(), AppError> {
        let mut err = std::io::stderr().lock();
        writeln!(err, "navier — usage (network defaults to testnet; pass mainnet to opt in):")?;
        for command in Command::ALL {
            writeln!(err, "  {}", command.usage())?;
        }
        Ok(())
    }
}
