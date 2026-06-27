// Overview. The master: every domain on one page, sectioned by collapsible row headers, led by
// the most-recent numeric strip. Info hierarchy top→bottom: what's my money doing → how's the
// market → am I executing → is the box healthy. Drill into the focused dashboards via the nav bar.
// The $coin dropdown scopes every per-coin panel + the strip aggregates.
local n = import '../lib/navier.libsonnet';

local s = '{service="navier"}';                       // account-wide (no coin label)
local sc = '{service="navier",coin=~"$coin"}';        // per-coin, scoped by the $coin dropdown

n.dashboard('navier-overview', 'Overview', 'now-30m')
+ n.withCoinVar()
+ {
  panels: [
    // ── Vitals strip (most-recent = headline).
    n.bignum('Account value', 'Margin + uPnL, USDC.', { h: 4, w: 4, x: 0, y: 0 }, 'currencyUSD',
             [n.target('navier_account_value_usdc' + s, 'acct')], [[null, 'amber']], 'value'),
    n.bignum('Unrealized PnL', 'Net open uPnL, USDC (scoped by $coin). Green profit / red loss.', { h: 4, w: 4, x: 4, y: 0 }, 'currencyUSD',
             [n.target('sum(navier_unrealized_pnl_usdc' + sc + ')', 'uPnL')], [[null, 'red'], [0, 'green']], 'background'),
    n.bignum('Fees paid', 'Cumulative fees since start, USDC. Negative = net maker rebate (green); positive = net cost (amber).', { h: 4, w: 4, x: 8, y: 0 }, 'currencyUSD',
             [n.target('navier_fees_paid_usdc' + s, 'fees')], [[null, 'green'], [0, 'amber']], 'value'),
    n.bignum('Net inventory (Σ)', 'Signed inventory summed across $coin (szi) — broken down per coin in the Trading section. Hover near flat.', { h: 4, w: 4, x: 12, y: 0 }, 'short',
             [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], 'value'),
    n.bignum('Spread', 'Mean BBO spread across $coin, bps.', { h: 4, w: 4, x: 16, y: 0 }, 'none',
             [n.target('avg(navier_bbo_spread_bps' + sc + ')', 'bps')], [[null, 'green'], [3, 'amber'], [8, 'red']], 'value'),
    n.bignum('Traded volume', 'Cumulative fill notional, USDC.', { h: 4, w: 4, x: 20, y: 0 }, 'currencyUSD',
             [n.target('navier_fill_notional_usdc_total' + s, 'traded')], [[null, 'amber']], 'value'),

    // ── Section: Trading & P&L.
    n.row('Trading & P&L', 4),
    n.timeseries('Account value', 'The P&L curve.', { h: 8, w: 8, x: 0, y: 5 }, 'currencyUSD',
                 [n.target('navier_account_value_usdc' + s, 'account value')], n.band),
    n.timeseries('Unrealized PnL (by coin)', 'Open-position uPnL per coin.', { h: 8, w: 8, x: 8, y: 5 }, 'currencyUSD',
                 [n.target('navier_unrealized_pnl_usdc' + sc, '{{coin}}')], n.glow),
    n.timeseries('Position (szi, by coin)', 'Signed inventory per coin — the trend behind Net inventory (Σ).', { h: 8, w: 8, x: 16, y: 5 }, 'short',
                 [n.target('navier_position_szi' + sc, '{{coin}}')], n.band),
    n.timeseries('Fills /sec (bid · ask · total)', 'Bid (green) vs ask (red) fill rate, with total (amber). Persistent skew ⇒ inventory drifting; total is throughput.', { h: 7, w: 8, x: 0, y: 13 }, 'ops',
                 [n.target('rate(navier_fills_total{service="navier",side="bid"}[1m])', 'bid', 'A'),
                  n.target('rate(navier_fills_total{service="navier",side="ask"}[1m])', 'ask', 'B'),
                  n.target('sum(rate(navier_fills_total{service="navier"}[1m]))', 'total', 'C')], n.glow)
    + n.overrides([n.fixColor('bid', 'green'), n.fixColor('ask', 'red'), n.fixColor('total', 'amber')]),
    n.timeseries('Order outcomes', 'Accepted vs rejected /sec. Rejections flat at zero is healthy.', { h: 7, w: 8, x: 8, y: 13 }, 'ops',
                 [n.target('rate(navier_orders_resting_total' + s + '[1m])', 'accepted', 'A'),
                  n.target('rate(navier_orders_rejected_total' + s + '[1m])', 'rejected', 'B')], n.hairline)
    + n.overrides([n.fixColor('accepted', 'green'), n.fixColor('rejected', 'red')]),
    n.bargauge('Inventory by coin', 'Per-coin breakdown of Net inventory (Σ): long right (green), short left (red), centred on flat.', { h: 7, w: 8, x: 16, y: 13 }, 'short',
               [n.target('navier_position_szi' + sc, '{{coin}}')], -0.1, 0.1,
               [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']]),

    // ── Section: Market.
    n.row('Market', 20),
    n.timeseries('Mid price (by coin)', 'BBO mid per coin.', { h: 8, w: 8, x: 0, y: 21 }, 'currencyUSD',
                 [n.target('navier_bbo_mid_px' + sc, '{{coin}}')], n.band),
    n.timeseries('Spread (bps, by coin)', 'Relative spread per coin; red glow = wide.', { h: 8, w: 8, x: 8, y: 21 }, 'none',
                 [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], n.glow),
    n.timeseries('Bid / Ask touch', 'Per-side touch prices.', { h: 8, w: 8, x: 16, y: 21 }, 'currencyUSD',
                 [n.target('navier_bbo_bid_px' + sc, 'bid {{coin}}', 'A'),
                  n.target('navier_bbo_ask_px' + sc, 'ask {{coin}}', 'B')], n.band),
    n.heatmap('Spread heatmap (bps × time)', 'Bright bands = the instrument blowing out.', { h: 7, w: 12, x: 0, y: 29 }, 'none',
              [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], 'Turbo'),
    n.timeseries('Feed throughput (by channel)', 'Normalized events/sec by WS channel.', { h: 7, w: 12, x: 12, y: 29 }, 'ops',
                 [n.target('rate(navier_feed_events_total' + s + '[1m])', '{{kind}}')], n.hairline),

    // ── Section: Runtime & Health.
    n.row('Runtime & Health', 36),
    n.timeseries('Hot-loop latency (HDR quantiles)', 'p99 < ~50µs, p999 < ~200µs (§9 jitter budget).', { h: 8, w: 12, x: 0, y: 37 }, 'ns',
                 [n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.5"}', 'p50', 'A'),
                  n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.99"}', 'p99', 'B'),
                  n.target('navier_hot_loop_latency_ns{service="navier",quantile="0.999"}', 'p999', 'C')], n.hairline)
    + n.overrides([n.fixColor('p50', 'green'), n.fixColor('p99', 'amber'), n.fixColor('p999', 'red')]),
    n.timeseries('Ring occupancy', 'Ingress/egress depth — backpressure early warning.', { h: 8, w: 12, x: 12, y: 37 }, 'short',
                 [n.target('navier_ring_occupancy' + s, '{{ring}}')], n.hairline),
    n.timeseries('Ring overflow /sec', 'Drops/sec — should stay flat at zero.', { h: 6, w: 8, x: 0, y: 45 }, 'ops',
                 [n.target('rate(navier_ring_overflow_total' + s + '[1m])', '{{ring}}')], n.hairline),
    n.timeseries('WS connect / disconnect /min', 'Connection churn.', { h: 6, w: 8, x: 8, y: 45 }, 'ops',
                 [n.target('rate(navier_ws_connects_total' + s + '[5m])', 'connects', 'A'),
                  n.target('rate(navier_ws_disconnects_total' + s + '[5m])', 'disconnects', 'B')], n.hairline)
    + n.overrides([n.fixColor('connects', 'green'), n.fixColor('disconnects', 'red')]),
    n.stat('WS reconnects (total)', 'Cumulative since start — flat is healthy.', { h: 6, w: 8, x: 16, y: 45 }, 'short',
           [n.target('navier_ws_reconnects_total' + s, 'reconnects')]),
  ],
}
