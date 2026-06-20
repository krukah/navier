//! The standard-normal [`CDF`] — the default bulk-volume classifier (SIGNALS §10).

use std::f64::consts::PI;

use crate::stats::CDF;

/// The standard-normal CDF `Φ`, the default bulk-volume-classification distribution
/// (Easley–López de Prado–O'Hara 2012). Evaluated via the Abramowitz–Stegun 26.2.17 rational
/// approximation (`|error| < 7.5e-8`) so it needs no `erf` from std and stays deterministic
/// across platforms (parity).
#[derive(Clone, Copy, Debug, Default)]
pub struct Normal;

impl CDF for Normal {
    fn cdf(&self, x: f64) -> f64 {
        const B: [f64; 5] = [
            0.319381530,
            -0.356563782,
            1.781477937,
            -1.821255978,
            1.330274429,
        ];
        const P: f64 = 0.2316419;
        let t = 1.0 / (1.0 + P * x.abs());
        let pdf = (-0.5 * x.powi(2)).exp() / (2.0 * PI).sqrt();
        let poly = t * (B[0] + t * (B[1] + t * (B[2] + t * (B[3] + t * B[4]))));
        if x.is_sign_negative() {
            pdf * poly
        } else {
            1.0 - pdf * poly
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_known_values_and_is_symmetric() {
        let n = Normal;
        assert!((n.cdf(0.0) - 0.5).abs() <= 1e-9);
        assert!((n.cdf(1.0) - 0.841_344_746).abs() <= 1e-6);
        assert!((n.cdf(-1.0) - (1.0 - n.cdf(1.0))).abs() <= 1e-9); // Φ(−x) = 1 − Φ(x)
        assert!(n.cdf(8.0) > 0.999_999);
        assert!(n.cdf(-8.0) < 0.000_001);
    }
}
