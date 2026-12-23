use super::super::microprice::*;
use crate::microprice::N_BINS;
use crate::microprice::Series;

const S: i64 = 1_000_000_000;

impl Series {
    /// A series of `(t 1s apart, mid, imbalance)` rows; `gsub` is unused by the fit.
    fn synthetic(mid: &[f64], imb: &[f64]) -> Self {
        let cols = (0i64..)
            .zip(mid.iter().zip(imb))
            .map(|(k, (m, i))| format!("{},0,{m},{i},{m}", k * S))
            .collect::<Vec<_>>()
            .join("\n");
        let csv = format!("t_mono,asset,mid,imbalance,microprice\n{cols}\n");
        let dir = std::env::temp_dir().join(format!("micro_fit_{}", mid.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.csv");
        std::fs::write(&path, csv).unwrap();
        Series::load(&path).unwrap().remove("0").unwrap()
    }
}

#[test]
fn antisymmetric_drift_fits_folded_table() {
    // Bin 9 precedes +1 moves and bin 0 precedes −1, so g[9] = ½(1 − (−1)) = 1 and g[0] = −1.
    // The last row has no forward sample; the unpaired middle bins stay None.
    let mid = [0.0, 1.0, 2.0, 1.0, 0.0];
    let imb = [0.95, 0.95, 0.05, 0.05, 0.95];
    let m = Micro::fit(&Series::synthetic(&mid, &imb).sweep(&[S]));
    assert_eq!(m.g()[N_BINS - 1], Some(1.0));
    assert_eq!(m.g()[0], Some(-1.0));
    assert_eq!(m.g()[5], None);
    assert!(!m.is_complete());
    assert_eq!(m.n(), 5);
}

#[test]
fn empty_bins_yield_no_estimate() {
    // All imbalance pinned to the top bin ⇒ its reflection (bin 0) is empty ⇒ no fold.
    let mid = [100.0, 101.0, 102.0, 103.0];
    let imb = [0.95, 0.95, 0.95, 0.95];
    let m = Micro::fit(&Series::synthetic(&mid, &imb).sweep(&[S]));
    assert!(m.g().iter().all(Option::is_none));
    assert_eq!(m.n(), 4);
}
