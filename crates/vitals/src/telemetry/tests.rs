// kept inline: exercises private `Drain::latency`/`ingress_hwm`/`egress_hwm`

use super::drain::*;
use crate::telemetry::IterSample;
use crate::telemetry::SampleTx;

#[test]
fn quantiles_track_a_known_distribution() {
    let (_tx, rx) = SampleTx::ring(1);
    let mut drain = Drain::new(rx);
    // 1..=1000 ns; p50 ≈ 500, p99 ≈ 990 within HDR's 3-sigfig tolerance.
    for ns in 1..=1000u64 {
        drain.fold(IterSample::lasting(ns, 1, 0, 0));
    }
    let p50 = drain.latency().value_at_quantile(0.5);
    let p99 = drain.latency().value_at_quantile(0.99);
    assert!((480..=520).contains(&p50), "p50 was {p50}");
    assert!((985..=1000).contains(&p99), "p99 was {p99}");
}

#[test]
fn high_water_marks_are_the_running_max() {
    let (_tx, rx) = SampleTx::ring(1);
    let mut drain = Drain::new(rx);
    drain.fold(IterSample::lasting(10, 1, 5, 2));
    drain.fold(IterSample::lasting(10, 1, 3, 9));
    drain.fold(IterSample::lasting(10, 1, 8, 1));
    assert_eq!(drain.ingress_hwm(), 8);
    assert_eq!(drain.egress_hwm(), 9);
}

#[test]
fn publish_resets_the_window() {
    let (_tx, rx) = SampleTx::ring(1);
    let mut drain = Drain::new(rx);
    drain.fold(IterSample::lasting(500, 4, 7, 7));
    drain.publish();
    assert_eq!(drain.ingress_hwm(), 0);
    assert_eq!(drain.egress_hwm(), 0);
    assert_eq!(drain.latency().len(), 0);
}
