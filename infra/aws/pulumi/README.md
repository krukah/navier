# infra/aws/pulumi — UNDEPLOYED SKETCH

Pulumi + TypeScript IaC for the navier `ap-northeast-1` deployment. Mirrors `rbp/infra/pulumi`.

> **DO NOT DEPLOY.** This is a typed, compiling SKETCH per ADR-0004. There is **no
> `pulumi up` / `pulumi preview`** against any cloud until Phase 4 (live observability) lands
> and a human runs it with credentials. Building/typechecking is the only supported action here.

## Use

```sh
npm ci          # install pinned deps (writes node_modules, gitignored)
npm run build   # tsc --noEmit — typecheck only
```

## Layout

| File | Resource |
| --- | --- |
| `index.ts` | Composition root — wires modules, exports outputs. |
| `platform/ecr.ts` | ECR repo for the navier image. |
| `platform/iam.ts` | Task + execution roles (least privilege). |
| `platform/ssm.ts` | Secrets Manager resource for the agent-wallet key (value set out-of-band). |
| `platform/ecs.ts` | ECS cluster + Fargate service (navier + ADOT sidecar). |
| `observability/amp.ts` | Amazon Managed Prometheus workspace. |
| `observability/amg.ts` | Amazon Managed Grafana (reuses `infra/grafana/dashboards/*.json`). |
| `observability/adot.ts` | ADOT collector sidecar container def (OTLP → AMP + CloudWatch Logs). |

State is intended in S3 + KMS (`ap-northeast-1`); see `Pulumi.yaml`. `Pulumi.dev.yaml` is a
placeholders-only example stack. The agent-wallet key is never committed — set it at deploy with
`pulumi config set --secret navier:agentWalletKey <value>`.
