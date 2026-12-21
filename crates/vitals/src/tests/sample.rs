use base::MonoInstant;

use crate::{IterSample, SampleTx};

impl IterSample {
    /// A sample spanning `dur_ns` from time zero.
    pub(crate) fn lasting(dur_ns: u64, batch: u16, ingress_occ: u16, egress_occ: u16) -> Self {
        Self::new(MonoInstant::new(0), MonoInstant::new(dur_ns), batch, ingress_occ, egress_occ)
    }
}

#[test]
fn sample_duration_is_end_minus_start_saturating() {
    let s = IterSample::new(MonoInstant::new(100), MonoInstant::new(450), 7, 3, 1);
    assert_eq!(s.dur_ns(), 350);
    assert_eq!(s.batch(), 7);
    // A backwards clock saturates to zero rather than underflowing.
    assert_eq!(IterSample::new(MonoInstant::new(450), MonoInstant::new(100), 0, 0, 0).dur_ns(), 0);
}

#[test]
fn ring_round_trips_samples_in_order_then_empties() {
    let (mut tx, mut rx) = SampleTx::ring(4);
    assert!(tx.push(IterSample::new(MonoInstant::new(0), MonoInstant::new(10), 1, 0, 0)));
    assert!(tx.push(IterSample::new(MonoInstant::new(0), MonoInstant::new(20), 2, 0, 0)));
    assert_eq!(rx.pop().map(IterSample::dur_ns), Some(10));
    assert_eq!(rx.pop().map(IterSample::dur_ns), Some(20));
    assert_eq!(rx.pop(), None);
}

#[test]
fn full_ring_drops_rather_than_blocks() {
    let (mut tx, _rx) = SampleTx::ring(1);
    assert!(tx.push(IterSample::default()));
    assert!(!tx.push(IterSample::default()), "second push must drop, not block");
}
