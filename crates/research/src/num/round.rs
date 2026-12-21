//! Presentation rounding for the JSON reports.

/// Round to a fixed number of decimal places.
pub(crate) trait Round {
    /// Rounded to `dp` decimal places.
    fn round_to(self, dp: i32) -> f64;
}

impl Round for f64 {
    fn round_to(self, dp: i32) -> f64 {
        let f = 10f64.powi(dp);
        (self * f).round() / f
    }
}
