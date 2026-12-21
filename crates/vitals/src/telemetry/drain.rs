//! The off-loop telemetry drain: folds [`IterSample`]s into HDR histograms, so p99/p999 are
//! *true* percentiles, and publishes quantiles and high-water marks through [`Metrics`]. The
//! caller drives [`Drain::collect`] often and [`Drain::publish`] once per scrape interval.

use hdrhistogram::Histogram;

use crate::metrics::Metrics;
use crate::telemetry::IterSample;
use crate::telemetry::SampleRx;

/// The quantiles published for hot-loop latency, the jitter budget.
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
    /// Build a drain over the consumer half of a [`SampleTx::ring`](crate::SampleTx::ring). The histograms are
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
        while let Some(s) = self.rx_mut().pop() {
            self.fold(s);
            n += 1;
        }
        n
    }

    /// Fold a single sample — exposed for tests and for a caller that pops itself.
    pub fn fold(&mut self, s: IterSample) {
        let _ = self.latency_mut().record(s.dur_ns());
        let _ = self.batch_mut().record(u64::from(s.batch()));
        *self.ingress_hwm_mut() = self.ingress_hwm().max(u64::from(s.ingress_occ()));
        *self.egress_hwm_mut() = self.egress_hwm().max(u64::from(s.egress_occ()));
    }

    /// Publish the current window's latency quantiles, batch mean, and ring high-water marks
    /// through the metrics facade, then reset the window so the next interval's percentiles
    /// reflect recent behavior rather than all-time (matches a Prometheus rate window).
    pub fn publish(&mut self) {
        for q in QUANTILES {
            Metrics::hot_loop_latency(q, self.latency().value_at_quantile(q));
        }
        Metrics::batch_size(self.batch().mean());
        Metrics::ring_occupancy("ingress", self.ingress_hwm());
        Metrics::ring_occupancy("egress", self.egress_hwm());
        self.reset_window();
    }

    /// Note that the engine dropped a sample on a full ring (counted off the hot path).
    pub fn note_overflow(&mut self) {
        *self.overflows_mut() += 1;
        Metrics::ring_overflow("telemetry");
    }

    fn reset_window(&mut self) {
        self.latency_mut().reset();
        self.batch_mut().reset();
        *self.ingress_hwm_mut() = 0;
        *self.egress_hwm_mut() = 0;
    }

    const fn batch(&self) -> &Histogram<u64> {
        &self.batch
    }

    fn batch_mut(&mut self) -> &mut Histogram<u64> {
        &mut self.batch
    }

    const fn egress_hwm(&self) -> u64 {
        self.egress_hwm
    }

    fn egress_hwm_mut(&mut self) -> &mut u64 {
        &mut self.egress_hwm
    }

    const fn ingress_hwm(&self) -> u64 {
        self.ingress_hwm
    }

    fn ingress_hwm_mut(&mut self) -> &mut u64 {
        &mut self.ingress_hwm
    }

    const fn latency(&self) -> &Histogram<u64> {
        &self.latency
    }

    fn latency_mut(&mut self) -> &mut Histogram<u64> {
        &mut self.latency
    }

    fn overflows_mut(&mut self) -> &mut u64 {
        &mut self.overflows
    }

    fn rx_mut(&mut self) -> &mut SampleRx {
        &mut self.rx
    }
}

// kept inline: exercises private `Drain::latency`/`ingress_hwm`/`egress_hwm`
#[cfg(test)]
mod tests {
    use super::*;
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
}
