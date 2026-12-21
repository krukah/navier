//! The crate-level typed error.

/// Errors produced when constructing `base` value types from raw math.
///
/// These guards make venue rounding rules and the `$10` min-notional unrepresentable-when-wrong
/// rather than asserted at the wire.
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

    /// A venue decimal string held something other than digits around one point.
    #[error("malformed decimal string")]
    MalformedDecimal,

    /// A venue decimal string carried more fractional digits than the mantissa holds.
    #[error("decimal string has {digits} fractional digits; the mantissa holds 8")]
    ExcessDecimals {
        /// The fractional digits the string carried.
        digits: usize,
    },

    /// A venue decimal string's value does not fit the mantissa.
    #[error("decimal string overflows the fixed-point mantissa")]
    DecimalOverflow,
}
