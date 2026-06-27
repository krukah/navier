// Executions. The "tape chart": the market mid as a line, with our own fills plotted as points at
// the exact price/time they happened — buys green, sells red. Fills come from the live log via Loki
// (unwrap fields_px); the mid from Prometheus. Below, the raw tape for line-by-line detail.
local n = import '../lib/navier.libsonnet';

// Loki unwrapped fill price, one series per side. Explicit json extraction (not bare `| json`) keeps
// cardinality to one stream per side; last_over_time gives one marker per $__interval bucket.
local fills(side) =
  'last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px"'
  + ' | msg="fill" | side="' + side + '" | unwrap px [$__interval])';

n.dashboard('navier-executions', 'Executions', 'now-15m')
+ {
  panels: [
    n.executions(
      'Executions on the tape (mid · buys · sells)',
      'Market mid (amber line) with our fills as points where they executed: buys green, sells red. Buy markers below mid / sell markers above mid = capturing spread; the inverse = adverse fills.',
      { h: 15, w: 24, x: 0, y: 0 }, 'currencyUSD',
      'navier_bbo_mid_px{service="navier"}',
      fills('Bid'),
      fills('Ask'),
    ),
    n.logs(
      'Tape (fills)', 'The raw fill lines behind the chart — px / side / qty / fee, newest on top.',
      { h: 9, w: 24, x: 0, y: 15 }, '{service="navier"} | json | fields_message="fill"',
    ),
  ],
}
