use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::mode::{Agent, Backtest, Config, Faucet, Flatten, Order, Probe, Record, Replay, Signals, Tape, Trade, Tui};

/// One `navier` subcommand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    Tape,
    Record,
    Replay,
    Signals,
    Archive,
    Config,
    Backtest,
    Agent,
    Faucet,
    Order,
    Flatten,
    Trade,
    Tui,
    Probe,
}

impl Command {
    pub(crate) const ALL: [Self; 14] = [
        Self::Tape,
        Self::Record,
        Self::Replay,
        Self::Signals,
        Self::Archive,
        Self::Config,
        Self::Backtest,
        Self::Agent,
        Self::Faucet,
        Self::Order,
        Self::Flatten,
        Self::Trade,
        Self::Tui,
        Self::Probe,
    ];

    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.name() == name)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Tape => "tape",
            Self::Record => "record",
            Self::Replay => "replay",
            Self::Signals => "signals",
            Self::Archive => "archive",
            Self::Config => "config",
            Self::Backtest => "backtest",
            Self::Agent => "agent",
            Self::Faucet => "faucet",
            Self::Order => "order",
            Self::Flatten => "flatten",
            Self::Trade => "trade",
            Self::Tui => "tui",
            Self::Probe => "probe",
        }
    }

    /// The synopsis and a one-line summary.
    pub(crate) fn usage(self) -> &'static str {
        match self {
            Self::Tape => "navier tape [testnet|mainnet] [secs]  live tape via read→ring→engine",
            Self::Record => "navier record [testnet|mainnet] <file> [secs]  record the live feed to a journal",
            Self::Replay => "navier replay <file>  read a journal back and verify every frame",
            Self::Signals => "navier signals <file> <csv>  replay a journal → signal-output CSV (calibration input)",
            Self::Archive => "navier archive <dir> <csv>  replay the l2Book archive → signal-output CSV",
            Self::Config => {
                "navier config [testnet|mainnet] <toml>  load a calibration TOML → resolved SubstrateConfig (against live meta)"
            }
            Self::Backtest => {
                "navier backtest [testnet|mainnet] <journal> [--fills maker|taker] [--out csv] [--collateral usd]  replay a journal through the full pipeline → P&L"
            }
            Self::Agent => {
                "navier agent [testnet|mainnet] [--name N] [--agent-address 0x..] [--submit]  authorize an agent wallet ($NAVIER_MASTER_KEY; mints one unless --agent-address; dry-run unless --submit)"
            }
            Self::Faucet => {
                "navier faucet [testnet] [--address 0x..]  claim the testnet drip → 1,000 mock USDC ($NAVIER_ACCOUNT_ADDRESS unless --address)"
            }
            Self::Order => {
                "navier order [testnet|mainnet] <coin> <buy|sell> <size> [--px L] [--slippage F] [--alo] [--reduce-only] [--submit]  one manual order ($NAVIER_AGENT_KEY; IOC taker by default; dry-run unless --submit)"
            }
            Self::Flatten => {
                "navier flatten [testnet|mainnet] <coin> [--slippage F] [--submit]  close a position with a marketable reduce-only IOC ($NAVIER_AGENT_KEY + $NAVIER_ACCOUNT_ADDRESS; dry-run unless --submit)"
            }
            Self::Trade => {
                "navier trade [testnet|mainnet] [--config config/trade.toml]  LIVE loop: read→engine→sign→send ($NAVIER_AGENT_KEY + $NAVIER_ACCOUNT_ADDRESS; places real orders)"
            }
            Self::Tui => {
                "navier tui [testnet|mainnet] [--mock]  interactive manual-execution cockpit ($NAVIER_ACCOUNT_ADDRESS to read, +$NAVIER_AGENT_KEY to trade; --mock runs offline)"
            }
            Self::Probe => "navier probe [testnet|mainnet] <channel> <coin>  dump the first raw WS frames of a channel",
        }
    }

    pub(crate) async fn run(self, args: CliArgs) -> Result<(), AppError> {
        match self {
            Self::Tape => Tape::run(args).await,
            Self::Record => Record::run(args).await,
            Self::Replay => Replay::run(&args),
            Self::Signals => Signals::replay(&args),
            Self::Archive => Signals::archive(&args),
            Self::Config => Config::run(args).await,
            Self::Backtest => Backtest::run(args).await,
            Self::Agent => Agent::run(args).await,
            Self::Faucet => Faucet::run(args).await,
            Self::Order => Order::run(args).await,
            Self::Flatten => Flatten::run(args).await,
            Self::Trade => Trade::run(args).await,
            Self::Tui => Tui::run(args).await,
            Self::Probe => Probe::run(args).await,
        }
    }
}
