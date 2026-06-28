// Cockpit. THE global view — dense, GAP-FREE (the n.stack/lane/cell combinator computes every
// gridPos), organised by OWNERSHIP so personal and public info are decoupled:
//   ACCOUNT (personal money/position) → EXECUTION (my actions on the market) →
//   MARKET (public, no P&L) → SYSTEM (the box).
// Prices use n.pxunit (full precision, no $1.57K abbreviation); rates are Hz; now-30m.
local n = import '../lib/navier.libsonnet';

local s = '{service="navier"}';
local sc = '{service="navier",coin=~"$coin"}';
local fills(side) =
  'last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px"'
  + ' | msg="fill" | side="' + side + '" | unwrap px [$__interval])';
local px(panel) = panel + n.dec(n.pxdecimals);  // attach the standard price precision

n.dashboard('navier-cockpit', 'Cockpit', 'now-30m')
+ n.withCoinVar()
+ {
  panels: n.stack([
    // ═══ ACCOUNT (personal): money & position — "how am I doing".
    n.section('Account'),
    n.lane(4, [
      n.cell(4, n.bignum('Account value', 'Margin + uPnL, USDC — the headline.', n.ph, 'currencyUSD',
        [n.target('navier_account_value_usdc' + s, 'acct')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Unrealized PnL', 'Net open uPnL across $coin. Green profit / red loss.', n.ph, 'currencyUSD',
        [n.target('sum(navier_unrealized_pnl_usdc' + sc + ')', 'uPnL')], [[null, 'red'], [0, 'green']], 'background')),
      n.cell(4, n.bignum('Fees paid', 'Cumulative fees, USDC. Negative = net rebate (green).', n.ph, 'currencyUSD',
        [n.target('navier_fees_paid_usdc' + s, 'fees')], [[null, 'green'], [0, 'amber']], 'value')),
      n.cell(4, n.bignum('Net inventory (Σ)', 'Signed inventory summed across $coin (szi). Hover near flat.', n.ph, 'short',
        [n.target('sum(navier_position_szi' + sc + ')', 'net szi')], [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], 'value')),
      n.cell(4, n.bignum('Traded volume', 'Cumulative fill notional, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_fill_notional_usdc_total' + s, 'traded')], [[null, 'amber']], 'value')),
      n.cell(4, n.bignum('Withdrawable', 'Free margin, USDC.', n.ph, 'currencyUSD',
        [n.target('navier_withdrawable_usdc' + s, 'free')], [[null, 'amber']], 'value')),
    ]),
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

    // ═══ EXECUTION (personal ∩ public): my actions on the market — "what am I doing".
    n.section('Execution'),
    n.lane(3, [
      n.cell(8, n.bignum('Fill rate', 'Our fills/sec, both sides.', n.ph, 'hertz',
        [n.target('sum(rate(navier_fills_total' + s + '[1m]))', 'fills')], [[null, 'amber']], 'value')),
      n.cell(8, n.bignum('Orders resting', 'Accepted-to-rest rate.', n.ph, 'hertz',
        [n.target('rate(navier_orders_resting_total' + s + '[5m])', 'rest')], [[null, 'amber']], 'value')),
      n.cell(8, n.bignum('Rejects', 'Order rejections/sec — flat at zero in steady state.', n.ph, 'hertz',
        [n.target('rate(navier_orders_rejected_total' + s + '[5m])', 'rej')], [[null, 'green'], [0.5, 'amber']], 'value')),
    ]),
    n.lane(13, [
      n.cell(16, px(n.executions('Executions on the tape (mid · buys · sells)',
        'Market mid (amber) with our fills as points: buys green, sells red, at the price/time they executed. Buys below mid / sells above = capturing spread.',
        n.ph, n.pxunit, 'navier_bbo_mid_px' + sc, fills('Bid'), fills('Ask')))),
      n.cell(8, n.bargauge('Inventory by coin', 'Per-coin signed position (szi): long right (green), short left (red).', n.ph, 'short',
        [n.target('navier_position_szi' + sc, '{{coin}}')], -0.1, 0.1, [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']])),
    ]),
    n.lane(10, [
      n.cell(24, n.tape('Tape (fills)', 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.',
        '{service="navier"} | json | fields_message="fill"')),
    ]),
    n.lane(7, [
      // total drawn FIRST (behind) as a faint area; bid/ask as crisp lines on top.
      n.cell(12, n.timeseries('Fills (bid · ask · total)', 'Bid (green) vs ask (red), with total (amber, behind). Persistent skew ⇒ inventory drifting.', n.ph, 'hertz',
        [n.target('sum(rate(navier_fills_total{service="navier"}[1m]))', 'total', 'A'),
         n.target('rate(navier_fills_total{service="navier",side="bid"}[1m])', 'bid', 'B'),
         n.target('rate(navier_fills_total{service="navier",side="ask"}[1m])', 'ask', 'C')], n.hairline)
        + n.overrides([
          { matcher: { id: 'byName', options: 'total' }, properties: [
            { id: 'color', value: { mode: 'fixed', fixedColor: n.c.amber } },
            { id: 'custom.fillOpacity', value: 18 }, { id: 'custom.lineWidth', value: 0 }] },
          { matcher: { id: 'byName', options: 'bid' }, properties: [
            { id: 'color', value: { mode: 'fixed', fixedColor: n.c.green } }, { id: 'custom.lineWidth', value: 2 }] },
          { matcher: { id: 'byName', options: 'ask' }, properties: [
            { id: 'color', value: { mode: 'fixed', fixedColor: n.c.red } }, { id: 'custom.lineWidth', value: 2 }] },
        ])),
      n.cell(12, n.timeseries('Order outcomes', 'Accepted-to-rest vs rejected /sec. Rejections flat at zero is healthy.', n.ph, 'hertz',
        [n.target('rate(navier_orders_resting_total' + s + '[1m])', 'accepted', 'A'),
         n.target('rate(navier_orders_rejected_total' + s + '[1m])', 'rejected', 'B')], n.hairline)
        + n.overrides([n.fixColor('accepted', 'green'), n.fixColor('rejected', 'red')])),
    ]),

    // ═══ MARKET (public): no P&L — shareable.
    n.section('Market'),
    n.lane(7, [
      n.cell(12, n.timeseries('Spread (bps, by coin)', 'Relative top-of-book spread per coin; red glow = wide.', n.ph, 'none',
        [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], n.glow)
        + n.overrides([n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')])),
      n.cell(12, px(n.timeseries('Bid / Ask touch', 'Per-side top-of-book price.', n.ph, n.pxunit,
        [n.target('navier_bbo_bid_px' + sc, 'bid {{coin}}', 'A'),
         n.target('navier_bbo_ask_px' + sc, 'ask {{coin}}', 'B')], n.band))
        + n.overrides([n.fixColor('bid ETH', 'green'), n.fixColor('ask ETH', 'red')])),
    ]),
    n.lane(6, [
      n.cell(24, n.heatmap('Spread heatmap (bps × time)', 'Bright bands = the instrument blowing out.', n.ph, 'none',
        [n.target('navier_bbo_spread_bps' + sc, '{{coin}}')], 'Turbo')),
    ]),

    // ═══ SYSTEM (infra): the box.
    n.section('System'),
    n.lane(3, [
      n.cell(12, n.bignum('WS reconnects', 'Cumulative reconnects — flat is healthy.', n.ph, 'short',
        [n.target('navier_ws_reconnects_total' + s, 'reconnects')], [[null, 'green'], [1, 'amber']], 'value')),
      n.cell(12, n.bignum('Feed events', 'Normalized market-data events/sec, all channels.', n.ph, 'hertz',
        [n.target('sum(rate(navier_feed_events_total' + s + '[1m]))', 'evts')], [[null, 'amber']], 'value')),
    ]),
    n.lane(7, [
      n.cell(12, n.timeseries('Feed throughput (by channel)', 'Normalized events/sec by WS channel.', n.ph, 'hertz',
        [n.target('rate(navier_feed_events_total' + s + '[1m])', '{{kind}}')], n.hairline)),
      n.cell(12, n.timeseries('WS connect / disconnect /min', 'Connection churn.', n.ph, 'hertz',
        [n.target('rate(navier_ws_connects_total' + s + '[5m])', 'connects', 'A'),
         n.target('rate(navier_ws_disconnects_total' + s + '[5m])', 'disconnects', 'B')], n.hairline)
        + n.overrides([n.fixColor('connects', 'green'), n.fixColor('disconnects', 'red')])),
    ]),
  ]),
}
