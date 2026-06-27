// navier — AWS ap-northeast-1 deployment, thin composition root.
//
// SKETCH (ADR-0004): typed + compiling, NEVER applied. No `pulumi up` until Phase 4 + creds.
// Each module exports a typed factory; here we wire them and thread cross-module values as
// typed args (no globals). Network inputs (VPC subnets / SGs) are read from stack config —
// the VPC itself is out of scope for this sketch and provisioned separately.

import * as pulumi from "@pulumi/pulumi";
import * as aws from "@pulumi/aws";

import { ecr } from "./platform/ecr";
import { iam } from "./platform/iam";
import { agentWalletSecret } from "./platform/ssm";
import { ecs } from "./platform/ecs";
import { amp } from "./observability/amp";
import { amg } from "./observability/amg";

const cfg = new pulumi.Config();
const region = aws.config.requireRegion();

const imageTag = cfg.get("imageTag") ?? "latest";
const desiredCount = cfg.getNumber("desiredCount") ?? 1;
// Placeholders — supply real network ids at deploy time (the VPC is provisioned separately).
const subnetIds = cfg.getObject<string[]>("subnetIds") ?? [];
const securityGroupIds = cfg.getObject<string[]>("securityGroupIds") ?? [];

// --- platform ---------------------------------------------------------------
const repo = ecr();
const secret = agentWalletSecret();

// --- observability ----------------------------------------------------------
const prometheus = amp();

// Service-managed Grafana needs a role it assumes to reach datasources.
const grafanaRole = new aws.iam.Role("navier-grafana", {
  assumeRolePolicy: JSON.stringify({
    Version: "2012-10-17",
    Statement: [
      {
        Effect: "Allow",
        Principal: { Service: "grafana.amazonaws.com" },
        Action: "sts:AssumeRole",
      },
    ],
  }),
});
const grafana = amg({ roleArn: grafanaRole.arn });

// --- iam (needs the AMP + secret ARNs) --------------------------------------
const roles = iam({
  secretArns: [secret.arn],
  ampWorkspaceArn: prometheus.arn,
});

// --- compute ----------------------------------------------------------------
const imageUri = pulumi.interpolate`${repo.repositoryUrl}:${imageTag}`;
const ampRemoteWrite = pulumi.interpolate`${prometheus.prometheusEndpoint}api/v1/remote_write`;

const compute = ecs({
  imageUri,
  roles,
  agentWalletSecretArn: secret.arn,
  ampRemoteWriteEndpoint: ampRemoteWrite,
  region,
  subnetIds,
  securityGroupIds,
  desiredCount,
});

// --- outputs ----------------------------------------------------------------
export const ecrRepoUrl = repo.repositoryUrl;
export const ecsServiceName = compute.service.name;
export const ampWorkspaceId = prometheus.id;
export const amgWorkspaceUrl = grafana.endpoint;
