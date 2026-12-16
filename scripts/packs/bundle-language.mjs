#!/usr/bin/env node
// The language packs as our server gives them (docs/plans/multilingual-speech.md, «The foundation» and stage 8;
// docs/plans/panel-languages.md, stages 1 and 3): `packs/<kind>/<code>.json` and `packs/index.json`, for every kind and
// language its version, format, status and sha256. A gateway takes a pack only when the index is signed by a packages
// key (`index.json.minisig` beside it) and the pack's hash is the one the index names: DuoWave's catalog site signs the
// index at deploy with the packages key, as it signs catalog.json and the hearing files. This script never signs. The
// private-terms check runs over what it wrote; a find stops it.
//
// - The speech kinds (commands, talk, sense, thinking): every pack file of gateway/locales/<kind>/, as it is.
// - `texts`, the gateway's own words: every language folder gateway/locales/<code>/ but ru and en (built in), its areas
//   in one pack, `{texts: {"area.key": "…"}, tables: {"Русский": "…"}}`.
// - `panel`, the panel's words: every language folder panel/src/i18n/locales/<code>/ but ru and en, bundled by esbuild
//   into one module without imports; its helpers (`plural` and the others) it takes from the panel at run time
//   (`globalThis.__duowave_i18n`, panel/src/i18n/index.ts).
//   The words' packs are versioned by the time of the last commit that touched the language's files (now, when they
//   have changes not committed), so a pack changes version only when its words do.
//
//   node scripts/packs/bundle-language.mjs <folder>     writes <folder>/packs/index.json and <folder>/packs/<kind>/
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const LOCALES = path.join(ROOT, 'gateway', 'locales');
const PANEL_LOCALES = path.join(ROOT, 'panel', 'src', 'i18n', 'locales');
const SPEECH = ['commands', 'talk', 'sense', 'thinking'];
const BUILT_IN = ['ru', 'en'];
// The index's own format (INDEX_FORMAT of crates/duowave-base/src/locale/packs/refresh.rs).
const INDEX_FORMAT = 1;
// The words' packs' formats (FORMAT of crates/duowave-base/src/locale/text.rs and panel.rs).
const TEXTS_FORMAT = 1;
const PANEL_FORMAT = 1;

const out = process.argv[2];
if (!out) {
    console.error('usage: node scripts/packs/bundle-language.mjs <folder>');
    process.exit(2);
}
const folder = path.join(out, 'packs');
const index = { format: INDEX_FORMAT, packs: {} };
const faults = [];
let drafts = 0;

function add(kind, code, bytes) {
    let header;
    try {
        header = JSON.parse(bytes.toString('utf8'));
    } catch (error) {
        faults.push(`${kind}/${code}: ${error.message}`);
        return;
    }
    const { language, version, format, status } = header;
    if (language !== code) faults.push(`${kind}/${code}: the pack says it is «${language}»`);
    if (!Number.isInteger(version) || version < 1) faults.push(`${kind}/${code}: version ${version}`);
    if (!Number.isInteger(format) || format < 1) faults.push(`${kind}/${code}: format ${format}`);
    if (!['draft', 'checked'].includes(status)) faults.push(`${kind}/${code}: status ${status}`);
    if (status === 'draft') drafts++;
    mkdirSync(path.join(folder, kind), { recursive: true });
    // The file as it is: its hash is the one the gateway checks.
    writeFileSync(path.join(folder, kind, `${code}.json`), bytes);
    index.packs[kind] ??= {};
    index.packs[kind][code] = { version, format, status, sha256: createHash('sha256').update(bytes).digest('hex') };
}

/** The language folders of `dir` but the built-in ones. */
function languagesIn(dir) {
    if (!existsSync(dir)) return [];
    return readdirSync(dir, { withFileTypes: true })
        .filter((entry) => entry.isDirectory() && /^[a-z]{2,3}$/.test(entry.name) && !BUILT_IN.includes(entry.name))
        .map((entry) => entry.name)
        .sort();
}

/** The time of the last commit that touched `dir`, in seconds; now, when it has changes not committed. */
function versionOf(dir) {
    const relative = path.relative(ROOT, dir);
    const dirty = execFileSync('git', ['status', '--porcelain', '--', relative], { cwd: ROOT, encoding: 'utf8' }).trim();
    if (dirty) return Math.floor(Date.now() / 1000);
    const time = execFileSync('git', ['log', '-1', '--format=%ct', '--', relative], { cwd: ROOT, encoding: 'utf8' }).trim();
    return Number(time) || Math.floor(Date.now() / 1000);
}

/** A words' pack is checked when its folder says so: a file `checked` in it, put there by the person who read it. */
const statusOf = (dir) => (existsSync(path.join(dir, 'checked')) ? 'checked' : 'draft');

// ─── The speech kinds ───────────────────────────────────────────────────────────────────────────

for (const kind of SPEECH) {
    for (const name of readdirSync(path.join(LOCALES, kind)).filter((name) => name.endsWith('.json')).sort()) {
        add(kind, name.slice(0, -'.json'.length), readFileSync(path.join(LOCALES, kind, name)));
    }
}

// ─── The gateway's words ────────────────────────────────────────────────────────────────────────

const SPEECH_FOLDERS = new Set(SPEECH);
for (const code of languagesIn(LOCALES).filter((code) => !SPEECH_FOLDERS.has(code))) {
    const dir = path.join(LOCALES, code);
    const texts = {};
    let tables = {};
    for (const name of readdirSync(dir).filter((name) => name.endsWith('.json')).sort()) {
        const area = name.slice(0, -'.json'.length);
        let lines;
        try {
            lines = JSON.parse(readFileSync(path.join(dir, name), 'utf8'));
        } catch (error) {
            faults.push(`texts/${code}/${name}: ${error.message}`);
            continue;
        }
        if (area === 'tables') tables = lines;
        else for (const [key, line] of Object.entries(lines)) texts[`${area}.${key}`] = line;
    }
    const pack = { language: code, version: versionOf(dir), format: TEXTS_FORMAT, status: statusOf(dir), texts, tables };
    add('texts', code, Buffer.from(`${JSON.stringify(pack)}\n`));
}

// ─── The panel's words ──────────────────────────────────────────────────────────────────────────

const panelLanguages = languagesIn(PANEL_LOCALES).filter((code) => existsSync(path.join(PANEL_LOCALES, code, 'index.ts')));
if (panelLanguages.length) {
    // esbuild as the panel's vite has it: no dependency of its own.
    const vite = createRequire(path.join(ROOT, 'panel', 'package.json')).resolve('vite/package.json');
    const esbuild = createRequire(vite)('esbuild');
    const HELPERS = ['plural', 'fmt', 'formatList', 'formatNumber', 'formatDate', 'locale', 'pick'];
    const helpers = {
        name: 'panel-helpers',
        setup(build) {
            // A dictionary's helpers are the panel's own, read at the call: the panel's language, not the bundle's.
            build.onResolve({ filter: /(^|\/)format(\.ts)?$/ }, () => ({ path: 'format', namespace: 'panel-helpers' }));
            build.onLoad({ filter: /.*/, namespace: 'panel-helpers' }, () => ({
                contents: HELPERS.map((name) => `export const ${name} = (...args) => globalThis.__duowave_i18n.${name}(...args);`).join('\n'),
                loader: 'js',
            }));
        },
    };
    for (const code of panelLanguages) {
        const dir = path.join(PANEL_LOCALES, code);
        let module;
        try {
            const built = await esbuild.build({
                entryPoints: [path.join(dir, 'index.ts')],
                bundle: true,
                format: 'esm',
                platform: 'browser',
                target: 'es2022',
                minifyWhitespace: true,
                minifySyntax: true,
                legalComments: 'none',
                charset: 'utf8',
                write: false,
                plugins: [helpers],
                logLevel: 'silent',
            });
            module = built.outputFiles[0].text;
        } catch (error) {
            faults.push(`panel/${code}: ${error.message}`);
            continue;
        }
        if (/^\s*import[\s{]/m.test(module) || module.includes('import(')) faults.push(`panel/${code}: the module still imports`);
        const pack = { language: code, version: versionOf(dir), format: PANEL_FORMAT, status: statusOf(dir), module };
        add('panel', code, Buffer.from(`${JSON.stringify(pack)}\n`));
    }
}

if (faults.length) {
    console.error(faults.join('\n'));
    process.exit(1);
}
mkdirSync(folder, { recursive: true });
writeFileSync(path.join(folder, 'index.json'), `${JSON.stringify(index, null, 2)}\n`);
// Nothing private goes out: the drafts are a model's words.
execFileSync(process.execPath, [path.join(ROOT, 'scripts', 'release', 'check-private.mjs'), '--dir', folder], {
    cwd: ROOT,
    stdio: 'inherit',
});
const count = Object.values(index.packs).reduce((sum, languages) => sum + Object.keys(languages).length, 0);
console.log(`${folder}: index.json and ${count} packs (${drafts} drafts); sign index.json (index.json.minisig) before it goes out`);
