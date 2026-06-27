import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

// The AWS Distro for OpenTelemetry collector, run as a SIDECAR in the navier task.
// Data flow: navier emits OTLP (vitals `otlp` feature) → this sidecar → AMP remote-write
// + CloudWatch Logs. The trader talks only to localhost:4317; the collector owns egress.
//
// Returns a container definition (the shape ecs.ts splices into `containerDefinitions`),
// not a resource — it has no standalone lifecycle.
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
