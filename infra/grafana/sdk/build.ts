// Compile the TypeScript dashboards → infra/grafana/dashboards/*.json (the provisioned artifacts).
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import cockpit from './cockpit.js';
import executions from './executions.js';

const out = join(dirname(fileURLToPath(import.meta.url)), '..', 'dashboards');
for (const [name, d] of Object.entries({ cockpit, executions })) {
  writeFileSync(join(out, `${name}.json`), JSON.stringify(d.build(), null, 2) + '\n');
  process.stdout.write(`wrote ${name}.json\n`);
}
