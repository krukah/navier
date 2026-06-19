//! The volatility-estimator seam (SIGNALS §6.1, §10).

/// A volatility estimator: folds log-returns into a variance estimate (SIGNALS §6.1). A seam,
/// not a fixed formula — [`EwmaVol`](crate::EwmaVol) (time-aware EWMA) is the default, but a
/// realized-vol or range-based (Garman–Klass) estimator is a drop-in behind this interface.
pub trait VolEstimator {
    /// Fold one mid log-return observed over `dt` nanoseconds into the estimate.
    fn update(&mut self, log_return: f64, dt: u64);

    /// The current variance of log-returns (`σ²` in return space; the caller scales to price).
    fn variance(&self) -> f64;
}
