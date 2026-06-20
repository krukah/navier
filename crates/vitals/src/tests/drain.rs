use base::MonoInstant;

use crate::{Drain, IterSample, telemetry_ring};

fn sample(dur_ns: u64, batch: u16, ing: u16, egr: u16) -> IterSample {
    IterSample::new(
        MonoInstant::new(0),
        MonoInstant::new(dur_ns),
        batch,
        ing,
        egr,
    )
}

#[test]
fn collect_folds_all_queued_samples() {
    let (mut tx, rx) = telemetry_ring(16);
    for i in 1..=10u64 {
        tx.push(sample(i * 100, 4, i as u16, 1));
    }
    let mut drain = Drain::new(rx);
    assert_eq!(drain.collect(), 10);
    assert_eq!(drain.collect(), 0, "second pass sees an empty ring");
}
