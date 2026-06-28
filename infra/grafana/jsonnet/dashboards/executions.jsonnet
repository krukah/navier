// Executions. The "tape chart": the market mid as a line, with our own fills plotted as points at
// the exact price/time they happened — buys green, sells red. Fills come from the live log via Loki
// (unwrap fields_px); the mid from Prometheus. Below, the raw tape for line-by-line detail.
local n = import '../lib/navier.libsonnet';

// Loki unwrapped fill price, one series per side. Explicit json extraction (not bare `| json`) keeps
// cardinality to one stream per side; last_over_time gives one marker per $__interval bucket.
local fills(side) =
  'last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px"'
  + ' | msg="fill" | side="' + side + '" | unwrap px [$__interval])';

n.dashboard('navier-executions', 'Executions', 'now-1h')
+ {
  panels: n.stack([
    n.lane(15, [
      n.cell(24, n.executions(
        'Executions on the tape (mid · buys · sells)',
        'Market mid (amber line) with our fills as points where they executed: buys green, sells red. Buy markers below mid / sell markers above mid = capturing spread; the inverse = adverse fills.',
        n.ph, n.pxunit, 'navier_bbo_mid_px{service="navier"}', fills('Bid'), fills('Ask')) + n.dec(n.pxdecimals)),
    ]),
    n.lane(10, [
      n.cell(24, n.tape('Tape (fills)', 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.',
        '{service="navier"} | json | fields_message="fill"')),
    ]),
  ]),
}
