// navier — Feed Connectivity. WS/feed/recorder throughput + connection churn.
local n = import '../lib/navier.libsonnet';

n.dashboard('navier-connectivity', 'navier — Feed Connectivity', 'now-1h')
+ {
  panels: [
    n.timeseries(
      'Feed events / sec by channel',
      'Normalized market-data throughput, by WS channel.',
      { h: 9, w: 12, x: 0, y: 0 }, 'ops',
      [n.target('rate(navier_feed_events_total[1m])', '{{kind}}')],
    ),
    n.timeseries(
      'Recorded events / sec',
      'Recorder write throughput (the `record` subcommand).',
      { h: 9, w: 12, x: 12, y: 0 }, 'ops',
      [n.target('rate(navier_recorded_events_total[1m])', 'recorded')],
    ),
    n.stat(
      'WS reconnects (total)',
      'Cumulative reconnect attempts since process start — a flat line is healthy.',
      { h: 8, w: 8, x: 0, y: 9 }, 'short',
      [n.target('navier_ws_reconnects_total', 'reconnects')],
    ),
    n.timeseries(
      'WS connect / disconnect rate',
      'Connection churn per minute.',
      { h: 8, w: 16, x: 8, y: 9 }, 'ops',
      [
        n.target('rate(navier_ws_connects_total[5m])', 'connects', 'A'),
        n.target('rate(navier_ws_disconnects_total[5m])', 'disconnects', 'B'),
      ],
    ),
  ],
}
