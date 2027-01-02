import { readdirSync, readFileSync } from 'node:fs';

// TC-INT-UPD-015
const contract = new URL('../../specs/features/SPEC-D03-auto-update/contracts/mock-server-scenarios.md', import.meta.url);
const source = new URL('./src/', import.meta.url);
const ids = new Set(
  Array.from(readFileSync(contract, 'utf8').matchAll(/^\| ((?:`[a-z\d-]+`(?:, )?)+) \|/gm),
    ([, cell]) => Array.from(cell.matchAll(/`([a-z\d-]+)`/g), ([, id]) => id)).flat(),
);
const tests = readdirSync(source).filter((name) => name.endsWith('tests.rs'))
  .map((name) => readFileSync(new URL(name, source), 'utf8')).join('\n');
const used = new Set(Array.from(tests.matchAll(/\bscenario\("([a-z\d-]+)"\)/g), ([, id]) => id));

const missing = [...ids].filter((id) => !used.has(id));
const extra = [...used].filter((id) => !ids.has(id));
if (ids.size === 0 || missing.length || extra.length) {
  console.error(`TC-INT-UPD-015: missing [${missing.join(', ')}], unknown [${extra.join(', ')}]`);
  process.exitCode = 1;
} else {
  console.log(`TC-INT-UPD-015: ${ids.size}/${ids.size} scenarios covered`);
}
