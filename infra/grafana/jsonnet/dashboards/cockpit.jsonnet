// Cockpit. THE global view — dense by design: two stat strips (money + health), the execution
// tape chart (mid with our buys/sells as points), market/flow, and a runtime/health row. Everything
// that matters on one screen. now-30m so trends + recent fills both read; $coin scopes per-coin panels.
local n = import '../lib/navier.libsonnet';

local s = '{service="navier"}';
local sc = '{service="navier",coin=~"$coin"}';
// Loki unwrapped fill price, one marker series per side — the execution overlay.
local fills(side) =
  'last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px"'
  + ' | msg="fill" | side="' + side + '" | unwrap px [$__interval])';

n.dashboard('navier-cockpit', 'Cockpit', 'now-30m')
+ n.withCoinVar()
+ {
  panels: [
    // ── Strip 1: money. The headline numbers, most-recent = the value shown.
    n.bignum('Account value', 'Margin + uPnL, USDC — the headline.', { h: 4, w: 4, x: 0, y: 0 }, 'currencyUSD',
             [n.target('navier_account_value_usdc' + s, 'acct')], [[null, 'amber']], 'value'),
    n.bignum('Unrealized PnL', 'Net open uPnL across $coin. Green profit / red loss.', { h: 4, w: 4, x: 4, y: 0 }, 'currencyUSD',
             [n.target('sum(navier_unrealized_pnl_usdc' + sc + ')', 'uPnL')], [[null, 'red'], [0, 'green']], 'background'),
    n.bignum('Fees paid', 'Cumulative fees, USDC. Negative = net rebate (green).', { h: 4, w: 4, x: 8, y: 0 }, 'currencyUSD',
             [n.target('navier_fees_paid_usdc' + s, 'fees')], [[null, 'green'], [0, 'amber']], 'value'),
    n.bignum('Net inventory (Σ)', 'Signed inventory summed across $coin (szi). Hover near flat.', { h: 4, w: 4, x: 12, y: 0 }, 'short',
             [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], 'value'),
    n.bignum('Spread', 'Mean BBO spread across $coin, bps.', { h: 4, w: 4, x: 16, y: 0 }, 'none',
             [n.target('avg(navier_bbo_spread_bps' + sc + ')', 'bps')], [[null, 'green'], [3, 'amber'], [8, 'red']], 'value'),
    n.bignum('Traded volume', 'Cumulative fill notional, USDC.', { h: 4, w: 4, x: 20, y: 0 }, 'currencyUSD',
             [n.target('navier_fill_notional_usdc_total' + s, 'traded')], [[null, 'amber']], 'value'),

    // ── Strip 2: health. One glance: are we trading, fast, connected, within budget?
    n.bignum('Fill rate', 'Our fills/sec, both sides.', { h: 3, w: 4, x: 0, y: 4 }, 'ops',
             [n.target('sum(rate(navier_fills_total' + s + '[1m]))', 'fills/s')], [[null, 'amber']], 'value'),
    n.bignum('Hot-loop p99', 'Spin-loop p99 latency. Budget: <50µs (§9).', { h: 3, w: 4, x: 4, y: 4 }, 'ns',
             [n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.99"}', 'p99')], [[null, 'green'], [50000, 'amber'], [200000, 'red']], 'value'),
    n.bignum('WS reconnects', 'Cumulative reconnects — flat is healthy.', { h: 3, w: 4, x: 8, y: 4 }, 'short',
             [n.target('navier_ws_reconnects_total' + s, 'reconnects')], [[null, 'green'], [1, 'amber']], 'value'),
    n.bignum('Ring occupancy', 'Max ingress/egress ring depth — backpressure warning.', { h: 3, w: 4, x: 12, y: 4 }, 'short',
             [n.target('max(navier_ring_occupancy' + s + ')', 'depth')], [[null, 'green'], [100, 'amber'], [500, 'red']], 'value'),
    n.bignum('Rejects /s', 'Order rejections/sec — flat at zero in steady state.', { h: 3, w: 4, x: 16, y: 4 }, 'ops',
             [n.target('rate(navier_orders_rejected_total' + s + '[5m])', 'rej/s')], [[null, 'green'], [0.5, 'amber']], 'value'),
    n.bignum('Withdrawable', 'Free margin, USDC.', { h: 3, w: 4, x: 20, y: 4 }, 'currencyUSD',
             [n.target('navier_withdrawable_usdc' + s, 'free')], [[null, 'amber']], 'value'),

    // ── Balances & P&L over time: the SCALED companions to the strip tiles (the tiles' sparklines
    // have no axis — these give magnitude + trend). Same metrics, real Y axes.
    n.row('Balances & P&L over time', 7),
    n.timeseries('Account value', 'Margin + uPnL, USDC — the P&L curve with scale.',
                 { h: 6, w: 6, x: 0, y: 8 }, 'currencyUSD', [n.target('navier_account_value_usdc' + s, 'acct')], n.band),
    n.timeseries('Unrealized PnL (by coin)', 'Open-position uPnL per coin, USDC.',
                 { h: 6, w: 6, x: 6, y: 8 }, 'currencyUSD', [n.target('navier_unrealized_pnl_usdc' + sc, '{{coin}}')], n.glow),
    n.timeseries('Fees paid (cumulative)', 'Running fee total, USDC.',
                 { h: 6, w: 6, x: 12, y: 8 }, 'currencyUSD', [n.target('navier_fees_paid_usdc' + s, 'fees')], n.band),
    n.timeseries('Net inventory (Σ szi)', 'Signed inventory summed across $coin, over time.',
                 { h: 6, w: 6, x: 18, y: 8 }, 'short', [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], n.band),

    // ── Execution & tape: the centrepiece. Mid line with our buys/sells as points where they filled.
    n.row('Execution', 14),
    n.executions('Executions on the tape (mid · buys · sells)',
                 'Market mid (amber) with our fills as points: buys green, sells red, at the price/time they executed. Buys below mid / sells above = capturing spread.',
                 { h: 13, w: 16, x: 0, y: 15 }, 'currencyUSD',
                 'navier_bbo_mid_px' + sc, fills('Bid'), fills('Ask')),
    n.logs('Tape', 'Live event stream — fills, quotes, reconnects. Newest on top.',
           { h: 13, w: 8, x: 16, y: 15 }, '{service="navier"}'),

    // ── Market & flow.
    n.row('Market & flow', 28),
    n.timeseries('Spread (bps, by coin)', 'Relative top-of-book spread per coin; red glow = wide.',
                 { h: 7, w: 8, x: 0, y: 29 }, 'none', [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], n.glow)
    + n.overrides([n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')]),
    n.timeseries('Fills /sec (bid · ask · total)', 'Bid (green) vs ask (red), with total (amber). Persistent skew ⇒ inventory drifting.',
                 { h: 7, w: 8, x: 8, y: 29 }, 'ops',
                 [n.target('rate(navier_fills_total{service="navier",side="bid"}[1m])', 'bid', 'A'),
                  n.target('rate(navier_fills_total{service="navier",side="ask"}[1m])', 'ask', 'B'),
                  n.target('sum(rate(navier_fills_total{service="navier"}[1m]))', 'total', 'C')], n.glow)
    + n.overrides([n.fixColor('bid', 'green'), n.fixColor('ask', 'red'), n.fixColor('total', 'amber')]),
    n.bargauge('Inventory by coin', 'Per-coin breakdown of Net inventory (Σ): long right (green), short left (red).',
               { h: 7, w: 8, x: 16, y: 29 }, 'short', [n.target('navier_position_szi' + sc, '{{coin}}')],
               -0.1, 0.1, [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']]),
    n.heatmap('Spread heatmap (bps × time)', 'Bright bands = the instrument blowing out.',
              { h: 6, w: 24, x: 0, y: 36 }, 'none', [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], 'Turbo'),

    // ── Runtime & health (detail behind strip 2).
    n.row('Runtime & health', 42),
    n.timeseries('Hot-loop latency (HDR quantiles)', 'p99 < ~50µs, p999 < ~200µs (§9 jitter budget).',
                 { h: 7, w: 8, x: 0, y: 43 }, 'ns',
                 [n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.5"}', 'p50', 'A'),
                  n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.99"}', 'p99', 'B'),
                  n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.999"}', 'p999', 'C')], n.hairline)
    + n.overrides([n.fixColor('p50', 'green'), n.fixColor('p99', 'amber'), n.fixColor('p999', 'red')]),
    n.timeseries('Ring occupancy', 'Ingress/egress depth — backpressure early warning.',
                 { h: 7, w: 8, x: 8, y: 43 }, 'short', [n.target('navier_ring_occupancy' + s, '{{ring}}')], n.hairline),
    n.timeseries('Feed throughput (by channel)', 'Normalized events/sec by WS channel.',
                 { h: 7, w: 8, x: 16, y: 43 }, 'ops', [n.target('rate(navier_feed_events_total' + s + '[1m])', '{{kind}}')], n.hairline),
  ],
}
