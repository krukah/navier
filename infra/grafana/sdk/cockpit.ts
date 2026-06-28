// Cockpit — THE global view, organised by OWNERSHIP (personal vs public), gap-free via the layout
// combinator. ACCOUNT → EXECUTION → MARKET → SYSTEM. Prices full-precision, rates in Hz.
import * as n from './lib';

const s = '{service="navier"}';
const sc = '{service="navier",coin=~"$coin"}';
const fills = (side: string) =>
  `last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px" | msg="fill" | side="${side}" | unwrap px [$__interval])`;

let d = n.dashboard('navier-cockpit', 'Cockpit', 'now-30m').variables([n.coinVar()]);

for (const p of n.stack([
  // ═══ ACCOUNT (personal): money & position.
  n.section('Account'),
  n.lane(4, [
    n.cell(4, n.bignum({ title: 'Account value', description: 'Margin + uPnL, USDC — the headline.', unit: 'currencyUSD', target: n.target(`navier_account_value_usdc${s}`, 'acct'), steps: [[null, 'amber']] })),
    n.cell(4, n.bignum({ title: 'Unrealized PnL', description: 'Net open uPnL across $coin. Green profit / red loss.', unit: 'currencyUSD', target: n.target(`sum(navier_unrealized_pnl_usdc${sc})`, 'uPnL'), steps: [[null, 'red'], [0, 'green']], colorMode: 'background' })),
    n.cell(4, n.bignum({ title: 'Fees paid', description: 'Cumulative fees, USDC. Negative = net rebate (green).', unit: 'currencyUSD', target: n.target(`navier_fees_paid_usdc${s}`, 'fees'), steps: [[null, 'green'], [0, 'amber']] })),
    n.cell(4, n.bignum({ title: 'Net inventory (Σ)', description: 'Signed inventory summed across $coin (szi). Hover near flat.', unit: 'short', target: n.target(`sum(navier_position_szi${sc})`, 'net szi'), steps: [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']] })),
    n.cell(4, n.bignum({ title: 'Traded volume', description: 'Cumulative fill notional, USDC.', unit: 'currencyUSD', target: n.target(`navier_fill_notional_usdc_total${s}`, 'traded'), steps: [[null, 'amber']] })),
    n.cell(4, n.bignum({ title: 'Withdrawable', description: 'Free margin, USDC.', unit: 'currencyUSD', target: n.target(`navier_withdrawable_usdc${s}`, 'free'), steps: [[null, 'amber']] })),
  ]),
  n.lane(6, [
    n.cell(6, n.timeseries_({ title: 'Account value', description: 'Margin + uPnL, USDC — the P&L curve with scale.', unit: 'currencyUSD', targets: [n.target(`navier_account_value_usdc${s}`, 'acct')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Unrealized PnL (by coin)', description: 'Open-position uPnL per coin, USDC.', unit: 'currencyUSD', targets: [n.target(`navier_unrealized_pnl_usdc${sc}`, '{{coin}}')], style: n.glow })),
    n.cell(6, n.timeseries_({ title: 'Fees paid (cumulative)', description: 'Running fee total, USDC.', unit: 'currencyUSD', targets: [n.target(`navier_fees_paid_usdc${s}`, 'fees')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Net inventory (Σ szi)', description: 'Signed inventory summed across $coin, over time.', unit: 'short', targets: [n.target(`sum(navier_position_szi${sc})`, 'net szi')], style: n.band })),
  ]),

  // ═══ EXECUTION (personal ∩ public): my actions on the market.
  n.section('Execution'),
  n.lane(3, [
    n.cell(8, n.bignum({ title: 'Fill rate', description: 'Our fills/sec, both sides.', unit: 'hertz', target: n.target(`sum(rate(navier_fills_total${s}[1m]))`, 'fills'), steps: [[null, 'amber']] })),
    n.cell(8, n.bignum({ title: 'Orders resting', description: 'Accepted-to-rest rate.', unit: 'hertz', target: n.target(`rate(navier_orders_resting_total${s}[5m])`, 'rest'), steps: [[null, 'amber']] })),
    n.cell(8, n.bignum({ title: 'Rejects', description: 'Order rejections/sec — flat at zero in steady state.', unit: 'hertz', target: n.target(`rate(navier_orders_rejected_total${s}[5m])`, 'rej'), steps: [[null, 'green'], [0.5, 'amber']] })),
  ]),
  n.lane(13, [
    n.cell(16, n.executions({ title: 'Executions on the tape (mid · buys · sells)', description: 'Market mid (amber) with our fills as points: buys green, sells red, at the price/time they executed. Buys below mid / sells above = capturing spread.', unit: n.pxunit, midExpr: `navier_bbo_mid_px${sc}`, buyExpr: fills('Bid'), sellExpr: fills('Ask'), decimals: n.pxdecimals })),
    n.cell(8, n.bargauge_({ title: 'Inventory by coin', description: 'Per-coin signed position (szi): long right (green), short left (red).', unit: 'short', target: n.target(`navier_position_szi${sc}`, '{{coin}}'), min: -0.1, max: 0.1, steps: [[null, 'red'], [-0.02, 'amber'], [-0.001, 'green'], [0.02, 'amber']] })),
  ]),
  n.lane(10, [
    n.cell(24, n.tape({ title: 'Tape (fills)', description: 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.', lokiExpr: '{service="navier"} | json | fields_message="fill"' })),
  ]),
  n.lane(7, [
    n.cell(12, n.timeseries_({ title: 'Fills (bid · ask · total)', description: 'Bid (green) vs ask (red), with total (amber, behind). Persistent skew ⇒ inventory drifting.', unit: 'hertz',
      targets: [n.target(`sum(rate(navier_fills_total${s}[1m]))`, 'total', 'A'), n.target(`rate(navier_fills_total{service="navier",side="bid"}[1m])`, 'bid', 'B'), n.target(`rate(navier_fills_total{service="navier",side="ask"}[1m])`, 'ask', 'C')],
      style: n.hairline,
      overrides: [
        { name: 'total', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.amber } }, { id: 'custom.fillOpacity', value: 18 }, { id: 'custom.lineWidth', value: 0 }] },
        { name: 'bid', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.green } }, { id: 'custom.lineWidth', value: 2 }] },
        { name: 'ask', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.red } }, { id: 'custom.lineWidth', value: 2 }] },
      ] })),
    n.cell(12, n.timeseries_({ title: 'Order outcomes', description: 'Accepted-to-rest vs rejected /sec. Rejections flat at zero is healthy.', unit: 'hertz',
      targets: [n.target(`rate(navier_orders_resting_total${s}[1m])`, 'accepted', 'A'), n.target(`rate(navier_orders_rejected_total${s}[1m])`, 'rejected', 'B')],
      style: n.hairline, overrides: [n.fixColor('accepted', 'green'), n.fixColor('rejected', 'red')] })),
  ]),

  // ═══ MARKET (public): no P&L — shareable.
  n.section('Market'),
  n.lane(7, [
    n.cell(12, n.timeseries_({ title: 'Spread (bps, by coin)', description: 'Relative top-of-book spread per coin; red glow = wide.', unit: 'none', targets: [n.target(`navier_bbo_spread_bps${sc}`, '{{coin}}')], style: n.glow, overrides: [n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')] })),
    n.cell(12, n.timeseries_({ title: 'Bid / Ask touch', description: 'Per-side top-of-book price.', unit: n.pxunit, decimals: n.pxdecimals, targets: [n.target(`navier_bbo_bid_px${sc}`, 'bid {{coin}}', 'A'), n.target(`navier_bbo_ask_px${sc}`, 'ask {{coin}}', 'B')], style: n.band })),
  ]),
  n.lane(6, [
    n.cell(24, n.heatmap_({ title: 'Spread heatmap (bps × time)', description: 'Bright bands = the instrument blowing out.', unit: 'none', target: n.target(`navier_bbo_spread_bps${sc}`, '{{coin}}'), scheme: 'Turbo' })),
  ]),

  // ═══ SYSTEM (infra): the box.
  n.section('System'),
  n.lane(3, [
    n.cell(12, n.bignum({ title: 'WS reconnects', description: 'Cumulative reconnects — flat is healthy.', unit: 'short', target: n.target(`navier_ws_reconnects_total${s}`, 'reconnects'), steps: [[null, 'green'], [1, 'amber']] })),
    n.cell(12, n.bignum({ title: 'Feed events', description: 'Normalized market-data events/sec, all channels.', unit: 'hertz', target: n.target(`sum(rate(navier_feed_events_total${s}[1m]))`, 'evts'), steps: [[null, 'amber']] })),
  ]),
  n.lane(7, [
    n.cell(12, n.timeseries_({ title: 'Feed throughput (by channel)', description: 'Normalized events/sec by WS channel.', unit: 'hertz', targets: [n.target(`rate(navier_feed_events_total${s}[1m])`, '{{kind}}')], style: n.hairline })),
    n.cell(12, n.timeseries_({ title: 'WS connect / disconnect /min', description: 'Connection churn.', unit: 'hertz', targets: [n.target(`rate(navier_ws_connects_total${s}[5m])`, 'connects', 'A'), n.target(`rate(navier_ws_disconnects_total${s}[5m])`, 'disconnects', 'B')], style: n.hairline, overrides: [n.fixColor('connects', 'green'), n.fixColor('disconnects', 'red')] })),
  ]),
])) d = d.withPanel(p);

export default d;
