// Executions — the deep "tape chart": full-width mid + buy/sell markers, with the fills table below.
import * as n from './lib';

const fills = (side: string) =>
  `last_over_time({service="navier"} | json msg="fields.message", side="fields.side", px="fields.px" | msg="fill" | side="${side}" | unwrap px [$__interval])`;

let d = n.dashboard('navier-executions', 'Executions', 'now-1h');

for (const p of n.stack([
  n.lane(15, [
    n.cell(24, n.executions({
      title: 'Executions on the tape (mid · buys · sells)',
      description: 'Market mid (amber line) with our fills as points where they executed: buys green, sells red. Buy markers below mid / sell markers above mid = capturing spread; the inverse = adverse fills.',
      unit: n.pxunit, midExpr: 'navier_bbo_mid_px{service="navier"}', buyExpr: fills('Bid'), sellExpr: fills('Ask'), decimals: n.pxdecimals,
    })),
  ]),
  n.lane(10, [
    n.cell(24, n.tape({ title: 'Tape (fills)', description: 'Every fill: side (BID green / ASK red), price, size, fee. Newest on top.', lokiExpr: '{service="navier"} | json | fields_message="fill"' })),
  ]),
])) d = d.withPanel(p);

export default d;
