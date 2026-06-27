// Cockpit. The terminal: a glanceable numeric strip (most-recent = the headline), the live tape,
// BBO/spread, inventory, fills. True-black, neon-semantic, dense. `now-5m` so it breathes.
// The $coin dropdown scopes every per-coin panel + the strip aggregates.
local n = import '../lib/navier.libsonnet';

local acct = 'navier_account_value_usdc{service="navier"}';            // account-wide (no coin)
local fees = 'navier_fees_paid_usdc{service="navier"}';                // account-wide
local vol = 'navier_fill_notional_usdc_total{service="navier"}';       // account-wide
local upnl = 'sum(navier_unrealized_pnl_usdc{service="navier",coin=~"$coin"})';
local netpos = 'sum(navier_position_szi{service="navier",coin=~"$coin"})';
local spread = 'avg(navier_bbo_spread_bps{service="navier",coin=~"$coin"})';

n.dashboard('navier-cockpit', 'Cockpit', 'now-5m')
+ n.withCoinVar()
+ {
  panels: [
    // ── Vitals strip: six big-number tiles, most-recent value front-and-centre, threshold-tinted.
    n.bignum('Account value', 'Total account value (margin + uPnL), USDC — the headline number.',
             { h: 5, w: 4, x: 0, y: 0 }, 'currencyUSD', [n.target(acct, 'acct')], [[null, 'amber']], 'value'),
    n.bignum('Unrealized PnL', 'Net open-position uPnL, USDC (scoped by $coin). Green profit / red loss — background tells you at a glance.',
             { h: 5, w: 4, x: 4, y: 0 }, 'currencyUSD', [n.target(upnl, 'uPnL')], [[null, 'red'], [0, 'green']], 'background'),
    n.bignum('Fees paid', 'Cumulative fees since process start, USDC. Negative = net maker rebate (green); positive = net cost (amber).',
             { h: 5, w: 4, x: 8, y: 0 }, 'currencyUSD', [n.target(fees, 'fees')], [[null, 'green'], [0, 'amber']], 'value'),
    n.bignum('Net inventory (Σ)', 'Signed inventory summed across $coin (szi) — the scalar the per-coin Inventory panel below breaks down. Hover near flat.',
             { h: 5, w: 4, x: 12, y: 0 }, 'short', [n.target(netpos, 'net szi')], [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], 'value'),
    n.bignum('Spread', 'Mean top-of-book spread across $coin, bps. Widens on volatility / thin book.',
             { h: 5, w: 4, x: 16, y: 0 }, 'none', [n.target(spread, 'bps')], [[null, 'green'], [3, 'amber'], [8, 'red']], 'value'),
    n.bignum('Traded volume', 'Cumulative fill notional, USDC — also tracks the $1M scheduleCancel unlock.',
             { h: 5, w: 4, x: 20, y: 0 }, 'currencyUSD', [n.target(vol, 'traded')], [[null, 'amber']], 'value'),

    // ── The Tape: live event stream down the left. The single biggest "Bloomberg" cue.
    n.logs('Tape', 'Live navier event stream (fills, quotes, reconnects) — newest on top.',
           { h: 19, w: 8, x: 0, y: 5 }, '{service="navier"}'),

    // ── Market: mid band + spread glow.
    n.timeseries('Mid price (by coin)', 'BBO mid per instrument, scoped by $coin.',
                 { h: 9, w: 8, x: 8, y: 5 }, 'currencyUSD', [n.target('navier_bbo_mid_px{service="navier",coin=~"$coin"}', '{{coin}}')], n.band),
    n.timeseries('Spread (bps, by coin)', 'Relative top-of-book spread per coin; red glow = wide.',
                 { h: 9, w: 8, x: 16, y: 5 }, 'none', [n.target('navier_bbo_spread_bps{service="navier",coin=~"$coin"}', '{{coin}}')], n.glow)
    + n.overrides([n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')]),

    // ── Inventory (per-coin breakdown of Net inventory) + the single coupled fills plot.
    n.bargauge('Inventory by coin', 'Signed position per coin (szi) — the breakdown of Net inventory (Σ) above. Long right (green), short left (red), centred on flat.',
               { h: 5, w: 8, x: 8, y: 14 }, 'short', [n.target('navier_position_szi{service="navier",coin=~"$coin"}', '{{coin}}')],
               -0.1, 0.1, [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']]),
    n.timeseries('Fills /sec (bid · ask · total)', 'Our fill rate — bid (green) vs ask (red), with total (amber). Persistent bid/ask skew ⇒ inventory drifting; total is the throughput.',
                 { h: 5, w: 8, x: 16, y: 14 }, 'ops',
                 [
                   n.target('rate(navier_fills_total{service="navier",side="bid"}[1m])', 'bid', 'A'),
                   n.target('rate(navier_fills_total{service="navier",side="ask"}[1m])', 'ask', 'B'),
                   n.target('sum(rate(navier_fills_total{service="navier"}[1m]))', 'total', 'C'),
                 ], n.glow)
    + n.overrides([n.fixColor('bid', 'green'), n.fixColor('ask', 'red'), n.fixColor('total', 'amber')]),

    n.heatmap('Spread heatmap (bps × time)', 'Spread density over time — bright bands = which instrument is blowing out.',
              { h: 5, w: 16, x: 8, y: 19 }, 'none', [n.target('navier_bbo_spread_bps{service="navier",coin=~"$coin"}', '{{coin}}')], 'Turbo'),
  ],
}
