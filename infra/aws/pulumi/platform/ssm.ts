import * as aws from "@pulumi/aws";

// The agent-wallet private key lives in Secrets Manager — NEVER in an image, env file, or log.
// This declares the secret *resource* (an empty container) and returns its ARN; the real value
// is set out-of-band (console / `aws secretsmanager put-secret-value`) and is never in Pulumi state.
// ecs.ts wires `secrets: [{ name: "AGENT_WALLET_KEY", valueFrom: <this arn> }]` into the task def so
// the ECS agent injects it at start under the execution role's GetSecretValue grant.
export function agentWalletSecret(name = "navier/agent-wallet-key"): aws.secretsmanager.Secret {
  return new aws.secretsmanager.Secret(name.replace(/\//g, "-"), {
    name,
    description: "navier agent-wallet private key — value set out-of-band, never via Pulumi.",
    recoveryWindowInDays: 7,
  });
}
