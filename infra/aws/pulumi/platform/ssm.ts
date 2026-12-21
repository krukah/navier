import * as aws from "@pulumi/aws";

/**
 * The agent-wallet private key's Secrets Manager entry — never in an image, env file, or log.
 * Declares an empty secret; the value is set out-of-band and never enters Pulumi state. ecs.ts
 * maps it to `AGENT_WALLET_KEY`, injected at start under the execution role's read grant.
 */
export function agentWalletSecret(name = "navier/agent-wallet-key"): aws.secretsmanager.Secret {
  return new aws.secretsmanager.Secret(name.replace(/\//g, "-"), {
    name,
    description: "navier agent-wallet private key — value set out-of-band, never via Pulumi.",
    recoveryWindowInDays: 7,
  });
}
