import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";
import { adotSidecar } from "../observability/adot";
import { Roles } from "./iam";

export interface EcsArgs {
  imageUri: pulumi.Input<string>;
  roles: Roles;
  agentWalletSecretArn: pulumi.Input<string>;
  ampRemoteWriteEndpoint: pulumi.Input<string>;
  region: pulumi.Input<string>;
  subnetIds: pulumi.Input<string>[];
  securityGroupIds: pulumi.Input<string>[];
  desiredCount?: pulumi.Input<number>;
  name?: string;
}

export interface EcsService {
  cluster: aws.ecs.Cluster;
  service: aws.ecs.Service;
  taskDefinition: aws.ecs.TaskDefinition;
}

// ECS cluster + a Fargate service running the navier trader alongside the ADOT sidecar.
// The trader exports OTLP to localhost:4317 (the sidecar); the sidecar remote-writes to AMP.
// The agent-wallet key is injected by the ECS agent from Secrets Manager — never baked in.
export function ecs(args: EcsArgs): EcsService {
  const name = args.name ?? "navier";

  const cluster = new aws.ecs.Cluster(name, {
    name,
    settings: [{ name: "containerInsights", value: "enabled" }],
  });

  const logs = new aws.cloudwatch.LogGroup(`${name}-logs`, {
    name: `/ecs/${name}`,
    retentionInDays: 30,
  });

  const trader: pulumi.Output<aws.ecs.ContainerDefinition> = pulumi
    .all([args.imageUri, args.region, logs.name, args.agentWalletSecretArn])
    .apply(([image, region, logGroup, secretArn]): aws.ecs.ContainerDefinition => ({
      name: "navier",
      image,
      essential: true,
      environment: [
        // Ship telemetry to the task-local ADOT sidecar (vitals `otlp` feature).
        { name: "OTEL_EXPORTER_OTLP_ENDPOINT", value: "http://localhost:4317" },
        { name: "AWS_REGION", value: region },
      ],
      secrets: [{ name: "AGENT_WALLET_KEY", valueFrom: secretArn }],
      logConfiguration: {
        logDriver: "awslogs",
        options: {
          "awslogs-group": logGroup,
          "awslogs-region": region,
          "awslogs-stream-prefix": "navier",
        },
      },
    }));

  const sidecar = adotSidecar({
    ampRemoteWriteEndpoint: args.ampRemoteWriteEndpoint,
    region: args.region,
    logGroup: logs.name,
  });

  const containers = pulumi
    .all([trader, sidecar])
    .apply((defs) => JSON.stringify(defs));

  const taskDefinition = new aws.ecs.TaskDefinition(name, {
    family: name,
    cpu: "1024",
    memory: "2048",
    networkMode: "awsvpc",
    requiresCompatibilities: ["FARGATE"],
    // arm64 / Graviton everywhere (ADR-0008): same ISA as the Apple-Silicon dev box, one image
    // built `--platform linux/arm64` (Dockerfile). The ADOT sidecar image is multi-arch.
    runtimePlatform: {
      cpuArchitecture: "ARM64",
      operatingSystemFamily: "LINUX",
    },
    executionRoleArn: args.roles.execution.arn,
    taskRoleArn: args.roles.task.arn,
    containerDefinitions: containers,
  });

  const service = new aws.ecs.Service(name, {
    name,
    cluster: cluster.arn,
    taskDefinition: taskDefinition.arn,
    desiredCount: args.desiredCount ?? 1,
    launchType: "FARGATE",
    networkConfiguration: {
      subnets: args.subnetIds,
      securityGroups: args.securityGroupIds,
      assignPublicIp: false,
    },
  });

  return { cluster, service, taskDefinition };
}
