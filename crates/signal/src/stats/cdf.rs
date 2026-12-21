//! The distribution seam for bulk-volume classification.

/// A cumulative distribution function — the seam VPIN's bulk-volume classifier samples to
/// split a volume bucket into buy/sell. A trait, not a hard-coded constant, so
/// the distribution is swappable: [`Normal`](crate::Normal) is the default
/// (Easley–López de Prado–O'Hara 2012); a Student-`t(df)` impl is a drop-in future tunable.
pub trait CDF {
    /// `P(X ≤ x)` for a zero-mean, unit-scale variate (the argument is already standardized).
    fn cdf(&self, x: f64) -> f64;
}
