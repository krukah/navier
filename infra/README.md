# infra

Infrastructure-as-code for navier. **Local-first**: navier runs on the host (consumer metal,
[CLAUDE.md](../CLAUDE.md) §2); the observability stack runs in Docker and scrapes/tails it. The
full contract is [docs/OBSERVABILITY.md](../docs/OBSERVABILITY.md); the settled decisions are
ADR-0007 ([docs/DECISIONS.md](../docs/DECISIONS.md)).

```
infra/
  local/     self-hosted Docker stack: docker-compose.yml + prometheus/ loki/ promtail/ configs
  grafana/   dashboards + provisioning — shared verbatim by the local stack AND managed Grafana
             dashboards/  committed JSON (the artifact both stacks load)
             jsonnet/     Grafonnet source (the definition; compiles to dashboards/*.json)
             provisioning/ datasources + dashboard providers
  aws/       DEFERRED — Pulumi + TypeScript IaC for ap-northeast-1 (compiling sketch, see aws/README.md)
```

`grafana/` is the seam between local and cloud: one dashboard definition, loaded identically by
the local Docker Grafana and eventual managed Grafana (AMG). Neither forks the JSON.

## Run the local stack

```bash
mkdir -p logs                                                 # navier's log sink
docker compose -f infra/local/docker-compose.yml up -d        # Prometheus + Grafana + Loki + promtail

# Run navier with the metrics endpoint up, JSON logs into the tailed sink:
NAVIER_METRICS_ADDR=127.0.0.1:9100 NAVIER_LOG_FORMAT=json \
  cargo run -p app --bin navier -- tape 2>> logs/navier.log
```

- **Grafana** → http://localhost:3000 (anonymous admin; no login). Dashboards *navier — Hot-loop
  jitter*, *navier — Connectivity & feed*, and *navier — Trading* are auto-provisioned under the
  `navier` folder.
- **Prometheus** → http://localhost:9090 (Status → Targets shows the `navier` job `up`).
- **Raw metrics** → `curl -s localhost:9100/metrics | grep navier_`.
- **Logs** → Grafana → Explore → Loki, query `{service="navier"}`.

Tear down: `docker compose -f infra/local/docker-compose.yml down` (add `-v` to drop volumes).

## Dashboards are code (Grafonnet)

Dashboards are authored in **Grafonnet/jsonnet** under [`grafana/jsonnet`](./grafana/jsonnet) and
compiled to the committed [`grafana/dashboards/*.json`](./grafana/dashboards). The JSON is the
artifact; the jsonnet is the source. To change a dashboard: edit the jsonnet, recompile to JSON,
commit both. Never edit JSON by hand or click-op in the UI — UI edits are discarded on the next
provision (ADR-0007, [OBSERVABILITY](../docs/OBSERVABILITY.md) §5).

## Platform notes

- The Prometheus scrape target is `host.docker.internal:9100`. This resolves to the host on Docker
  Desktop (macOS/Windows) out of the box; on Linux the `extra_hosts: host-gateway` entry in the
  compose file makes it work too.

## Deferred: AWS

[`aws/`](./aws) holds the AWS deployment + managed-observability IaC: **Pulumi + TypeScript**,
state in S3 + KMS, region `ap-northeast-1`, mirroring the sibling `rbp` repo. The scaffold under
[`aws/pulumi/`](./aws/pulumi) **compiles but is never applied** this pass — no `pulumi up` until
Phase 4 (no live trader yet, ADR-0004 SKETCH discipline). See [`aws/README.md`](./aws/README.md).

## Containerizing navier

The repo-root [`Dockerfile`](../Dockerfile) builds the `navier` binary (multi-stage, cargo-chef
cached, `debian:bookworm-slim` runtime):

```bash
docker build -t navier .
docker run --rm -p 9100:9100 navier --help
```
