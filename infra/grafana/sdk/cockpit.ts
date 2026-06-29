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
  // Scalars only (no sparklines — the curves live in the lane below). L→R: account · traded · fees ·
  // realized · uPnL · inventory.
  n.lane(4, [
    n.cell(4, n.bignum({ title: 'Account value', description: 'Margin + uPnL, USDC — the headline.', unit: 'currencyUSD', target: n.target(`navier_account_value_usdc${s}`, 'acct'), steps: [[null, 'amber']], graph: false })),
    n.cell(4, n.bignum({ title: 'Traded volume', description: 'Cumulative fill notional, USDC — venue-derived (userFills), restart-proof.', unit: 'currencyUSD', target: n.target(`navier_traded_volume_usdc${s}`, 'traded'), steps: [[null, 'amber']], graph: false })),
    n.cell(4, n.bignum({ title: 'Fees paid', description: 'Cumulative fees, USDC — venue-derived, restart-proof. Negative = net rebate (green).', unit: 'currencyUSD', target: n.target(`navier_fees_usdc${s}`, 'fees'), steps: [[null, 'green'], [0, 'amber']], graph: false })),
    n.cell(4, n.bignum({ title: 'Realized PnL', description: 'Cumulative closed PnL, USDC — venue-derived (userFills closedPnl), restart-proof.', unit: 'currencyUSD', target: n.target(`navier_realized_pnl_usdc${s}`, 'realized'), steps: [[null, 'red'], [0, 'green']], graph: false })),
    n.cell(4, n.bignum({ title: 'Unrealized PnL', description: 'Net open uPnL across $coin. Green profit / red loss.', unit: 'currencyUSD', target: n.target(`sum(navier_unrealized_pnl_usdc${sc})`, 'uPnL'), steps: [[null, 'red'], [0, 'green']], graph: false })),
    n.cell(4, n.bignum({ title: 'Net inventory (Σ)', description: 'Signed inventory summed across $coin (szi). Hover near flat.', unit: 'short', target: n.target(`sum(navier_position_szi${sc})`, 'net szi'), steps: [[null, 'red'], [-0.05, 'amber'], [-0.001, 'green'], [0.05, 'amber']], graph: false })),
  ]),
  // Curves, ordered to track the scalars above: account · fees · inventory · uPnL.
  n.lane(6, [
    n.cell(6, n.timeseries_({ title: 'Account value', description: 'Margin + uPnL, USDC — the P&L curve with scale.', unit: 'currencyUSD', targets: [n.target(`navier_account_value_usdc${s}`, 'acct')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Realized + fees (cumulative)', description: 'Venue-derived closed PnL (green) and fees (amber), USDC — restart-proof.', unit: 'currencyUSD', targets: [n.target(`navier_realized_pnl_usdc${s}`, 'realized', 'A'), n.target(`navier_fees_usdc${s}`, 'fees', 'B')], style: n.band, overrides: [n.fixColor('realized', 'green'), n.fixColor('fees', 'amber')] })),
    n.cell(6, n.timeseries_({ title: 'Net inventory (Σ szi)', description: 'Signed inventory summed across $coin, over time.', unit: 'short', targets: [n.target(`sum(navier_position_szi${sc})`, 'net szi')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Unrealized PnL (by coin)', description: 'Open-position uPnL per coin, USDC.', unit: 'currencyUSD', targets: [n.target(`navier_unrealized_pnl_usdc${sc}`, '{{coin}}')], style: n.glow })),
  ]),

  // ═══ RISK (personal): distance to the cross-margin wall. ratio → 1 = liquidation.
  n.section('Risk'),
  // Scalars, then their curves directly below — columns 0–6 / 6–12 align across both lanes so the
  // Margin-ratio and Effective-leverage charts sit under their scalars (the Account pattern). The
  // three posture scalars (maint · posture · poll) fill the top-right; distance-to-liq and
  // liquidation price fill the bottom-right.
  n.lane(4, [
    n.cell(6, n.bargauge_({ title: 'Margin ratio', description: 'Maintenance margin ÷ account value. Liquidation at 1.0; guard widens 0.5 / halts 0.7 / kills 0.85.', unit: 'percentunit', min: 0, max: 1, target: n.target(`navier_margin_ratio${s}`, 'ratio'), steps: [[null, 'green'], [0.5, 'amber'], [0.7, '#FF6D00'], [0.85, 'red']] })),
    n.cell(6, n.bignum({ title: 'Effective leverage', description: 'Total notional ÷ account value — the real liquidation driver (not the per-asset leverage setting).', unit: 'short', target: n.target(`navier_effective_leverage${s}`, 'lev'), steps: [[null, 'green'], [2, 'amber'], [5, 'red']] })),
    n.cell(4, n.bignum({ title: 'Maintenance margin', description: 'Cross maintenance margin used, USDC — the floor account value may not cross.', unit: 'currencyUSD', target: n.target(`navier_maintenance_margin_usdc${s}`, 'maint'), steps: [[null, 'amber']] })),
    n.cell(4, n.bignum({ title: 'Margin posture', description: 'Guard verdict: 0 Normal · 1 Widen · 2 Halt · 3 Kill.', unit: 'short', target: n.target(`navier_margin_posture${s}`, 'posture'), steps: [[null, 'green'], [1, 'amber'], [2, '#FF6D00'], [3, 'red']], colorMode: 'background' })),
    n.cell(4, n.bignum({ title: 'Poll errors', description: 'Failed clearinghouseState polls — a run of these makes account gauges go stale.', unit: 'short', target: n.target(`navier_account_poll_errors_total${s}`, 'errs'), steps: [[null, 'green'], [1, 'red']] })),
  ]),
  n.lane(6, [
    n.cell(6, n.timeseries_({ title: 'Margin ratio', description: 'Maintenance ÷ account value over time. The 0.5/0.7/0.85 guard bands.', unit: 'percentunit', targets: [n.target(`navier_margin_ratio${s}`, 'ratio')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Effective leverage', description: 'Total notional ÷ account value, over time.', unit: 'short', targets: [n.target(`navier_effective_leverage${s}`, 'lev')], style: n.band })),
    n.cell(6, n.timeseries_({ title: 'Distance to liquidation (by coin)', description: 'Fractional mark→liquidation gap per coin; smaller = closer to the wall.', unit: 'percentunit', targets: [n.target(`navier_liquidation_distance${sc}`, '{{coin}}')], style: n.glow })),
    n.cell(6, n.timeseries_({ title: 'Liquidation price (by coin)', description: 'Venue-reported liquidation price per coin.', unit: n.pxunit, decimals: n.pxdecimals, targets: [n.target(`navier_liquidation_px${sc}`, '{{coin}}')], style: n.band })),
  ]),

  // ═══ EXECUTION (personal ∩ public): my actions on the market. Two columns, gap-free.
  n.section('Execution'),
  n.lane(13, [
    n.cell(12, n.executions({ title: 'Executions on the tape (mid · buys · sells)', description: 'Market mid (amber) with our fills as points: buys green, sells red, at the price/time they executed. Buys below mid / sells above = capturing spread.', unit: n.pxunit, midExpr: `navier_bbo_mid_px${sc}`, buyExpr: fills('Bid'), sellExpr: fills('Ask'), decimals: n.pxdecimals })),
    n.cell(12, n.tape({ title: 'Tape (fills)', description: 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.', lokiExpr: '{service="navier"} | json | fields_message="fill"' })),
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
    n.cell(12, n.timeseries_({ title: 'Order outcomes (accepted · rejected · total)', description: 'Accepted-to-rest (green) vs rejected (red) /sec, with total (amber, behind). Rejections flat at zero is healthy.', unit: 'hertz',
      targets: [n.target(`sum(rate(navier_orders_resting_total${s}[1m])) + sum(rate(navier_orders_rejected_total${s}[1m]))`, 'total', 'A'), n.target(`rate(navier_orders_resting_total${s}[1m])`, 'accepted', 'B'), n.target(`rate(navier_orders_rejected_total${s}[1m])`, 'rejected', 'C')],
      style: n.hairline,
      overrides: [
        { name: 'total', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.amber } }, { id: 'custom.fillOpacity', value: 18 }, { id: 'custom.lineWidth', value: 0 }] },
        { name: 'accepted', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.green } }, { id: 'custom.lineWidth', value: 2 }] },
        { name: 'rejected', props: [{ id: 'color', value: { mode: 'fixed', fixedColor: n.c.red } }, { id: 'custom.lineWidth', value: 2 }] },
      ] })),
  ]),

  // ═══ MARKET (public): no P&L — shareable.
  n.section('Market'),
  n.lane(7, [
    n.cell(12, n.timeseries_({ title: 'Spread (bps, by coin)', description: 'Relative top-of-book spread per coin; red glow = wide. Y-axis capped at 20 bps — spikes clip.', unit: 'none', max: 20, targets: [n.target(`navier_bbo_spread_bps${sc}`, '{{coin}}')], style: n.glow, overrides: [n.fixColor('BTC', 'amber'), n.fixColor('ETH', 'cyan'), n.fixColor('SOL', 'magenta')] })),
    n.cell(12, n.timeseries_({ title: 'Bid / Ask touch', description: 'Per-side top-of-book price.', unit: n.pxunit, decimals: n.pxdecimals, targets: [n.target(`navier_bbo_bid_px${sc}`, 'bid {{coin}}', 'A'), n.target(`navier_bbo_ask_px${sc}`, 'ask {{coin}}', 'B')], style: n.band })),
  ]),

  // ═══ SYSTEM (infra): the box.
  n.section('System'),
  n.lane(7, [
    n.cell(12, n.timeseries_({ title: 'Feed throughput (by channel)', description: 'Normalized events/sec by WS channel.', unit: 'hertz', targets: [n.target(`rate(navier_feed_events_total${s}[1m])`, '{{kind}}')], style: n.hairline })),
    n.cell(12, n.timeseries_({ title: 'WS connect / disconnect /min', description: 'Connection churn.', unit: 'hertz', targets: [n.target(`rate(navier_ws_connects_total${s}[5m])`, 'connects', 'A'), n.target(`rate(navier_ws_disconnects_total${s}[5m])`, 'disconnects', 'B')], style: n.hairline, overrides: [n.fixColor('connects', 'green'), n.fixColor('disconnects', 'red')] })),
  ]),
])) d = d.withPanel(p);

export default d;
