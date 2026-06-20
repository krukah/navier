# infra

Infrastructure-as-code for navier. **Local-first**: navier runs on the host (consumer metal,
[CLAUDE.md](../CLAUDE.md) §2); the observability stack runs in Docker and scrapes/tails it. The
full contract is [docs/OBSERVABILITY.md](../docs/OBSERVABILITY.md).

```
infra/
  compose/      docker-compose.yml — Prometheus + Grafana + Loki + promtail
  prometheus/   scrape config (targets navier's /metrics on the host)
  grafana/      datasources + dashboards, provisioned as code
  loki/         single-binary Loki config
  promtail/     log-shipping config (tails ./logs/*.log)
  aws/          DEFERRED — the Pulumi/AWS path, sketched for Phase 4 (see aws/README.md)
```

## Run the local stack

```bash
mkdir -p logs                                                 # navier's log sink
docker compose -f infra/compose/docker-compose.yml up -d

# Run navier with the metrics endpoint up, JSON logs into the tailed sink:
NAVIER_METRICS_ADDR=127.0.0.1:9100 NAVIER_LOG_FORMAT=json \
  cargo run -p app --bin navier -- tape 2>> logs/navier.log
```

- **Grafana** → http://localhost:3000 (anonymous admin; no login). Dashboards *navier — Hot-loop
  jitter* and *navier — Connectivity & feed* are auto-provisioned under the `navier` folder.
- **Prometheus** → http://localhost:9090 (Status → Targets shows the `navier` job `up`).
- **Raw metrics** → `curl -s localhost:9100/metrics | grep navier_`.
- **Logs** → Grafana → Explore → Loki, query `{service="navier"}`.

Tear down: `docker compose -f infra/compose/docker-compose.yml down` (add `-v` to drop volumes).

## Platform notes

- The Prometheus scrape target is `host.docker.internal:9100`. This resolves to the host on Docker
  Desktop (macOS/Windows) out of the box; on Linux the `extra_hosts: host-gateway` entry in the
  compose file makes it work too.
- Dashboards are committed JSON ([grafana/dashboards](./grafana/dashboards)). Edit in the Grafana
  UI, then export-and-commit the JSON — they are code, not click-ops.

## Containerizing navier

The repo-root [`Dockerfile`](../Dockerfile) builds the `navier` binary (multi-stage, cargo-chef
cached, `debian:bookworm-slim` runtime):

```bash
docker build -t navier .
docker run --rm -p 9100:9100 navier --help
```
