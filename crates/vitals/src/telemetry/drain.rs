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

    pub(super) const fn egress_hwm(&self) -> u64 {
        self.egress_hwm
    }

    fn egress_hwm_mut(&mut self) -> &mut u64 {
        &mut self.egress_hwm
    }

    pub(super) const fn ingress_hwm(&self) -> u64 {
        self.ingress_hwm
    }

    fn ingress_hwm_mut(&mut self) -> &mut u64 {
        &mut self.ingress_hwm
    }

    pub(super) const fn latency(&self) -> &Histogram<u64> {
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
