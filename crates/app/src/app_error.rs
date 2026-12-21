use std::fmt;
use std::path::PathBuf;

use crate::command::Command;
use crate::env::Env;
use crate::token::Token;

/// Why a subcommand stopped. Every failure the binary can report, each carrying its typed cause.
#[derive(thiserror::Error)]
pub(crate) enum AppError {
    #[error("usage: {}", .0.usage())]
    Usage(Command),
    #[error("set {} to {}", .var.name(), .var.purpose())]
    MissingEnv { var: Env, source: std::env::VarError },
    #[error("unknown {} flag {flag}", .command.name())]
    UnknownFlag { command: Command, flag: Token },
    #[error("unknown side {0} (expected buy|sell)")]
    UnknownSide(Token),
    #[error("unknown --fills {0} (expected maker|taker)")]
    UnknownFills(Token),
    #[error("expected a number, got {0}")]
    NotANumber(Token),
    #[error("{0} is not in the HL meta universe")]
    NotListed(Token),
    #[error("allMids has no mid for {0}")]
    NoMid(Token),
    #[error("frame (tag {0}) failed to decode: journal corrupt or format drift")]
    CorruptFrame(u8),
    #[error("cannot read {}: {source}", .path.display())]
    Read { path: PathBuf, source: std::io::Error },
    #[error("cannot create {}: {source}", .path.display())]
    Create { path: PathBuf, source: std::io::Error },
    #[error("cannot parse {}: {source}", .path.display())]
    Parse { path: PathBuf, source: toml::de::Error },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Meta(#[from] hyperliquid::MetaError),
    #[error(transparent)]
    Ws(#[from] hyperliquid::WsError),
    #[error(transparent)]
    Sign(#[from] hyperliquid::SignError),
    #[error(transparent)]
    Venue(#[from] venue::VenueError),
    #[error(transparent)]
    Record(#[from] record::RecordError),
    #[error(transparent)]
    Core(#[from] base::CoreError),
    #[error(transparent)]
    Tui(#[from] tui::TuiError),
}

// `fn main` prints a returned error with `Debug`; show the message instead.
impl fmt::Debug for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
