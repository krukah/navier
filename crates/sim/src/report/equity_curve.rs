use base::MonoInstant;

use crate::float::Float;

/// A sampled `(time, equity)` series, and the risk statistics read off it.
pub(crate) struct EquityCurve<'series>(&'series [(MonoInstant, f64)]);

impl<'series> EquityCurve<'series> {
    pub(crate) const NS_PER_SEC: u64 = 1_000_000_000;
    const SECS_PER_YEAR: f64 = 365.0 * 24.0 * 3600.0;

    pub(crate) fn new(series: &'series [(MonoInstant, f64)]) -> Self {
        Self(series)
    }

    /// Maximum peak-to-trough decline of the equity series (absolute, in `PnL` units).
    pub(crate) fn max_drawdown(&self) -> f64 {
        let Self(series) = self;
        let mut peak = f64::MIN;
        let mut worst: f64 = 0.0;
        for &(_, e) in *series {
            peak = peak.max(e);
            worst = worst.max(peak - e);
        }
        if worst.is_finite() { worst } else { 0.0 }
    }

    /// Annualized Sharpe on the series resampled to one point per second (last value in each
    /// second), as `(ratio, n_return_periods)`. `None` with too few periods or no variance.
    pub(crate) fn sharpe(&self) -> (Option<f64>, usize) {
        let Self(series) = self;
        let mut grid: Vec<f64> = Vec::new();
        let mut cur_bucket: Option<u64> = None;
        for &(t, e) in *series {
            let bucket = t.nanos() / Self::NS_PER_SEC;
            if cur_bucket == Some(bucket) {
                *grid.last_mut().unwrap() = e;
            } else {
                cur_bucket = Some(bucket);
                grid.push(e);
            }
        }
        let returns = grid.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f64>>();
        let n = returns.len();
        if n < 2 {
            return (None, n);
        }
        let periods = Float::count(n as u64);
        let mean = returns.iter().sum::<f64>() / periods;
        let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (periods - 1.0);
        let std = var.sqrt();
        if std <= 0.0 {
            return (None, n);
        }
        (Some(mean / std * Self::SECS_PER_YEAR.sqrt()), n)
    }
}
