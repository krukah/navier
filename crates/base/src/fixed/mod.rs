//! Shared fixed-point machinery: the mantissa scale, parsing and `f64` views, and the
//! [`Rounding`] policy. Only [`Rounding`] and [`SCALE_DECIMALS`] are public vocabulary.

mod mantissa;
mod rounding;
mod scale;

pub use rounding::*;
pub use scale::*;

pub(crate) use mantissa::Mantissa;
