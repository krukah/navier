#!/usr/bin/env bash
# Compile the Grafonnet dashboards → infra/grafana/dashboards/*.json.
# Single source of truth for the compile step (CI + justfile call this).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="$here/../dashboards"

for src in "$here"/dashboards/*.jsonnet; do
  name="$(basename "$src" .jsonnet)"
  jsonnet -J "$here/vendor" "$src" >"$out/$name.json"
  echo "compiled $name"
done
