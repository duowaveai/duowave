#!/usr/bin/env node
// The hearing core's data as a program's server gives it (docs/plans/hearing-core-and-apps.md, «Languages as data»):
// `hearing/models.json`, the models' catalog as it is built in, and `hearing/packs.json`, every language pack in one
// file with the built-in packs' version (BUILT_IN_VERSION of crates/duowave-hearing/src/packs.rs). A program takes them
// only with a minisign signature beside each (`<file>.minisig`) by a key of its edition: DuoWave's catalog site signs
// them at deploy with the packages key, as it signs catalog.json. This script never signs.
//
//   node scripts/packs/bundle.mjs <folder>     writes <folder>/hearing/models.json and packs.json
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const CORE = path.join(ROOT, 'crates', 'duowave-hearing');
const out = process.argv[2];
if (!out) {
    console.error('usage: node scripts/packs/bundle.mjs <folder>');
    process.exit(2);
}
const version = Number(readFileSync(path.join(CORE, 'src', 'packs.rs'), 'utf8').match(/BUILT_IN_VERSION: u64 = (\d+);/)?.[1]);
if (!version) throw new Error('BUILT_IN_VERSION is not in packs.rs');
const packs = {};
for (const name of readdirSync(path.join(CORE, 'packs')).filter((name) => name.endsWith('.json')).sort()) {
    packs[name.slice(0, -5)] = JSON.parse(readFileSync(path.join(CORE, 'packs', name), 'utf8'));
}
const folder = path.join(out, 'hearing');
mkdirSync(folder, { recursive: true });
writeFileSync(path.join(folder, 'models.json'), readFileSync(path.join(CORE, 'catalog', 'models.json')));
writeFileSync(path.join(folder, 'packs.json'), `${JSON.stringify({ version, packs })}\n`);
console.log(`${folder}: models.json (catalog ${JSON.parse(readFileSync(path.join(folder, 'models.json'), 'utf8')).version}), packs.json (${Object.keys(packs).length} packs, version ${version}); sign both before they go out`);
