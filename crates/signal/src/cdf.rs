//! The distribution seam for bulk-volume classification (SIGNALS §5.3, §10).

/// A cumulative distribution function — the seam VPIN's bulk-volume classifier samples to
/// split a volume bucket into buy/sell (SIGNALS §5.3). A trait, not a hard-coded constant, so
/// the distribution is swappable: [`StandardNormal`](crate::StandardNormal) is the default
/// (Easley–López de Prado–O'Hara 2012); a Student-`t(df)` impl is a drop-in future tunable.
pub trait CDF {
    /// `P(X ≤ x)` for a zero-mean, unit-scale variate (the argument is already standardized).
    fn cdf(&self, x: f64) -> f64;
}
