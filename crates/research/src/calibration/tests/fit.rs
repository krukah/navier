use super::super::fit::*;
use crate::calibration::Sample;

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

#[test]
fn ofi_impact_is_exact_on_synthetic_line() {
    // Δmid ≡ 2·OFI, rows spaced >1 window apart ⇒ β=2, α=0, R²=1, n=4 (5 samples − seed).
    let step: i64 = 11_000_000_000;
    let ofis = [0.0, 3.0, -1.0, 5.0, 2.0];
    let mut mids = vec![100.0];
    for o in &ofis[1..] {
        mids.push(mids.last().copied().unwrap_or(0.0) + 2.0 * o);
    }
    let samples: Vec<Sample> = (0i64..)
        .zip(mids.iter().zip(&ofis))
        .map(|(k, (&mid, &ofi))| Sample::new("0".into(), k * step, Some(mid), Some(ofi)))
        .collect();
    let fit = Fit::ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
    assert_eq!(fit.n(), 4);
    assert!((fit.beta().unwrap() - 2.0).abs() < 1e-9);
    assert!(fit.intercept().unwrap().abs() < 1e-9);
    assert!((fit.r2().unwrap() - 1.0).abs() < 1e-9);
}

#[test]
fn ofi_impact_over_recorded_signals_is_degenerate() {
    // The 3 ms reference session yields one grid sample ⇒ n < 3 ⇒ no estimate.
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
    let samples = Sample::read(format!("{fixtures}/reference.signals.csv")).unwrap();
    let mut assets: Vec<&str> = samples.iter().map(Sample::asset).collect();
    assets.sort_unstable();
    assets.dedup();
    assert_eq!(assets, ["0"]);
    let fit = Fit::ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
    assert!(fit.n() < 3 && fit.beta().is_none());
}
