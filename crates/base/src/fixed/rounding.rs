//! Rounding policy for resolving raw values onto representable points.

/// How to resolve a raw value that falls between two representable points.
///
/// Maker quoting rounds passively (a bid down, an ask up) so a quote never rounds *through*
/// the spread. `Nearest` is for non-directional conversions.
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

    /// Round `x` to `decimals` decimal places (negative rounds left of the point).
    pub(crate) fn to_decimals(self, x: f64, decimals: i32) -> f64 {
        let factor = 10f64.powi(decimals);
        self.apply(x * factor) / factor
    }

    /// Round `x` to at most `sig_figs` significant figures.
    pub(crate) fn to_sig_figs(self, x: f64, sig_figs: u32) -> f64 {
        if x == 0.0 {
            return 0.0;
        }
        let decimals = i32::try_from(sig_figs)
            .unwrap_or(i32::MAX)
            .saturating_sub(1 + Self::magnitude(x));
        self.to_decimals(x, decimals)
    }

    /// The base-10 exponent of `x`'s leading digit (`x` finite and non-zero).
    #[allow(clippy::cast_possible_truncation, reason = "log10 of a finite f64 lies within ±400")]
    fn magnitude(x: f64) -> i32 {
        x.abs().log10().floor() as i32
    }
}
