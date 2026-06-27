import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

export interface Roles {
  // Assumed by the ECS agent to pull the image + write logs (the "execution" role).
  execution: aws.iam.Role;
  // Assumed by the running container (the "task" role) — app-level AWS access only.
  task: aws.iam.Role;
}

const assumeByEcsTasks: aws.iam.PolicyDocument = {
  Version: "2012-10-17",
  Statement: [
    {
      Effect: "Allow",
      Principal: { Service: "ecs-tasks.amazonaws.com" },
      Action: "sts:AssumeRole",
    },
  ],
};

// Two least-privilege roles for the Fargate task.
//
// execution: AWS-managed AmazonECSTaskExecutionRolePolicy (ECR pull + CloudWatch Logs),
//   plus the explicit Secrets Manager read needed to inject the agent-wallet secret as an
//   env var at task start. Threaded in as ARNs so iam.ts owns no other module's resources.
// task: the in-container identity. ADOT remote-writes to AMP under this role, so it gets
//   aps:RemoteWrite scoped to the workspace ARN. Nothing else by default.
export function iam(args: {
  secretArns: pulumi.Input<string>[];
  ampWorkspaceArn: pulumi.Input<string>;
  name?: string;
}): Roles {
  const name = args.name ?? "navier";

  const execution = new aws.iam.Role(`${name}-exec`, {
    assumeRolePolicy: JSON.stringify(assumeByEcsTasks),
  });

  new aws.iam.RolePolicyAttachment(`${name}-exec-managed`, {
    role: execution.name,
    policyArn:
      "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy",
  });

  new aws.iam.RolePolicy(`${name}-exec-secrets`, {
    role: execution.id,
    policy: pulumi.jsonStringify({
      Version: "2012-10-17",
      Statement: [
        {
          Effect: "Allow",
          Action: ["secretsmanager:GetSecretValue"],
          Resource: args.secretArns,
        },
      ],
    }),
  });

  const task = new aws.iam.Role(`${name}-task`, {
    assumeRolePolicy: JSON.stringify(assumeByEcsTasks),
  });

  new aws.iam.RolePolicy(`${name}-task-amp`, {
    role: task.id,
    policy: pulumi.jsonStringify({
      Version: "2012-10-17",
      Statement: [
        {
          Effect: "Allow",
          Action: ["aps:RemoteWrite", "aps:GetSeries", "aps:GetLabels", "aps:GetMetricMetadata"],
          Resource: args.ampWorkspaceArn,
        },
      ],
    }),
  });

  return { execution, task };
}
