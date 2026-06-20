# infra/aws — DEFERRED (Phase 4)

The AWS deployment + managed-observability path. **Nothing is built here this pass** — it is a
documented sketch, per ADR-0004 (SKETCH discipline) and the [ROADMAP](../../docs/ROADMAP.md): live
observability is a Phase-4 deliverable, and navier has no live trader / sends no orders until
Phase 3+. Building cloud IaC for a read-only Phase-1 system would be premature.

When AWS lands, mirror the sibling `rbp` repo's `infra/pulumi` (Pulumi + TypeScript, state in S3 +
KMS). Deployment target is `ap-northeast-1` (Tokyo, near HL validators — [CLAUDE.md](../../CLAUDE.md) §2).

## Intended modules (mirroring rbp/infra/pulumi)

| Module | Purpose |
| --- | --- |
| `platform/ecr` | Image repository for the `navier` container ([Dockerfile](../../Dockerfile)). |
| `platform/ecs` | ECS cluster; the trader as a Fargate (or pinned EC2) service in `ap-northeast-1`. |
| `platform/iam`, `platform/ssm` | Task/execution roles; SSM params + secrets (agent-wallet key — never in an image or log). |
| `observability/adot` | ADOT collector **sidecar** per task, OTLP in → AMP remote-write + CloudWatch Logs out. |
| `observability/amp` | Amazon Managed Prometheus workspace (metrics store). |
| `observability/amg` | Amazon Managed Grafana, **reusing the same dashboard JSON** as the local stack. |

## What changes in the binary

Almost nothing — that is the point of the seam. The same `tracing`/`vitals::metrics` call sites
stay put; only the exporter changes:

- Enable the `vitals` **`otlp` feature** ([crates/vitals/src/otlp.rs](../../crates/vitals/src/otlp.rs))
  so metrics/spans ship over OTLP to the ADOT sidecar at `OTEL_EXPORTER_OTLP_ENDPOINT` instead of
  (or alongside) the local Prometheus scrape endpoint. That module is a documented stub today;
  implement it mirroring `rbp/crates/telemetry` (`install_meter`, the `PeriodicReader`, the
  resource attributes).

See [docs/OBSERVABILITY.md](../../docs/OBSERVABILITY.md) §6.
