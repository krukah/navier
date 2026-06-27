// navier — Hot-loop jitter. Spin-loop latency quantiles + ring backpressure.
local n = import '../lib/navier.libsonnet';

local line = { drawStyle: 'line', lineWidth: 1 };

n.dashboard('navier-hot-loop', 'navier — Hot-loop jitter', 'now-15m')
+ {
  panels: [
    n.timeseries(
      'Iteration latency (HDR quantiles)',
      'Per spin-loop-iteration latency; the §9 jitter budget targets p99 < ~50µs, p999 < ~200µs.',
      { h: 9, w: 12, x: 0, y: 0 }, 'ns',
      [
        n.target('navier_hot_loop_latency_ns{quantile="0.5"}', 'p50', 'A'),
        n.target('navier_hot_loop_latency_ns{quantile="0.99"}', 'p99', 'B'),
        n.target('navier_hot_loop_latency_ns{quantile="0.999"}', 'p999', 'C'),
      ],
      line,
    ),
    n.timeseries(
      'Ring occupancy (high-water mark)',
      'Ingress/egress ring depth — the §7 backpressure early warning.',
      { h: 9, w: 12, x: 12, y: 0 }, 'short',
      [n.target('navier_ring_occupancy', '{{ring}}')],
    ),
    n.stat(
      'Mean batch size',
      'Events drained per iteration.',
      { h: 8, w: 12, x: 0, y: 9 }, 'short',
      [n.target('navier_batch_size_mean', 'batch')],
    ),
    n.timeseries(
      'Ring overflow rate',
      'Telemetry/ingress/egress drops per second — should stay flat at zero.',
      { h: 8, w: 12, x: 12, y: 9 }, 'ops',
      [n.target('rate(navier_ring_overflow_total[1m])', '{{ring}}')],
    ),
  ],
}
