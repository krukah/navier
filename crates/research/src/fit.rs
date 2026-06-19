//! An ordinary-least-squares fit `y = β·x + α` with R² — the per-asset output of the OFI
//! price-impact regression (calibrate.py `_ols`).

/// An OLS result. `beta`/`intercept`/`r2` are `None` for a degenerate fit (fewer than 3
/// points, or no variance in x or y); `n` is the sample count regardless. `r2` is stored raw —
/// callers round at the presentation edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    beta: Option<f64>,
    intercept: Option<f64>,
    r2: Option<f64>,
    n: usize,
}

impl Fit {
    /// Fit `ys = β·xs + α` by OLS. Degenerate when `n < 3` or x/y has no variance.
    pub fn ols(xs: &[f64], ys: &[f64]) -> Self {
        let n = xs.len();
        if n < 3 {
            return Self::degenerate(n);
        }
        let mx = xs.iter().sum::<f64>() / n as f64;
        let my = ys.iter().sum::<f64>() / n as f64;
        let sxx = xs.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
        let syy = ys.iter().map(|y| (y - my).powi(2)).sum::<f64>();
        let sxy = xs
            .iter()
            .zip(ys)
            .map(|(x, y)| (x - mx) * (y - my))
            .sum::<f64>();
        if sxx == 0.0 || syy == 0.0 {
            return Self::degenerate(n);
        }
        let beta = sxy / sxx;
        Self {
            beta: Some(beta),
            intercept: Some(my - beta * mx),
            r2: Some(sxy * sxy / (sxx * syy)),
            n,
        }
    }

    /// A fit with no estimate (too few points, or no variance) — only the count survives.
    pub fn degenerate(n: usize) -> Self {
        Self {
            beta: None,
            intercept: None,
            r2: None,
            n,
        }
    }

    /// The slope `β` (price move per unit net flow), or `None` when degenerate.
    pub fn beta(&self) -> Option<f64> {
        self.beta
    }

    /// The intercept `α`, or `None` when degenerate.
    pub fn intercept(&self) -> Option<f64> {
        self.intercept
    }

    /// The coefficient of determination `R²`, raw and unrounded, or `None` when degenerate.
    pub fn r2(&self) -> Option<f64> {
        self.r2
    }

    /// The sample count `n` — present even for a degenerate fit.
    pub fn n(&self) -> usize {
        self.n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_line_fits_perfectly() {
        let xs = [1.0, 2.0, 3.0, 4.0];
        let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 5.0).collect();
        let fit = Fit::ols(&xs, &ys);
        assert_eq!(fit.n(), 4);
        assert!((fit.beta().unwrap() - 2.0).abs() < 1e-9);
        assert!((fit.intercept().unwrap() - 5.0).abs() < 1e-9);
        assert!((fit.r2().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn too_few_points_is_degenerate() {
        let fit = Fit::ols(&[1.0, 2.0], &[1.0, 2.0]);
        assert_eq!(fit, Fit::degenerate(2));
    }

    #[test]
    fn flat_x_is_degenerate() {
        let fit = Fit::ols(&[3.0, 3.0, 3.0, 3.0], &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(fit.beta(), None);
        assert_eq!(fit.n(), 4);
    }
}
