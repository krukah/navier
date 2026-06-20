//! Shared fixed-point machinery: the mantissa [`SCALE_DECIMALS`]/parsing and the
//! [`Rounding`] policy the `Pxx`/`Qty`/`Notional` constructors apply. Internal to `base`;
//! only [`Rounding`] and [`SCALE_DECIMALS`] are public vocabulary.

mod rounding;
mod scale;

pub use rounding::Rounding;
pub use scale::SCALE_DECIMALS;

pub(crate) use rounding::{round_to_decimals, round_to_sig_figs};
pub(crate) use scale::{SCALE, SCALE_I128, parse_scaled};
