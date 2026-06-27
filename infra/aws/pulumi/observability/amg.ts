import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

// Amazon Managed Grafana — the dashboard surface.
//
// It reuses the SAME dashboard JSON as the local stack (infra/grafana/dashboards/*.json):
// connectivity-feed, hot-loop-jitter, navier-trading. At deploy time those are pushed via the
// Grafana HTTP API / a grafana provider against this workspace's endpoint (out of scope for this
// sketch — provisioning the dashboards is a follow-up once the workspace + AMP datasource exist).
//
// AMP is wired as a Prometheus datasource (PROMETHEUS in dataSources); SSO handles auth.
export function amg(args: {
  name?: string;
  roleArn: pulumi.Input<string>;
}): aws.grafana.Workspace {
  const name = args.name ?? "navier";
  return new aws.grafana.Workspace(name, {
    name,
    accountAccessType: "CURRENT_ACCOUNT",
    authenticationProviders: ["AWS_SSO"],
    permissionType: "SERVICE_MANAGED",
    dataSources: ["PROMETHEUS", "CLOUDWATCH"],
    roleArn: args.roleArn,
  });
}
