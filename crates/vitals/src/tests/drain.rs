use crate::{Drain, IterSample, SampleTx};

#[test]
fn collect_folds_all_queued_samples() {
    let (mut tx, rx) = SampleTx::ring(16);
    for i in 1..=10u16 {
        tx.push(IterSample::lasting(u64::from(i) * 100, 4, i, 1));
    }
    let mut drain = Drain::new(rx);
    assert_eq!(drain.collect(), 10);
    assert_eq!(drain.collect(), 0, "second pass sees an empty ring");
}
