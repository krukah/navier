// Cockpit. THE global view — dense by design and GAP-FREE: built with the layout combinator
// (n.stack/band/cell), so every panel's gridPos is computed from band heights + cell widths that
// sum to 24. Panels carry no coordinates (n.ph) — a gap or overlap is impossible to author.
// Money strip + health strip → balances-over-time → execution + full-width tape → market/flow →
// runtime. now-30m so trends + recent fills both read; $coin scopes per-coin panels.
local n = import '../lib/navier.libsonnet';

local s = '{service="navier"}';
local sc = '{service="navier",coin=~"$coin"}';
local fills(side) =
  'last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px"'
  + ' | msg="fill" | side="' + side + '" | unwrap px [$__interval])';

n.dashboard('navier-cockpit', 'Cockpit', 'now-30m')
+ n.withCoinVar()
+ {
  panels: n.stack([
    // ── Strip 1: money. Headline numbers (most-recent value).
    n.lane(4, [
      n.cell(4, n.bignum('Account value', 'Margin + uPnL, USDC — the headline.', n.ph, 'currencyUSD',
        [n.target('navier_account_value_usdc' + s, 'acct')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Unrealized PnL', 'Net open uPnL across $coin. Green profit / red loss.', n.ph, 'currencyUSD',
        [n.target('sum(navier_unrealized_pnl_usdc' + sc + ')', 'uPnL')], [[null, 'red'], [0, 'green']], 'background')),
      n.cell(4, n.bignum('Fees paid', 'Cumulative fees, USDC. Negative = net rebate (green).', n.ph, 'currencyUSD',
        [n.target('navier_fees_paid_usdc' + s, 'fees')], [[null, 'green'], [0, 'amber']], 'value')),
      n.cell(4, n.bignum('Net inventory (Σ)', 'Signed inventory summed across $coin (szi). Hover near flat.', n.ph, 'short',
        [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], 'value')),
      n.cell(4, n.bignum('Spread', 'Mean BBO spread across $coin, bps.', n.ph, 'none',
        [n.target('avg(navier_bbo_spread_bps' + sc + ')', 'bps')], [[null, 'green'], [3, 'amber'], [8, 'red']], 'value')),
      n.cell(4, n.bignum('Traded volume', 'Cumulative fill notional, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_fill_notional_usdc_total' + s, 'traded')], [[null, 'amber']], 'value')),
    ]),

    // ── Strip 2: health. Only data-backed live metrics (hot-loop/ring need the Drain wired in
    // trade mode — a separate engine follow-up — so they're omitted rather than left as dead tiles).
    n.lane(3, [
      n.cell(4, n.bignum('Fill rate', 'Our fills/sec, both sides.', n.ph, 'ops',
        [n.target('sum(rate(navier_fills_total' + s + '[1m]))', 'fills/s')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Orders resting /s', 'Accepted-to-rest rate.', n.ph, 'ops',
        [n.target('rate(navier_orders_resting_total' + s + '[5m])', 'rest/s')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Rejects /s', 'Order rejections/sec — flat at zero in steady state.', n.ph, 'ops',
        [n.target('rate(navier_orders_rejected_total' + s + '[5m])', 'rej/s')], [[null, 'green'], [0.5, 'amber']], 'value')),
      n.cell(4, n.bignum('WS reconnects', 'Cumulative reconnects — flat is healthy.', n.ph, 'short',
        [n.target('navier_ws_reconnects_total' + s, 'reconnects')], [[null, 'green'], [1, 'amber']], 'value')),
      n.cell(4, n.bignum('Feed evts /s', 'Normalized market-data events/sec, all channels.', n.ph, 'ops',
        [n.target('sum(rate(navier_feed_events_total' + s + '[1m]))', 'evts/s')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Withdrawable', 'Free margin, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_withdrawable_usdc' + s, 'free')], [[null, 'amber']], 'value')),
    ]),

    // ── Balances & P&L over time: scaled companions to the strip (real Y axes, not axis-less sparklines).
    n.section('Balances & P&L over time'),
    n.lane(6, [
      n.cell(6, n.timeseries('Account value', 'Margin + uPnL, USDC — the P&L curve with scale.', n.ph, 'currencyUSD',
        [n.target('navier_account_value_usdc' + s, 'acct')], n.band)),
      n.cell(6, n.timeseries('Unrealized PnL (by coin)', 'Open-position uPnL per coin, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_unrealized_pnl_usdc' + sc, '{{coin}}')], n.glow)),
      n.cell(6, n.timeseries('Fees paid (cumulative)', 'Running fee total, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_fees_paid_usdc' + s, 'fees')], n.band)),
      n.cell(6, n.timeseries('Net inventory (Σ szi)', 'Signed inventory summed across $coin, over time.', n.ph, 'short',
        [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], n.band)),
    ]),

    // ── Execution: the centrepiece chart + the inventory ladder beside it.
    n.section('Execution'),
    n.lane(13, [
      n.cell(16, n.executions('Executions on the tape (mid · buys · sells)',
        'Market mid (amber) with our fills as points: buys green, sells red, at the price/time they executed. Buys below mid / sells above = capturing spread.',
        n.ph, 'currencyUSD', 'navier_bbo_mid_px' + sc, fills('Bid'), fills('Ask'))),
      n.cell(8, n.bargauge('Inventory by coin', 'Per-coin signed position (szi): long right (green), short left (red).', n.ph, 'short',
        [n.target('navier_position_szi' + sc, '{{coin}}')], -0.1, 0.1, [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']])),
    ]),

    // ── The Tape, full width + formatted as a table (Time · Side · Px · Size · Fee).
    n.section('Tape'),
    n.lane(10, [
      n.cell(24, n.tape('Tape (fills)', 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.',
        '{service="navier"} | json | fields_message="fill"')),
    ]),

    // ── Market & flow.
    n.section('Market & flow'),
    n.lane(7, [
      n.cell(12, n.timeseries('Spread (bps, by coin)', 'Relative top-of-book spread per coin; red glow = wide.', n.ph, 'none',
        [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], n.glow)
        + n.overrides([n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')])),
      n.cell(12, n.timeseries('Fills /sec (bid · ask · total)', 'Bid (green) vs ask (red), with total (amber). Persistent skew ⇒ inventory drifting.', n.ph, 'ops',
        [n.target('rate(navier_fills_total{service="navier",side="bid"}[1m])', 'bid', 'A'),
         n.target('rate(navier_fills_total{service="navier",side="ask"}[1m])', 'ask', 'B'),
         n.target('sum(rate(navier_fills_total{service="navier"}[1m]))', 'total', 'C')], n.glow)
        + n.overrides([n.fixColor('bid', 'green'), n.fixColor('ask', 'red'), n.fixColor('total', 'amber')])),
    ]),
    n.lane(6, [
      n.cell(24, n.heatmap('Spread heatmap (bps × time)', 'Bright bands = the instrument blowing out.', n.ph, 'none',
        [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], 'Turbo')),
    ]),

    // ── Runtime: only data-backed panels (feed + connection churn). Jitter/ring await the Drain.
    n.section('Runtime'),
    n.lane(7, [
      n.cell(12, n.timeseries('Feed throughput (by channel)', 'Normalized events/sec by WS channel.', n.ph, 'ops',
        [n.target('rate(navier_feed_events_total' + s + '[1m])', '{{kind}}')], n.hairline)),
      n.cell(12, n.timeseries('WS connect / disconnect /min', 'Connection churn.', n.ph, 'ops',
        [n.target('rate(navier_ws_connects_total' + s + '[5m])', 'connects', 'A'),
         n.target('rate(navier_ws_disconnects_total' + s + '[5m])', 'disconnects', 'B')], n.hairline)
        + n.overrides([n.fixColor('connects', 'green'), n.fixColor('disconnects', 'red')])),
    ]),
  ]),
}
