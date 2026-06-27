// Shared Grafonnet helpers for navier dashboards. The DRY layer.
local g = import 'github.com/grafana/grafonnet/gen/grafonnet-latest/main.libsonnet';

{
  // Datasource refs — uids match infra/grafana/provisioning/datasources/datasources.yml.
  prometheus:: 'prometheus',
  loki:: 'loki',

  // Base dashboard: navier house defaults (tags, timezone, refresh, time range).
  dashboard(uid, title, time_from, time_to='now', refresh='5s'):: (
    g.dashboard.new(title)
    + g.dashboard.withUid(uid)
    + g.dashboard.withTags(['navier'])
    + g.dashboard.withTimezone('')
    + g.dashboard.withRefresh(refresh)
    + g.dashboard.time.withFrom(time_from)
    + g.dashboard.time.withTo(time_to)
  ),

  // One Prometheus target. `legend` may be null to omit legendFormat.
  target(expr, legend=null, refId='A'):: (
    g.query.prometheus.new($.prometheus, expr)
    + g.query.prometheus.withRefId(refId)
    + (if legend == null then {} else g.query.prometheus.withLegendFormat(legend))
  ),

  // timeseries panel. `custom` is an optional fieldConfig.custom blob.
  timeseries(title, description, gridPos, unit, targets, custom={}):: (
    g.panel.timeSeries.new(title)
    + g.panel.timeSeries.panelOptions.withDescription(description)
    + g.panel.timeSeries.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.timeSeries.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.timeSeries.standardOptions.withUnit(unit)
    + g.panel.timeSeries.queryOptions.withTargets(targets)
    + (if custom == {} then {} else { fieldConfig+: { defaults+: { custom: custom } } })
  ),

  // stat panel.
  stat(title, description, gridPos, unit, targets):: (
    g.panel.stat.new(title)
    + g.panel.stat.panelOptions.withDescription(description)
    + g.panel.stat.panelOptions.withGridPos(gridPos.h, gridPos.w, gridPos.x, gridPos.y)
    + g.panel.stat.queryOptions.withDatasource('prometheus', $.prometheus)
    + g.panel.stat.standardOptions.withUnit(unit)
    + g.panel.stat.queryOptions.withTargets(targets)
  ),
}
