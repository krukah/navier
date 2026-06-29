// Shared dashboard helpers — the DRY layer, ported from navier.libsonnet to the Grafana Foundation
// SDK (TypeScript). Same house language: true-black, semantic-neon, density over chrome, and a
// gap-free layout combinator (stack/lane/cell/section). One toolchain with the Pulumi/AWS IaC.
import { DashboardBuilder, DashboardLinkBuilder, ThresholdsConfigBuilder, QueryVariableBuilder, FieldColorBuilder, ThresholdsMode, FieldColorModeId, DashboardCursorSync } from '@grafana/grafana-foundation-sdk/dashboard';
import type { DynamicConfigValue, Panel } from '@grafana/grafana-foundation-sdk/dashboard';
import type { Builder } from '@grafana/grafana-foundation-sdk/cog';
import * as timeseries from '@grafana/grafana-foundation-sdk/timeseries';
import * as stat from '@grafana/grafana-foundation-sdk/stat';
import * as bargauge from '@grafana/grafana-foundation-sdk/bargauge';
import * as heatmap from '@grafana/grafana-foundation-sdk/heatmap';
import * as table from '@grafana/grafana-foundation-sdk/table';
import * as text from '@grafana/grafana-foundation-sdk/text';
import { DataqueryBuilder as PromQuery } from '@grafana/grafana-foundation-sdk/prometheus';
import { DataqueryBuilder as LokiQuery } from '@grafana/grafana-foundation-sdk/loki';
import { ReduceDataOptionsBuilder } from '@grafana/grafana-foundation-sdk/common';

// ── Datasource refs (uids match infra/grafana/provisioning/datasources/datasources.yml).
const PROM = { type: 'prometheus', uid: 'prometheus' };
const LOKI = { type: 'loki', uid: 'loki' };
const MIXED = { type: 'datasource', uid: '-- Mixed --' };

// ── Palette. Semantic, not decorative: colour means direction/health.
export const c = {
  amber: '#FFB000', green: '#00E676', red: '#FF1744',
  cyan: '#00B0FF', magenta: '#E040FB', dim: '#5A5A5A',
} as const;
type ColorKey = keyof typeof c;
const col = (k: string): string => (k in c ? (c as Record<string, string>)[k] : k);

// ── Standardized PRICE format: full precision, no $1.57K abbreviation.
export const pxunit = 'locale';
export const pxdecimals = 2;

type PanelB = Builder<Panel>;
type Step = [number | null, string];

// ── Targets (carry their own datasource so they also work inside a Mixed panel).
export const target = (expr: string, legend?: string, refId = 'A') => {
  let q = new PromQuery().datasource(PROM).expr(expr).refId(refId);
  if (legend !== undefined) q = q.legendFormat(legend);
  return q;
};
export const lokiTarget = (expr: string, refId = 'A', legend?: string) => {
  let q = new LokiQuery().datasource(LOKI).expr(expr).refId(refId);
  if (legend !== undefined) q = q.legendFormat(legend);
  return q;
};

// ── Threshold ramp + per-series colour override.
export const thresholds = (steps: Step[]) =>
  new ThresholdsConfigBuilder().mode(ThresholdsMode.Absolute).steps(steps.map(([value, k]) => ({ value, color: col(k) })));
export const fixColor = (name: string, k: string): { name: string; props: DynamicConfigValue[] } =>
  ({ name, props: [{ id: 'color', value: { mode: 'fixed', fixedColor: col(k) } }] });

// ── timeseries line styles (replace the jsonnet `custom` blobs).
type Style = (b: timeseries.PanelBuilder) => timeseries.PanelBuilder;
export const glow: Style = (b) => b.drawStyle('line' as any).lineWidth(2).fillOpacity(14).gradientMode('opacity' as any).showPoints('never' as any).spanNulls(false);
export const hairline: Style = (b) => b.drawStyle('line' as any).lineWidth(1).fillOpacity(0).showPoints('never' as any);
export const band: Style = (b) => b.drawStyle('line' as any).lineWidth(2).fillOpacity(8).gradientMode('opacity' as any).showPoints('never' as any).spanNulls(true);

const applyOverrides = <T extends { overrideByName(n: string, p: DynamicConfigValue[]): T }>(b: T, ovs: { name: string; props: DynamicConfigValue[] }[]): T =>
  ovs.reduce((acc, o) => acc.overrideByName(o.name, o.props), b);

// ── Panels. Each returns a builder WITHOUT gridPos — the layout assigns it.
export const timeseries_ = (o: { title: string; description: string; unit: string; targets: any[]; style?: Style; overrides?: { name: string; props: DynamicConfigValue[] }[]; decimals?: number; min?: number; max?: number }): PanelB => {
  let b = new timeseries.PanelBuilder().title(o.title).description(o.description).datasource(PROM).unit(o.unit);
  for (const t of o.targets) b = b.withTarget(t);
  if (o.style) b = o.style(b);
  if (o.decimals !== undefined) b = b.decimals(o.decimals);
  if (o.min !== undefined) b = b.min(o.min);
  if (o.max !== undefined) b = b.max(o.max);
  if (o.overrides) b = applyOverrides(b, o.overrides);
  return b;
};

export const bignum = (o: { title: string; description: string; unit: string; target: any; steps?: Step[]; colorMode?: string; graph?: boolean }): PanelB =>
  new stat.PanelBuilder().title(o.title).description(o.description).datasource(PROM).unit(o.unit)
    .withTarget(o.target)
    .colorScheme(new FieldColorBuilder().mode(FieldColorModeId.Thresholds))
    .thresholds(thresholds(o.steps ?? [[null, 'amber']]))
    .colorMode((o.colorMode ?? 'value') as any)
    .graphMode(((o.graph ?? true) ? 'area' : 'none') as any).textMode('value' as any).justifyMode('auto' as any)
    .reduceOptions(new ReduceDataOptionsBuilder().calcs(['lastNotNull']));

export const stat_ = (o: { title: string; description: string; unit: string; target: any }): PanelB =>
  new stat.PanelBuilder().title(o.title).description(o.description).datasource(PROM).unit(o.unit).withTarget(o.target);

export const bargauge_ = (o: { title: string; description: string; unit: string; target: any; min: number; max: number; steps: Step[] }): PanelB =>
  new bargauge.PanelBuilder().title(o.title).description(o.description).datasource(PROM).unit(o.unit)
    .withTarget(o.target).min(o.min).max(o.max)
    .thresholds(thresholds(o.steps))
    .orientation('horizontal' as any).displayMode('gradient' as any).valueMode('color' as any).showUnfilled(true)
    .reduceOptions(new ReduceDataOptionsBuilder().calcs(['lastNotNull']));

export const heatmap_ = (o: { title: string; description: string; unit: string; target: any; scheme?: string }): PanelB =>
  new heatmap.PanelBuilder().title(o.title).description(o.description).datasource(PROM).unit(o.unit)
    .withTarget(o.target).calculate(true).cellGap(1)
    .color(new heatmap.HeatmapColorOptionsBuilder().mode(heatmap.HeatmapColorMode.Scheme).scheme(o.scheme ?? 'Turbo').steps(64).scale(heatmap.HeatmapColorScale.Exponential).exponent(0.5));

// ── The execution chart: mid (Prometheus line) + buys/sells (Loki point series). Mixed datasource.
export const executions = (o: { title: string; description: string; unit: string; midExpr: string; buyExpr: string; sellExpr: string; decimals?: number }): PanelB => {
  let b = new timeseries.PanelBuilder().title(o.title).description(o.description).datasource(MIXED).unit(o.unit)
    .withTarget(target(o.midExpr, 'mid', 'A'))
    .withTarget(lokiTarget(o.buyExpr, 'B', 'buys'))
    .withTarget(lokiTarget(o.sellExpr, 'C', 'sells'))
    // Small crisp dots, not thick circles. Grafana exposes no per-series point SHAPE (timeseries &
    // xychart only do size/colour), so buy/sell are distinguished by colour at size 5.
    .drawStyle('points' as any).showPoints('always' as any).pointSize(5).lineWidth(0).spanNulls(false)
    .overrideByName('mid', [
      { id: 'color', value: { mode: 'fixed', fixedColor: c.amber } },
      { id: 'custom.drawStyle', value: 'line' }, { id: 'custom.lineWidth', value: 1 },
      // Bridge normal 5s scrape jitter, but break the line across real downtime gaps (> 30s)
      // so an outage reads as empty space, not an extrapolated diagonal.
      { id: 'custom.fillOpacity', value: 0 }, { id: 'custom.showPoints', value: 'never' },
      { id: 'custom.spanNulls', value: 30000 }, { id: 'custom.insertNulls', value: 30000 },
    ])
    .overrideByName('buys', [{ id: 'color', value: { mode: 'fixed', fixedColor: c.green } }])
    .overrideByName('sells', [{ id: 'color', value: { mode: 'fixed', fixedColor: c.red } }]);
  b = b.decimals(o.decimals ?? pxdecimals);
  return b;
};

// ── The Tape, formatted: fills as a table (Time · Side · Px · Size · Fee). Loki json + extractFields.
export const tape = (o: { title: string; description: string; lokiExpr: string }): PanelB =>
  new table.PanelBuilder().title(o.title).description(o.description).datasource(LOKI)
    .withTarget(lokiTarget(o.lokiExpr))
    .transformations([
      { id: 'extractFields', options: { source: 'Line', format: 'json' } },
      { id: 'extractFields', options: { source: 'fields', format: 'json' } },
      // Loki delivers px/qty/fee as STRINGS — cast to number so `decimals` actually applies (else
      // Grafana prints the raw wire text, e.g. 1568 vs 1568.1, and fixed precision is ignored).
      { id: 'convertFieldType', options: { conversions: [
        { targetField: 'px', destinationType: 'number' },
        { targetField: 'qty', destinationType: 'number' },
        { targetField: 'fee', destinationType: 'number' },
      ] } },
      { id: 'organize', options: {
        excludeByName: { Line: true, labels: true, tsNs: true, id: true, timestamp: true, level: true, fields: true, target: true, message: true, asset: true },
        indexByName: { Time: 0, side: 1, px: 2, qty: 3, fee: 4 },
        renameByName: { side: 'Side', px: 'Px', qty: 'Size', fee: 'Fee' },
      } },
    ])
    .overrideByName('Side', [
      { id: 'mappings', value: [{ type: 'value', options: { Bid: { text: 'BID', color: c.green, index: 0 }, Ask: { text: 'ASK', color: c.red, index: 1 } } }] },
      { id: 'custom.cellOptions', value: { type: 'color-text' } },
    ])
    .overrideByName('Px', [{ id: 'unit', value: pxunit }, { id: 'decimals', value: pxdecimals }])
    .overrideByName('Size', [{ id: 'decimals', value: 4 }])
    .overrideByName('Fee', [{ id: 'unit', value: 'currencyUSD' }, { id: 'decimals', value: 6 }]);

// ── Layout combinator: gap-free by construction. Cells' widths sum to 24; lane heights stack;
// the combinator assigns every gridPos. Sections are transparent text panels (NOT Grafana `row`
// panels, which reflow siblings by proximity and scramble the grid).
type Cell = { w: number; panel: PanelB };
type Lane = { lane: true; h: number; cells: Cell[] };
type Section = { section: true; title: string; h: number };
export const cell = (w: number, panel: PanelB): Cell => ({ w, panel });
export const lane = (h: number, cells: Cell[]): Lane => ({ lane: true, h, cells });
export const section = (title: string, h = 2): Section => ({ section: true, title, h });

export const stack = (items: (Lane | Section)[]): PanelB[] => {
  let y = 0;
  const panels: PanelB[] = [];
  for (const it of items) {
    if ('section' in it) {
      panels.push(new text.PanelBuilder().mode('markdown' as any).content('### ' + it.title).transparent(true).gridPos({ h: it.h, w: 24, x: 0, y }));
      y += it.h;
    } else {
      let x = 0;
      for (const cc of it.cells) {
        panels.push((cc.panel as any).gridPos({ h: it.h, w: cc.w, x, y }));
        x += cc.w;
      }
      y += it.h;
    }
  }
  return panels;
};

// ── Dashboard base + the $coin variable.
export const dashboard = (uid: string, title: string, from: string, to = 'now', refresh = '5s') =>
  new DashboardBuilder(title).uid(uid).tags(['navier']).refresh(refresh).time({ from, to })
    // Shared crosshair: hovering any panel draws the same vertical time marker across every chart.
    .tooltip(DashboardCursorSync.Crosshair)
    .link(new DashboardLinkBuilder('navier').type('dashboards' as any).tags(['navier']).asDropdown(true).includeVars(true).keepTime(true).icon('external link'));

export const coinVar = () =>
  new QueryVariableBuilder('coin').datasource(PROM)
    .query({ query: 'label_values(navier_bbo_mid_px, coin)', refId: 'coin' } as any)
    .refresh(2 as any).includeAll(true).multi(true).allValue('.*').sort(1 as any)
    .current({ text: 'All', value: '$__all', selected: false } as any);
