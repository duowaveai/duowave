#!/usr/bin/env node
// The speech language packs as our server gives them (docs/plans/multilingual-speech.md, «The foundation» and stage
// 8): `packs/<kind>/<code>.json`, every pack file of gateway/locales/{commands,talk,sense,thinking}/, and
// `packs/index.json`, for every kind and language its version, format, status and sha256. A gateway takes a pack only
// when the index is signed by a packages key (`index.json.minisig` beside it) and the pack's hash is the one the index
// names: DuoWave's catalog site signs the index at deploy with the packages key, as it signs catalog.json and the
// hearing files. This script never signs. The private-terms check runs over what it wrote; a find stops it.
//
//   node scripts/packs/bundle-language.mjs <folder>     writes <folder>/packs/index.json and <folder>/packs/<kind>/
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const LOCALES = path.join(ROOT, 'gateway', 'locales');
const KINDS = ['commands', 'talk', 'sense', 'thinking'];
// The index's own format (INDEX_FORMAT of crates/duowave-base/src/locale/packs/refresh.rs).
const INDEX_FORMAT = 1;

const out = process.argv[2];
if (!out) {
    console.error('usage: node scripts/packs/bundle-language.mjs <folder>');
    process.exit(2);
}
const folder = path.join(out, 'packs');
const index = { format: INDEX_FORMAT, packs: {} };
const faults = [];
let drafts = 0;
for (const kind of KINDS) {
    mkdirSync(path.join(folder, kind), { recursive: true });
    index.packs[kind] = {};
    for (const name of readdirSync(path.join(LOCALES, kind)).filter((name) => name.endsWith('.json')).sort()) {
        const code = name.slice(0, -'.json'.length);
        const bytes = readFileSync(path.join(LOCALES, kind, name));
        let header;
        try {
            header = JSON.parse(bytes.toString('utf8'));
        } catch (error) {
            faults.push(`${kind}/${name}: ${error.message}`);
            continue;
        }
        const { language, version, format, status } = header;
        if (language !== code) faults.push(`${kind}/${name}: the pack says it is «${language}»`);
        if (!Number.isInteger(version) || version < 1) faults.push(`${kind}/${name}: version ${version}`);
        if (!Number.isInteger(format) || format < 1) faults.push(`${kind}/${name}: format ${format}`);
        if (!['draft', 'checked'].includes(status)) faults.push(`${kind}/${name}: status ${status}`);
        if (status === 'draft') drafts++;
        // The file as it is: its hash is the one the gateway checks.
        writeFileSync(path.join(folder, kind, name), bytes);
        index.packs[kind][code] = { version, format, status, sha256: createHash('sha256').update(bytes).digest('hex') };
    }
}
if (faults.length) {
    console.error(faults.join('\n'));
    process.exit(1);
}
writeFileSync(path.join(folder, 'index.json'), `${JSON.stringify(index, null, 2)}\n`);
// Nothing private goes out: the drafts are a model's words.
execFileSync(process.execPath, [path.join(ROOT, 'scripts', 'release', 'check-private.mjs'), '--dir', folder], {
    cwd: ROOT,
    stdio: 'inherit',
});
const count = Object.values(index.packs).reduce((sum, languages) => sum + Object.keys(languages).length, 0);
console.log(`${folder}: index.json and ${count} packs (${drafts} drafts); sign index.json (index.json.minisig) before it goes out`);
