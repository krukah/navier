//! The crate-level typed error (CONVENTIONS §2: library crates return `thiserror`
//! errors, never `anyhow`, never stringly-typed errors across a boundary).

/// Errors produced when constructing `navier-core` value types from raw math.
///
/// These are the type-level guards that make venue rounding rules and the `$10`
/// min-notional *unrepresentable-when-wrong* rather than asserted at the wire
/// (CONVENTIONS §1).
#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum CoreError {
    /// A price was not finite, or was not strictly positive.
    #[error("price must be finite and strictly positive, got {0}")]
    InvalidPrice(f64),

    /// A quantity was not finite, or was not strictly positive.
    #[error("quantity must be finite and strictly positive, got {0}")]
    InvalidQty(f64),

    /// An order's notional fell below the venue minimum.
    #[error("order notional ${got:.4} is below the ${min:.2} venue minimum")]
    BelowMinNotional {
        /// The computed notional, in quote currency (USD).
        got: f64,
        /// The enforced minimum, in quote currency (USD).
        min: f64,
    },

    /// A venue decimal string could not be parsed exactly into a fixed-point mantissa
    /// (malformed, too many fractional digits, or out of range).
    #[error("malformed decimal string: {0:?}")]
    MalformedDecimal(String),
}
