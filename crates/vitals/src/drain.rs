//! The off-loop telemetry drain (RUNTIME §10).
//!
//! Consumes [`IterSample`]s the engine pushes onto the SPSC ring, folds them into HDR
//! histograms (so p99/p999 are *true* percentiles, not averages), and publishes the current
//! quantiles + high-water marks through the [`crate::metrics`] facade. Runtime-agnostic: the
//! caller drives it from a low-priority task — [`Drain::collect`] often (so the ring never
//! overflows), [`Drain::publish`] once per scrape interval.

use hdrhistogram::Histogram;

use crate::metrics;
use crate::sample::IterSample;
use crate::sample::SampleRx;

/// The three quantiles published for hot-loop latency (the §9 jitter budget: p50/p99/p999).
const QUANTILES: [f64; 3] = [0.5, 0.99, 0.999];

/// Folds hot-path [`IterSample`]s into HDR histograms and publishes them as metrics.
pub struct Drain {
    rx: SampleRx,
    latency: Histogram<u64>,
    batch: Histogram<u64>,
    ingress_hwm: u64,
    egress_hwm: u64,
    overflows: u64,
}

impl Drain {
    /// Build a drain over the consumer half of a [`crate::telemetry_ring`]. The histograms are
    /// auto-resizing with 3 significant figures of precision (sub-0.1% quantile error).
    pub fn new(rx: SampleRx) -> Self {
        let hist = || {
            let mut h = Histogram::<u64>::new(3).expect("3-sigfig HDR histogram is constructible");
            h.auto(true);
            h
        };
        Self {
            rx,
            latency: hist(),
            batch: hist(),
            ingress_hwm: 0,
            egress_hwm: 0,
            overflows: 0,
        }
    }

    /// Drain every queued sample into the histograms/high-water marks. Returns how many were
    /// folded this pass. Call frequently so the ring never overflows.
    pub fn collect(&mut self) -> usize {
        let mut n = 0;
        while let Some(s) = self.rx.pop() {
            self.fold(s);
            n += 1;
        }
        n
    }

    /// Fold a single sample — exposed for tests and for a caller that pops itself.
    pub fn fold(&mut self, s: IterSample) {
        let _ = self.latency.record(s.dur_ns);
        let _ = self.batch.record(u64::from(s.batch));
        self.ingress_hwm = self.ingress_hwm.max(u64::from(s.ingress_occ));
        self.egress_hwm = self.egress_hwm.max(u64::from(s.egress_occ));
    }

    /// Publish the current window's latency quantiles, batch mean, and ring high-water marks
    /// through the metrics facade, then reset the window so the next interval's percentiles
    /// reflect recent behavior rather than all-time (matches a Prometheus rate window).
    pub fn publish(&mut self) {
        for q in QUANTILES {
            metrics::hot_loop_latency(q, self.latency.value_at_quantile(q));
        }
        metrics::batch_size(self.batch.mean());
        metrics::ring_occupancy("ingress", self.ingress_hwm);
        metrics::ring_occupancy("egress", self.egress_hwm);
        self.reset_window();
    }

    /// Note that the engine dropped a sample on a full ring (counted off the hot path).
    pub fn note_overflow(&mut self) {
        self.overflows += 1;
        metrics::ring_overflow("telemetry");
    }

    fn reset_window(&mut self) {
        self.latency.reset();
        self.batch.reset();
        self.ingress_hwm = 0;
        self.egress_hwm = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::telemetry_ring;
    use base::MonoInstant;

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

    #[test]
    fn quantiles_track_a_known_distribution() {
        let (_tx, rx) = telemetry_ring(1);
        let mut drain = Drain::new(rx);
        // 1..=1000 ns; p50 ≈ 500, p99 ≈ 990 within HDR's 3-sigfig tolerance.
        for ns in 1..=1000u64 {
            drain.fold(sample(ns, 1, 0, 0));
        }
        let p50 = drain.latency.value_at_quantile(0.5);
        let p99 = drain.latency.value_at_quantile(0.99);
        assert!((480..=520).contains(&p50), "p50 was {p50}");
        assert!((985..=1000).contains(&p99), "p99 was {p99}");
    }

    #[test]
    fn high_water_marks_are_the_running_max() {
        let (_tx, rx) = telemetry_ring(1);
        let mut drain = Drain::new(rx);
        drain.fold(sample(10, 1, 5, 2));
        drain.fold(sample(10, 1, 3, 9));
        drain.fold(sample(10, 1, 8, 1));
        assert_eq!(drain.ingress_hwm, 8);
        assert_eq!(drain.egress_hwm, 9);
    }

    #[test]
    fn publish_resets_the_window() {
        let (_tx, rx) = telemetry_ring(1);
        let mut drain = Drain::new(rx);
        drain.fold(sample(500, 4, 7, 7));
        drain.publish();
        assert_eq!(drain.ingress_hwm, 0);
        assert_eq!(drain.egress_hwm, 0);
        assert_eq!(drain.latency.len(), 0);
    }
}
