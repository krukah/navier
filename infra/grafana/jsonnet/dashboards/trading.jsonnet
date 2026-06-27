// navier — Trading. P&L, inventory, fills, order outcomes, volume.
local n = import '../lib/navier.libsonnet';

local area2 = { drawStyle: 'line', lineWidth: 2, fillOpacity: 10 };
local area2span = area2 { spanNulls: true };
local line = { drawStyle: 'line', lineWidth: 1 };

n.dashboard('navier-trading', 'navier — Trading', 'now-30m')
+ {
  panels: [
    n.timeseries(
      'Account value',
      'Total account value (margin + uPnL), USDC — the P&L curve. Polled from clearinghouseState.',
      { h: 8, w: 12, x: 0, y: 0 }, 'currencyUSD',
      [n.target('navier_account_value_usdc', 'account value')],
      area2,
    ),
    n.timeseries(
      'Unrealized PnL (by coin)',
      'Open-position uPnL in USDC per instrument.',
      { h: 8, w: 12, x: 12, y: 0 }, 'currencyUSD',
      [n.target('navier_unrealized_pnl_usdc', '{{coin}}')],
      area2,
    ),
    n.timeseries(
      'Position (szi, by coin)',
      'Signed inventory per instrument — positive long, negative short. The MM should hover near flat.',
      { h: 8, w: 12, x: 0, y: 8 }, 'short',
      [n.target('navier_position_szi', '{{coin}}')],
      area2span,
    ),
    n.timeseries(
      'Fill rate (by side)',
      'Our fills per second, bid vs ask. A persistent skew means inventory is drifting one way.',
      { h: 8, w: 12, x: 12, y: 8 }, 'ops',
      [n.target('rate(navier_fills_total[1m])', '{{side}}')],
      line,
    ),
    n.timeseries(
      'Order outcomes (accept vs reject)',
      'Resting (accepted) vs rejected orders per second. Rejections should stay flat at zero in steady state.',
      { h: 8, w: 12, x: 0, y: 16 }, 'ops',
      [
        n.target('rate(navier_orders_resting_total[1m])', 'accepted', 'A'),
        n.target('rate(navier_orders_rejected_total[1m])', 'rejected', 'B'),
      ],
      line,
    ),
    n.stat(
      'Traded volume',
      "Cumulative fill notional (USDC). Also tracks progress toward HL's $1M scheduleCancel unlock (dead-man's switch).",
      { h: 8, w: 12, x: 12, y: 16 }, 'currencyUSD',
      [n.target('navier_fill_notional_usdc_total', 'traded')],
    ),
  ],
}
