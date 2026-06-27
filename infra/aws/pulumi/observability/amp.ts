import * as aws from "@pulumi/aws";

// Amazon Managed Prometheus — the metrics store. The ADOT sidecar remote-writes here;
// AMG queries it as a datasource. The remote-write URL is `${prometheusEndpoint}api/v1/remote_write`.
export function amp(alias = "navier"): aws.amp.Workspace {
  return new aws.amp.Workspace(alias, {
    alias,
  });
}
