import * as aws from "@pulumi/aws";

// ECR repository holding the `navier` container image (built from the repo-root Dockerfile).
// Images are linux/arm64 (ADR-0008 — Graviton/Fargate ARM64; see ecs.ts runtimePlatform).
// Immutable tags + scan-on-push so a deployed digest can never be silently overwritten.
export function ecr(name = "navier"): aws.ecr.Repository {
  return new aws.ecr.Repository(name, {
    name,
    imageTagMutability: "IMMUTABLE",
    imageScanningConfiguration: { scanOnPush: true },
    encryptionConfigurations: [{ encryptionType: "AES256" }],
  });
}
