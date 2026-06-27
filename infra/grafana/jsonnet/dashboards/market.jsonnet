// Market. Top-of-book per coin: mid, spread, bid/ask bands, feed throughput.
local n = import '../lib/navier.libsonnet';

local area2span = { drawStyle: 'line', lineWidth: 2, fillOpacity: 10, spanNulls: true };
local line = { drawStyle: 'line', lineWidth: 1 };

n.dashboard('navier-market', 'Market', 'now-30m')
+ {
  panels: [
    n.timeseries(
      'Mid price (by coin)',
      'BBO mid ((bid+ask)/2) per instrument, from the normalized bbo feed.',
      { h: 8, w: 12, x: 0, y: 0 }, 'currencyUSD',
      [n.target('navier_bbo_mid_px', '{{coin}}')],
      area2span,
    ),
    n.timeseries(
      'Spread (bps, by coin)',
      'Relative top-of-book spread (ask-bid)/mid in basis points. Widens on volatility/thin book.',
      { h: 8, w: 12, x: 12, y: 0 }, 'none',
      [n.target('navier_bbo_spread_bps', '{{coin}}')],
      line,
    ),
    n.timeseries(
      'Bid / Ask touch',
      'Per-side touch prices. Pick one coin via the legend to read the band cleanly.',
      { h: 8, w: 12, x: 0, y: 8 }, 'currencyUSD',
      [
        n.target('navier_bbo_bid_px', 'bid {{coin}}', 'A'),
        n.target('navier_bbo_ask_px', 'ask {{coin}}', 'B'),
      ],
      area2span,
    ),
    n.timeseries(
      'Feed throughput (by channel)',
      'Normalized market-data events per second by channel — book/bbo/trades/asset_ctx.',
      { h: 8, w: 12, x: 12, y: 8 }, 'ops',
      [n.target('rate(navier_feed_events_total[1m])', '{{kind}}')],
      line,
    ),
  ],
}
