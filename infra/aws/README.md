# infra/aws — DEFERRED (Phase 4)

The AWS deployment + managed-observability path. A **Pulumi + TypeScript scaffold exists** under
[`pulumi/`](./pulumi) — typed and compiling — but **nothing is deployed**: no `pulumi up`, no
credentials, no live AWS until Phase 4 (ADR-0004 SKETCH discipline, ADR-0007, and the
[ROADMAP](../../docs/ROADMAP.md)). navier is read-only through Phase 1 and sends no orders until
Phase 3+; building cloud IaC for it earlier would be premature, so the scaffold stays un-applied.

It mirrors the sibling `rbp` repo's `infra/pulumi`: Pulumi + TypeScript, **state in S3 + KMS**.
Deployment region is **`ap-northeast-1`** (Tokyo, near HL validators —
[CLAUDE.md](../../CLAUDE.md) §2). State + secrets-provider wiring is documented in
[`pulumi/Pulumi.yaml`](./pulumi/Pulumi.yaml).

## Modules (under `pulumi/`, mirroring rbp/infra/pulumi)

| Module | Purpose |
| --- | --- |
| `platform/ecr.ts` | Image repository for the `navier` container ([Dockerfile](../../Dockerfile)). |
| `platform/ecs.ts` | ECS cluster; the trader as a Fargate (or pinned EC2) service in `ap-northeast-1`. |
| `platform/iam.ts`, `platform/ssm.ts` | Task/execution roles; SSM params + secrets (agent-wallet key — never in an image or log). |
| `observability/adot.ts` | ADOT collector **sidecar** per task, OTLP in → AMP remote-write + CloudWatch Logs out. |
| `observability/amp.ts` | Amazon Managed Prometheus workspace (metrics store). |
| `observability/amg.ts` | Amazon Managed Grafana, **reusing the same compiled dashboard JSON** as the local stack ([`infra/grafana`](../grafana), ADR-0007). |

The scaffold compiles as TypeScript; modules land incrementally and stay un-applied until Phase 4.

## What changes in the binary

Almost nothing — that is the point of the seam (ADR-0007). The same `tracing`/`vitals::metrics`
call sites and the same dashboard JSON are reused verbatim; only the exporter changes:

- Enable the `vitals` **`otlp` feature** ([crates/vitals/src/otlp.rs](../../crates/vitals/src/otlp.rs))
  so metrics/spans ship over OTLP to the ADOT sidecar at `OTEL_EXPORTER_OTLP_ENDPOINT` instead of
  (or alongside) the local Prometheus scrape endpoint. That module is a documented stub today;
  implement it mirroring `rbp/crates/telemetry` (`install_meter`, the `PeriodicReader`, the
  resource attributes).

## No-deploy discipline

The scaffold is **typed and compiling, never applied** this pass. No `pulumi up`, no live AWS, no
credentials until Phase 4 and the live trader exist. See
[docs/OBSERVABILITY.md](../../docs/OBSERVABILITY.md) §6 and ADR-0007
([docs/DECISIONS.md](../../docs/DECISIONS.md)).
