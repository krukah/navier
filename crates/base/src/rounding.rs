//! Rounding policy for resolving raw values onto representable points, plus the decimal-
//! and significant-figure rounding the money constructors apply.

/// How to resolve a raw value that falls between two representable points.
///
/// Maker quoting uses *passive* rounding (a bid rounds down, an ask rounds up) so a
/// quote is never rounded *through* the spread; the caller picks the direction per
/// side. `Nearest` is for non-directional conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// Round to the nearest representable value (ties away from zero).
    Nearest,
    /// Round toward negative infinity (down).
    Down,
    /// Round toward positive infinity (up).
    Up,
}

impl Rounding {
    fn apply(self, x: f64) -> f64 {
        match self {
            Rounding::Nearest => x.round(),
            Rounding::Down => x.floor(),
            Rounding::Up => x.ceil(),
        }
    }
}

/// Round `x` to `decimals` decimal places (which may be negative, e.g. rounding to the
/// nearest thousand) under `mode`.
pub(crate) fn round_to_decimals(x: f64, decimals: i32, mode: Rounding) -> f64 {
    let factor = 10f64.powi(decimals);
    mode.apply(x * factor) / factor
}

/// Round `x` to at most `sig_figs` significant figures under `mode`.
pub(crate) fn round_to_sig_figs(x: f64, sig_figs: u32, mode: Rounding) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = sig_figs as i32 - 1 - magnitude;
    round_to_decimals(x, decimals, mode)
}
