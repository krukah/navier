//! Error normalizing a parsed frame into core types.

use std::num::{ParseFloatError, ParseIntError};

use base::CoreError;

/// Errors normalizing a parsed frame into core types.
#[derive(thiserror::Error, Debug)]
pub enum NormalizeError {
    /// A `px`/`sz` string was not an exact, valid decimal.
    #[error(transparent)]
    Decimal(#[from] CoreError),

    /// A trade `side` was neither `"B"` nor `"A"`.
    // lint:allow(stringly-error) the offending wire token is itself the value; no richer type exists
    #[error("unknown trade side {0:?}")]
    UnknownSide(String),

    /// A funding rate was not a parseable number.
    #[error("malformed funding rate: {0}")]
    Funding(#[source] ParseFloatError),

    /// A fill fee was not a parseable number.
    #[error("malformed fee: {0}")]
    Fee(#[source] ParseFloatError),

    /// A `cloid` was not valid `0x`-prefixed 128-bit hex.
    #[error("invalid cloid: {0}")]
    Cloid(#[from] ParseIntError),
}
