# Observability

How navier watches itself. The mission is to **never stall, reconnect cleanly, keep the tail
tight** ([CLAUDE.md](../CLAUDE.md) §2) — none of which is real until it is measured. This doc is
the contract for that measurement: what we emit, from where, how it leaves the box, and how to
look at it. It realizes [CONVENTIONS](./CONVENTIONS.md) §5 and [RUNTIME](./RUNTIME.md) §10; the
[`vitals`](../crates/vitals) crate is the implementation.

The cardinal rule, above everything else: **measuring the engine must not slow the engine.**

---

## 1. Two tiers

Telemetry splits exactly along the plane boundary ([ARCHITECTURE](./ARCHITECTURE.md)): the control
plane emits freely; the hot path emits nothing directly.

```mermaid
flowchart TB
  subgraph hot["engine spin loop (hot path)"]
    loop["book → signal → … → oms"] -->|"IterSample (Copy, wait-free push)"| ring["SPSC telemetry ring"]
  end
  subgraph cp["control plane (tokio)"]
    tasks["WS reader · OMS · risk · liveness"] -->|"tracing::info! / vitals::*"| facade["tracing + metrics facade"]
    ring --> drain["vitals::Drain (low priority)"]
    drain -->|"HDR p50/p99/p999"| facade
  end
  facade --> prom["/metrics (Prometheus)"]
  facade --> err["JSON logs → stderr"]
  prom -->|scrape| stack["Prometheus + Grafana"]
  err -->|tail| loki["Loki + promtail"]
  loki --> stack
```

**Tier 1 — control plane.** Structured [`tracing`] events and [`metrics`]-facade counters,
emitted directly from tokio tasks. Logs render to **stderr** (JSON in prod, pretty on a dev TTY);
metrics are scraped from a Prometheus endpoint.

**Tier 2 — hot path.** The spin loop never calls a `tracing`/`metrics` macro (it would allocate,
lock, or syscall — [CONVENTIONS](./CONVENTIONS.md) §3). Its _only_ telemetry act is a wait-free
push of a fixed-size [`IterSample`](../crates/vitals/src/sample.rs) onto an SPSC ring. A
low-priority [`Drain`](../crates/vitals/src/drain.rs) off the control plane folds those into HDR
histograms (true p99/p999, not averages) and publishes them through the same facade.

**Traces.** Control-plane `tracing` spans also export over OTLP — toggled at runtime by setting
`OTEL_EXPORTER_OTLP_ENDPOINT` (no build feature; same binary either way) — to a local ADOT
collector → Tempo, a trace pipeline that mirrors AWS verbatim (there the same collector ships to
X-Ray / AMP). Metrics stay scraped in both environments; traces ride OTLP in both. One emit,
swappable substrate (ADR-0008).

---

## 2. Logging (tracing)

- Library crates emit `tracing` events with **structured fields**, never `format!`-ed prose:
  `tracing::warn!(%error, "ws session ended")`, not `warn!("ws session ended: {error}")`.
- `app` installs the subscriber once (`vitals::init`); everything downstream just emits.
- **stderr only.** `app` writes data (the signal CSV, the tape, the backtest report) to stdout; a
  log line on stdout corrupts it. The fmt layer is pinned to stderr.
- **Levels** ([CONVENTIONS](./CONVENTIONS.md) §5): `error` = action required / invariant broken;
  `warn` = degraded but handled (reconnect, defensive widen, clamp); `info` = lifecycle (startup,
  subscribe, shutdown); `debug`/`trace` = dev only, filtered out by default. **No `info`-spam per
  market event** — per-event detail is `debug`/`trace`.
- **Never log secrets**: agent-wallet keys, signing material, credentials. Loaded by `app` from
  the environment, never placed in a log line or an error.

## 3. Metrics (the `metrics` facade, via `vitals`)

Emitting crates call the **typed helpers** in [`vitals::metrics`](../crates/vitals/src/metrics.rs)
— `vitals::metrics::ws_reconnect()`, `vitals::metrics::feed_event("trades")` — never the facade
macros with a raw string. That module is the **single source of truth** for metric names and
labels, so a typo can't mint a phantom series and a per-request id can't sneak into a label and
blow up cardinality (rbp's central-registry discipline, over the facade navier chose). When no
recorder is installed (offline subcommands, tests) every helper is a silent no-op.

The catalog (all `navier_`-prefixed) — the [CONVENTIONS](./CONVENTIONS.md) §5 mandatory surfaces:

| Metric                                                               | Type        | Emitter              | Phase |
| -------------------------------------------------------------------- | ----------- | -------------------- | ----- |
| `hot_loop_latency_ns{quantile}`                                      | gauge (HDR) | `vitals::Drain`      | 1     |
| `ring_occupancy{ring}`                                               | gauge       | engine / Drain       | 1     |
| `ring_overflow_total{ring}`                                          | counter     | engine / Drain       | 1     |
| `batch_size_mean`                                                    | gauge       | `vitals::Drain`      | 1     |
| `ws_connects_total` / `ws_disconnects_total` / `ws_reconnects_total` | counter     | hyperliquid reader   | 1     |
| `feed_events_total{kind}`                                            | counter     | hyperliquid reader   | 1     |
| `recorded_events_total`                                              | counter     | app (record)         | 1     |
| `schedule_cancel_refresh_total` / `schedule_cancel_fire_total`       | counter     | engine control plane | 3     |
| `rate_limit_weight_used`                                             | gauge       | engine governor      | 3     |
| `oms_reconcile_delta_total{kind}`                                    | counter     | oms                  | 3     |
| `risk_veto_total` / `risk_clamp_total` / `risk_scale_total`          | counter     | risk                 | 3     |
| `kill_switch_state`                                                  | gauge       | risk                 | 3     |

Phase-1 surfaces (feed, connectivity, recorder, jitter) emit today. The order-path
surfaces have their helpers defined now and are called when those paths land ([ROADMAP](./ROADMAP.md)
Phase 3). Live P&L / inventory / funding-accrual are Phase 4 (live).

## 4. The hot-path drain (RUNTIME §10)

- **In-loop:** read the engine `Clock` at iteration entry/exit, then
  `samples.push(IterSample::new(t0, t1, batch, ingress_occ, egress_occ))`. `IterSample` is `Copy`;
  the push is wait-free and **drops** on a full ring rather than ever blocking the engine.
- **Off-loop:** the `Drain` task calls `collect()` frequently (so the ring never overflows) and
  `publish()` once per scrape interval — recording into auto-resizing HDR histograms and emitting
  the current window's quantiles + ring high-water marks via the facade.
- **Why HDR:** the jitter budget ([CONVENTIONS](./CONVENTIONS.md) §5.7, RUNTIME §9) is about the
  _tail_ — p99 < ~50µs, p999 < ~200µs. Averages hide exactly the outliers that correlate with peak
  adverse selection; HDR gives true percentiles.

Until the pinned busy-spin engine thread lands, the `tape` binary demonstrates the full path
(measure the batched drain → push → drain task → HDR → `/metrics`).

---

## 5. Running it locally

navier runs on the host (consumer metal); the observability stack runs in Docker and scrapes/tails
it. Everything is infrastructure-as-code under [`infra/`](../infra).

```bash
docker compose -f infra/local/docker-compose.yml up -d   # Prometheus + Grafana + Loki + promtail
NAVIER_METRICS_ADDR=127.0.0.1:9100 cargo run -p app --bin navier -- tape   # emit metrics + logs
# Grafana → http://localhost:3000  (dashboards auto-provisioned)
# raw metrics → curl -s localhost:9100/metrics | grep navier_
```

Grafana datasources and dashboards are provisioned as code
([`infra/grafana`](../infra/grafana)): **Jitter** (p50/p99/p999, ring occupancy, batch
size), **Feed Connectivity** (ws lifecycle, feed events/sec by channel, recorder throughput), and
**Trading** (account value, uPnL and position by coin, fill rate by side, accept-vs-reject
orders, cumulative traded volume). The live `trade` loop serves `/metrics` and polls the account's
authoritative position/PnL/value into gauges (clearinghouseState, every 3s) — so to watch trading,
run `navier trade testnet` (it serves on `NAVIER_METRICS_ADDR`, default `127.0.0.1:9100`).

### Dashboards are code (Grafonnet)

Dashboards are authored in **Grafonnet/jsonnet** under
[`infra/grafana/jsonnet/`](../infra/grafana/jsonnet) and compiled to the committed
[`infra/grafana/dashboards/*.json`](../infra/grafana/dashboards). The jsonnet is the source; the
JSON is the artifact both the local Grafana and eventual managed Grafana (AMG) load — **one
definition** (ADR-0007). To change a dashboard:

1. Edit the jsonnet under `infra/grafana/jsonnet/`.
2. Recompile to JSON (the `infra/grafana` build step).
3. Commit both jsonnet and the regenerated JSON.

Never edit JSON by hand or click-op in the UI — UI edits are discarded on the next provision.

### Environment

| Var                           | Default                            | Effect                                                  |
| ----------------------------- | ---------------------------------- | ------------------------------------------------------- |
| `RUST_LOG`                    | `info`                             | tracing filter (e.g. `debug`, `hyperliquid=debug`)      |
| `NAVIER_LOG_FORMAT`           | auto (`json` off-TTY, `pretty` on) | log format                                              |
| `NAVIER_METRICS_ADDR`         | `127.0.0.1:9100`                   | Prometheus scrape endpoint (live subcommands)           |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | —                                  | set ⇒ export traces over OTLP to this collector; unset ⇒ off |

---

## 6. Deferred: AWS

Deployment is consumer metal now, AWS `ap-northeast-1` later ([CLAUDE.md](../CLAUDE.md) §2); live
observability infra is a Phase-4 deliverable ([ROADMAP](./ROADMAP.md), ADR-0007).

**arm64 everywhere (ADR-0008).** The deploy target is AWS Graviton (Fargate ARM64); the dev metal
is Apple Silicon — same ISA, one image built `--platform=linux/arm64`. **Behavioral** parity is
maximized (same code → same decisions, record→replay-verified, ADR-0003). **Jitter** parity is not:
the budget ([CONVENTIONS](./CONVENTIONS.md) §5.7) is measured only on a target-class Linux box / the
AWS instance family — never the laptop's Docker Desktop VM.

The substrate swaps behind a seam; the instrumentation and dashboards do not change:

- The `vitals` **OTLP seam** ([otlp.rs](../crates/vitals/src/export/otlp.rs)) composes an
  OpenTelemetry layer that ships **traces** over OTLP to a collector — the same `tracing` call sites
  stay put; only the exporter changes. Runtime-toggled by `OTEL_EXPORTER_OTLP_ENDPOINT` (no build
  feature — one binary local and prod); locally it targets ADOT → Tempo.
- **Metrics stay scraped in both environments** — local Prometheus and the cloud ADOT collector's
  prometheus-receiver both scrape `/metrics`; no code fork. The ADOT collector is the unifying
  component, present locally and in AWS (ADR-0008).
- The cloud topology mirrors the sibling `rbp` repo: an ADOT sidecar → AMP (managed Prometheus)
  + CloudWatch Logs + X-Ray (traces), dashboards in AMG (managed Grafana) reusing **the same
  compiled JSON** as the local stack (ADR-0007).
- The Pulumi + TypeScript scaffold now **exists** under
  [`infra/aws/pulumi/`](../infra/aws/pulumi) — typed and compiling, state intended in S3 + KMS,
  region `ap-northeast-1`, the ECS task pinned to ARM64 (ADR-0008). It is **un-deployed**: no
  `pulumi up` until Phase 4 (ADR-0004 SKETCH discipline). Module map:
  [`infra/aws/README.md`](../infra/aws/README.md).

---

## See also

- [CONVENTIONS](./CONVENTIONS.md) §5 (logging/metrics rules), §3 (hot-path discipline)
- [RUNTIME](./RUNTIME.md) §9 (jitter budget), §10 (observability without perturbing the hot path)
- [RISK](./RISK.md) (kill-switch / connectivity state — the most important live gauges)
- [`infra/README.md`](../infra/README.md) (running the stack)
- [`crates/vitals`](../crates/vitals) (the implementation)
