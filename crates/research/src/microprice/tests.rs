use super::series::*;
use super::sweep::*;

#[test]
fn forward_drift_sweep_buckets_and_means() {
    // Four ticks 1s apart; mid rises $1/s; imbalance pinned at 0.95 (top bin); g_sub = 0.5.
    let s = NS_PER_SEC;
    let t = [0, s, 2 * s, 3 * s];
    let mid = [100.0, 101.0, 102.0, 103.0];
    let imb = [0.95, 0.95, 0.95, 0.95];
    let gsub = [0.5, 0.5, 0.5, 0.5];
    let fit = Sweep::new(&t, &mid, &imb, &gsub, &[s]);
    let top = N_BINS - 1;
    assert!((fit.g_sub_mean(top).unwrap() - 0.5).abs() < 1e-9);
    assert!((fit.dm_mean(0, top).unwrap() - 1.0).abs() < 1e-9); // forward 1s drift is +1.0
    assert_eq!(fit.count(0), 0); // empty low bins
    assert_eq!(fit.count(top), 4);
}
