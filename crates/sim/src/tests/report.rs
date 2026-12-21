use crate::report::EquityCurve;
use crate::tests::fixture::Fx;

const NS: u64 = EquityCurve::NS_PER_SEC;

#[test]
fn drawdown_is_the_largest_peak_to_trough() {
    // 0 → 10 (peak) → 4 (dd 6) → 7 → 2 (dd from 10 = 8).
    let s = Fx::series(&[(0, 0.0), (1, 10.0), (2, 4.0), (3, 7.0), (4, 2.0)]);
    assert!((EquityCurve::new(&s).max_drawdown() - 8.0).abs() <= 1e-9);
}

#[test]
fn sharpe_is_none_with_too_few_or_flat_returns() {
    assert_eq!(EquityCurve::new(&Fx::series(&[(0, 1.0)])).sharpe().0, None);
    // Flat equity across seconds ⇒ zero variance ⇒ None.
    let flat = Fx::series(&[(0, 5.0), (NS, 5.0), (2 * NS, 5.0)]);
    assert_eq!(EquityCurve::new(&flat).sharpe().0, None);
}

#[test]
fn sharpe_resamples_to_one_point_per_second() {
    // Two samples in second 0 (last wins), then seconds 1 and 2 → grid [1,3,6], returns [2,3].
    let s = Fx::series(&[(0, 0.0), (NS / 2, 1.0), (NS, 3.0), (2 * NS, 6.0)]);
    let (ratio, n) = EquityCurve::new(&s).sharpe();
    assert_eq!(n, 2); // varying returns ⇒ non-zero variance
    assert!(ratio.is_some());
}
