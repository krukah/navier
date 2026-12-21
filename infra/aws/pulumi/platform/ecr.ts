import * as aws from "@pulumi/aws";

/**
 * ECR repository holding the linux/arm64 `navier` image built from the repo-root Dockerfile.
 * Immutable tags and scan-on-push, so a deployed digest can never be silently overwritten.
 */
export function ecr(name = "navier"): aws.ecr.Repository {
  return new aws.ecr.Repository(name, {
    name,
    imageTagMutability: "IMMUTABLE",
    imageScanningConfiguration: { scanOnPush: true },
    encryptionConfigurations: [{ encryptionType: "AES256" }],
  });
}
