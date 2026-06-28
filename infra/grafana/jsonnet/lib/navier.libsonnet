// Shared Grafonnet helpers for navier dashboards. The DRY layer + the house visual language:
// true-black canvas, one-accent-per-meaning neon, density over chrome (the "terminal" look).
local g = import 'github.com/grafana/grafonnet/gen/grafonnet-latest/main.libsonnet';

{
  // Datasource refs — uids match infra/grafana/provisioning/datasources/datasources.yml.
  prometheus:: 'prometheus',
  loki:: 'loki',

  // ── Palette. Semantic, not decorative: colour *means* direction/health (§5.9 high-contrast).
  c:: {
    amber: '#FFB000',   // price / neutral / the house accent
    green: '#00E676',   // long / bid / profit / up / healthy
    red: '#FF1744',     // short / ask / loss / down / fault
    cyan: '#00B0FF',    // secondary series / info
    magenta: '#E040FB',  // tertiary series
    dim: '#5A5A5A',     // muted / grid
  },

  // ── Reusable timeseries `custom` blobs. Neon line + faint gradient glow on black.
  glow:: { drawStyle: 'line', lineWidth: 2, fillOpacity: 14, gradientMode: 'opacity', showPoints: 'never', spanNulls: false },
  hairline:: { drawStyle: 'line', lineWidth: 1, fillOpacity: 0, showPoints: 'never' },
  band:: { drawStyle: 'line', lineWidth: 2, fillOpacity: 8, gradientMode: 'opacity', showPoints: 'never', spanNulls: true },

  // Base dashboard: navier house defaults (tags, timezone, refresh, time range).
  dashboard(uid, title, time_from, time_to='now', refresh='5s'):: (
    g.dashboard.new(title)
    + g.dashboard.withUid(uid)
    + g.dashboard.withTags(['navier'])
    + g.dashboard.withTimezone('')
    + g.dashboard.withRefresh(refresh)
    + g.dashboard.time.withFrom(time_from)
    + g.dashboard.time.withTo(time_to)
    + g.dashboard.withLinks([{
      title: 'navier',
      type: 'dashboards',
      tags: ['navier'],
      asDropdown: true,
      includeVars: true,
      keepTime: true,
      icon: 'external link',
    }])
  ),

  // The `$coin` dropdown: multi-select over the universe, defaulting to All. Per-coin panels filter
  // with `coin=~"$coin"`; selecting a coin scopes the whole dashboard. A literal (grafonnet's
  // variable builder is heavier than we need). Attach with `+ n.withCoinVar()`.
  withCoinVar():: {
    templating: { list: [{
      name: 'coin',
      type: 'query',
      datasource: { type: 'prometheus', uid: $.prometheus },
      definition: 'label_values(navier_bbo_mid_px, coin)',
      query: { query: 'label_values(navier_bbo_mid_px, coin)', refId: 'coin' },
      refresh: 2,
      includeAll: true,
      multi: true,
      allValue: '.*',
      current: { text: 'All', value: '$__all', selected: false },
      sort: 1,
    }] },
  },

  // One Prometheus target. `legend` may be null to omit legendFormat.
  target(expr, legend=null, refId='A'):: (
    g.query.prometheus.new($.prometheus, expr)
    + g.query.prometheus.withRefId(refId)
    + (if legend == null then {} else g.query.prometheus.withLegendFormat(legend))
  ),

  // One Loki target (the tape / unwrapped metric series). A raw literal — grafonnet's loki query
  // builder is heavier than we need. `legend` fixes the series name (else Loki derives it from labels).
  lokiTarget(expr, refId='A', legend=null):: {
    datasource: { type: 'loki', uid: $.loki },
    expr: expr,
    refId: refId,
    queryType: 'range',
  } + (if legend == null then {} else { legendFormat: legend }),

  // Force a fixed decimal precision on a panel's values (merge onto any panel).
  dec(n):: { fieldConfig+: { defaults+: { decimals: n } } },

  // Standardized PRICE format: `locale` (grouped digits, NO SI K/M abbreviation that hides cents)
  // at 2 dp — so ETH reads 1,575.30 not $1.57K. Apply to every price axis/column. The single source
  // of truth for how a price is shown.
  pxunit:: 'locale',
  pxdecimals:: 2,

  // A threshold ramp: `steps` is [[value|null, colorKey], ...]. null = the base (-∞) step.
  thresholds(steps):: {
    mode: 'absolute',
    steps: [{ value: s[0], color: (if std.objectHas($.c, s[1]) then $.c[s[1]] else s[1]) } for s in steps],
  },

  // Fix one named series to a palette colour (high-contrast, semantic legends).
  fixColor(name, colorKey):: {
    matcher: { id: 'byName', options: name },
    properties: [{ id: 'color', value: { mode: 'fixed', fixedColor: (if std.objectHas($.c, colorKey) then $.c[colorKey] else colorKey) } }],
  },

  // Glue field overrides onto a panel: `panel + n.overrides([n.fixColor(...), ...])`.
  overrides(list):: { fieldConfig+: { overrides: list } },

  // ── timeseries panel. `custom` is an optional fieldConfig.custom blob.
  timeseries(title, description, gridPos, unit, targets, custom={}):: (
    g.panel.timeSeries.new(title)
    + g.panel.timeSeries.panelOptions.withDescription(description)
    + g.panel.timeSeries.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.timeSeries.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.timeSeries.standardOptions.withUnit(unit)
    + g.panel.timeSeries.queryOptions.withTargets(targets)
    + (if custom == {} then {} else { fieldConfig+: { defaults+: { custom: custom } } })
  ),

  // ── stat panel.
  stat(title, description, gridPos, unit, targets):: (
    g.panel.stat.new(title)
    + g.panel.stat.panelOptions.withDescription(description)
    + g.panel.stat.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.stat.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.stat.standardOptions.withUnit(unit)
    + g.panel.stat.queryOptions.withTargets(targets)
  ),

  // ── A big-number tile: huge value (most-recent = the headline), area sparkline behind,
  // threshold-coloured. The glanceable header strip. `steps` is a `thresholds`-shaped ramp.
  bignum(title, description, gridPos, unit, targets, steps=[[null, 'amber']], colorMode='value'):: (
    g.panel.stat.new(title)
    + g.panel.stat.panelOptions.withDescription(description)
    + g.panel.stat.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.stat.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.stat.queryOptions.withTargets(targets)
    + g.panel.stat.standardOptions.withUnit(unit)
    + g.panel.stat.standardOptions.color.withMode('thresholds')
    + g.panel.stat.standardOptions.thresholds.withMode('absolute')
    + g.panel.stat.standardOptions.thresholds.withSteps($.thresholds(steps).steps)
    + g.panel.stat.options.withColorMode(colorMode)
    + g.panel.stat.options.withGraphMode('area')
    + g.panel.stat.options.withTextMode('value_and_name')
    + g.panel.stat.options.withJustifyMode('auto')
    + g.panel.stat.options.reduceOptions.withCalcs(['lastNotNull'])
  ),

  // ── A bidirectional bar gauge — signed inventory told visually (long right green, short left red).
  bargauge(title, description, gridPos, unit, targets, min, max, steps):: (
    g.panel.barGauge.new(title)
    + g.panel.barGauge.panelOptions.withDescription(description)
    + g.panel.barGauge.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.barGauge.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.barGauge.queryOptions.withTargets(targets)
    + g.panel.barGauge.standardOptions.withUnit(unit)
    + g.panel.barGauge.standardOptions.withMin(min)
    + g.panel.barGauge.standardOptions.withMax(max)
    + g.panel.barGauge.standardOptions.color.withMode('thresholds')
    + g.panel.barGauge.standardOptions.thresholds.withMode('absolute')
    + g.panel.barGauge.standardOptions.thresholds.withSteps($.thresholds(steps).steps)
    + g.panel.barGauge.options.withOrientation('horizontal')
    + g.panel.barGauge.options.withDisplayMode('gradient')
    + g.panel.barGauge.options.withValueMode('color')
    + g.panel.barGauge.options.withShowUnfilled(true)
    + g.panel.barGauge.options.reduceOptions.withCalcs(['lastNotNull'])
  ),

  // ── heatmap: density over time × bucket. High-contrast scheme on black.
  heatmap(title, description, gridPos, unit, targets, scheme='Turbo'):: (
    g.panel.heatmap.new(title)
    + g.panel.heatmap.panelOptions.withDescription(description)
    + g.panel.heatmap.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.heatmap.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.heatmap.queryOptions.withTargets(targets)
    + g.panel.heatmap.standardOptions.withUnit(unit)
    // `calculate: true` buckets the incoming scalar series into a heatmap; without it Grafana
    // expects a pre-bucketed frame and throws on a plain timeseries (the `reading 'config'` crash).
    + g.panel.heatmap.options.withCalculate(true)
    + g.panel.heatmap.options.color.withMode('scheme')
    + g.panel.heatmap.options.color.withScheme(scheme)
    + g.panel.heatmap.options.color.withSteps(64)
    + g.panel.heatmap.options.color.withScale('exponential')
    + g.panel.heatmap.options.color.withExponent(0.5)
    + g.panel.heatmap.options.withCellGap(1)
  ),

  // ── the Tape: a live Loki stream, colour-coded by level. The biggest "terminal" cue.
  logs(title, description, gridPos, lokiExpr):: (
    g.panel.logs.new(title)
    + g.panel.logs.panelOptions.withDescription(description)
    + g.panel.logs.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.logs.queryOptions.withDatasource('loki', $.loki)
    + g.panel.logs.queryOptions.withTargets([$.lokiTarget(lokiExpr)])
    + g.panel.logs.options.withShowTime(true)
    + g.panel.logs.options.withWrapLogMessage(false)
    + g.panel.logs.options.withPrettifyLogMessage(false)
    + g.panel.logs.options.withSortOrder('Descending')
    + g.panel.logs.options.withDedupStrategy('none')
    + g.panel.logs.options.withEnableLogDetails(true)
  ),

  // ── The execution chart: the market mid as a line, with our own fills plotted as points at the
  // price/time they happened — buys green, sells red. A mixed panel: `midExpr` from Prometheus,
  // `buyExpr`/`sellExpr` are Loki unwrapped-price series (last_over_time … | unwrap fields_px). The
  // "executions on the tape" view. Points-by-default; the mid series is overridden to a thin line.
  executions(title, description, gridPos, unit, midExpr, buyExpr, sellExpr):: (
    g.panel.timeSeries.new(title)
    + g.panel.timeSeries.panelOptions.withDescription(description)
    + g.panel.timeSeries.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.timeSeries.queryOptions.withDatasource('datasource', '-- Mixed --')
    + g.panel.timeSeries.standardOptions.withUnit(unit)
    + g.panel.timeSeries.queryOptions.withTargets([
      $.target(midExpr, 'mid', 'A'),
      $.lokiTarget(buyExpr, 'B', 'buys'),
      $.lokiTarget(sellExpr, 'C', 'sells'),
    ])
    + { fieldConfig+: { defaults+: { custom: { drawStyle: 'points', showPoints: 'always', pointSize: 7, lineWidth: 0, spanNulls: false } } } }
    + $.overrides([
      // mid → a thin amber line tying the markers together (no points).
      { matcher: { id: 'byName', options: 'mid' }, properties: [
        { id: 'color', value: { mode: 'fixed', fixedColor: $.c.amber } },
        { id: 'custom.drawStyle', value: 'line' },
        { id: 'custom.lineWidth', value: 1 },
        { id: 'custom.fillOpacity', value: 0 },
        { id: 'custom.showPoints', value: 'never' },
        { id: 'custom.spanNulls', value: true },
      ] },
      { matcher: { id: 'byName', options: 'buys' }, properties: [
        { id: 'color', value: { mode: 'fixed', fixedColor: $.c.green } },
        { id: 'custom.pointSize', value: 10 },
      ] },
      { matcher: { id: 'byName', options: 'sells' }, properties: [
        { id: 'color', value: { mode: 'fixed', fixedColor: $.c.red } },
        { id: 'custom.pointSize', value: 10 },
      ] },
    ])
  ),

  // ── A section header. Collapsed rows fold detail away — the master dashboard's skeleton.
  row(title, y, collapsed=false, panels=[]):: (
    g.panel.row.new(title)
    + g.panel.row.withGridPos({ h: 1, w: 24, x: 0, y: y })
    + g.panel.row.withCollapsed(collapsed)
    + (if panels == [] then {} else g.panel.row.withPanels(panels))
  ),

  // ── The Tape, formatted: fills as a table (Time · Side · Px · Size · Fee) rather than raw JSON.
  // Loki filters to fill lines; two extractFields parse the nested json into columns; organize keeps
  // and renames the ones we want; Side is colour-mapped BID green / ASK red. `lokiExpr` selects the
  // rows (default: fills). A first cut — iterate columns/colours against the reference.
  tape(title, description, lokiExpr):: (
    g.panel.table.new(title)
    + g.panel.table.panelOptions.withDescription(description)
    + g.panel.table.queryOptions.withDatasource('loki', $.loki)
    + g.panel.table.queryOptions.withTargets([$.lokiTarget(lokiExpr)])
    + {
      options: { showHeader: true, cellHeight: 'sm', footer: { show: false } },
      transformations: [
        { id: 'extractFields', options: { source: 'Line', format: 'json' } },
        { id: 'extractFields', options: { source: 'fields', format: 'json' } },
        { id: 'organize', options: {
          excludeByName: { Line: true, labels: true, tsNs: true, id: true, timestamp: true, level: true, fields: true, target: true, message: true, asset: true },
          indexByName: { Time: 0, side: 1, px: 2, qty: 3, fee: 4 },
          renameByName: { side: 'Side', px: 'Px', qty: 'Size', fee: 'Fee' },
        } },
      ],
      fieldConfig: {
        defaults: { custom: { align: 'left', filterable: true } },
        overrides: [
          { matcher: { id: 'byName', options: 'Side' }, properties: [
            { id: 'mappings', value: [{ type: 'value', options: {
              Bid: { text: 'BID', color: $.c.green, index: 0 },
              Ask: { text: 'ASK', color: $.c.red, index: 1 },
            } }] },
            { id: 'custom.cellOptions', value: { type: 'color-text' } },
          ] },
          { matcher: { id: 'byName', options: 'Px' }, properties: [{ id: 'unit', value: $.pxunit }, { id: 'decimals', value: $.pxdecimals }] },
          { matcher: { id: 'byName', options: 'Fee' }, properties: [{ id: 'unit', value: 'currencyUSD' }, { id: 'decimals', value: 6 }] },
        ],
      },
    }
  ),

  // ── Layout combinator: gap-free by construction. Build the body from vertically-stacked bands;
  // each band has a height and a list of cells whose widths sum to 24. The combinator assigns every
  // gridPos — panels are authored WITHOUT coordinates (pass `n.ph`), so a gap or overlap is
  // impossible to express. `section(title)` is a full-width row header (height 1).
  ph:: { h: 0, w: 0, x: 0, y: 0 },  // placeholder gridPos for layout-managed panels
  cell(w, panel):: { w: w, panel: panel },
  lane(h, cells):: { h: h, cells: cells },  // one horizontal band of cells, height `h`
  // A section divider. NOT a Grafana `row` panel — those reflow/re-associate sibling panels by
  // proximity when expanded in a flat array, scrambling the grid. A transparent `text` panel is
  // just another gridPos-positioned tile, so the layout renders exactly as computed.
  section(title, h=2):: { section: true, title: title, h: h },
  stack(items):: std.foldl(
    function(acc, it)
      if std.objectHas(it, 'section') then
        acc {
          y: acc.y + it.h,
          panels: acc.panels + [{
            type: 'text',
            title: '',
            transparent: true,
            gridPos: { h: it.h, w: 24, x: 0, y: acc.y },
            options: { mode: 'markdown', content: '### ' + it.title },
          }],
        }
      else
        local placed = std.foldl(
          function(r, c) r {
            x: r.x + c.w,
            panels: r.panels + [c.panel { gridPos: { h: it.h, w: c.w, x: r.x, y: acc.y } }],
          },
          it.cells,
          { x: 0, panels: [] },
        );
        acc { y: acc.y + it.h, panels: acc.panels + placed.panels },
    items,
    { y: 0, panels: [] },
  ).panels,
}
