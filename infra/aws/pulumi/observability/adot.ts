import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

/**
 * The AWS Distro for OpenTelemetry collector, a sidecar in the navier task: navier emits OTLP to
 * localhost:4317 and the collector owns egress to AMP remote-write and CloudWatch Logs. Yields a
 * container definition for ecs.ts, not a resource, so it has no standalone lifecycle.
 */
export interface AdotArgs {
  ampRemoteWriteEndpoint: pulumi.Input<string>;
  region: pulumi.Input<string>;
  logGroup: pulumi.Input<string>;
  image?: pulumi.Input<string>;
}

export function adotSidecar(args: AdotArgs): pulumi.Output<aws.ecs.ContainerDefinition> {
  const image =
    args.image ?? "public.ecr.aws/aws-observability/aws-otel-collector:latest";

  return pulumi
    .all([args.ampRemoteWriteEndpoint, args.region, args.logGroup, image])
    .apply(([endpoint, region, logGroup, img]): aws.ecs.ContainerDefinition => ({
      name: "adot-collector",
      image: img,
      essential: true,
      // OTLP gRPC receiver the trader writes to over the task-local bridge.
      portMappings: [{ containerPort: 4317, protocol: "tcp" }],
      environment: [
        { name: "AMP_REMOTE_WRITE_ENDPOINT", value: endpoint },
        { name: "AWS_REGION", value: region },
      ],
      logConfiguration: {
        logDriver: "awslogs",
        options: {
          "awslogs-group": logGroup,
          "awslogs-region": region,
          "awslogs-stream-prefix": "adot",
        },
      },
    }));
}
