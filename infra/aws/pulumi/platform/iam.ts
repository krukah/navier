import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

/** The ECS agent's `execution` role (image pull, logs) and the container's `task` role. */
export interface Roles {
  execution: aws.iam.Role;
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

/**
 * Two least-privilege roles for the Fargate task. `execution` gets the managed task-execution
 * policy plus a Secrets Manager read to inject the agent-wallet secret; `task` gets only
 * aps:RemoteWrite on the AMP workspace, for ADOT. ARNs are threaded in, so iam.ts owns nothing else.
 */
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
