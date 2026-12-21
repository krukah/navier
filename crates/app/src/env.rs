use crate::app_error::AppError;

/// The secrets and identities read from the environment, never the CLI (so they stay out of shell
/// history and the process list).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Env {
    MasterKey,
    AgentKey,
    AccountAddress,
}

impl Env {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::MasterKey => "NAVIER_MASTER_KEY",
            Self::AgentKey => "NAVIER_AGENT_KEY",
            Self::AccountAddress => "NAVIER_ACCOUNT_ADDRESS",
        }
    }

    pub(crate) fn purpose(self) -> &'static str {
        match self {
            Self::MasterKey => "the funded master private key (0x-hex)",
            Self::AgentKey => "the approved agent private key (`navier agent --submit`)",
            Self::AccountAddress => "the funded master account address",
        }
    }

    pub(crate) fn read(self) -> Result<String, AppError> {
        std::env::var(self.name()).map_err(|source| AppError::MissingEnv { var: self, source })
    }
}
