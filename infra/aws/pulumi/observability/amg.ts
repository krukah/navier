import * as aws from "@pulumi/aws";
import * as pulumi from "@pulumi/pulumi";

/**
 * Amazon Managed Grafana, the dashboard surface. It serves the same dashboard JSON as the local
 * stack (infra/grafana/dashboards/*.json), pushed to this workspace's endpoint at deploy time (not
 * yet provisioned here). AMP is wired as a Prometheus datasource; SSO handles auth.
 */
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
