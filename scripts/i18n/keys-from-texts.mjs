#!/usr/bin/env node
// The gateway's words by name (docs/plans/panel-languages.md, stage 0): every `tr!("Русский текст")` of the Rust code
// becomes `tr!(area::key)`, its Russian goes into gateway/locales/ru/<area>.json and its English into
// gateway/locales/en/<area>.json under the same key. The key is made from the English («Reads a secret» →
// `reads_secret`), the area is the English file the text was in, and one text gets one key wherever it is used.
//
// It may run again at any time, on any branch: it moves only what is still written the old way. A Russian text that
// has a key already keeps it; an old `"Русский": "English"` line in an English file is taken and moved. English lines
// keyed by a Russian text that no `tr!` uses are the words of the code's tables (`translate(spec.about)`,
// `translate_str`): they go to gateway/locales/en/tables.json, still keyed by their Russian.
//
//   node scripts/i18n/keys-from-texts.mjs            moves, then prints what it did and what it could not
//   node scripts/i18n/keys-from-texts.mjs --check    moves nothing; fails when a `tr!("…")` is left
import { readFileSync, readdirSync, statSync, writeFileSync, existsSync, mkdirSync } from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const LOCALES = path.join(ROOT, 'gateway', 'locales');
const RU = path.join(LOCALES, 'ru');
const EN = path.join(LOCALES, 'en');
const TABLES = 'tables';
const CHECK = process.argv.includes('--check');

/** A key: lower case words joined by `_`, a Rust identifier. */
const KEY = /^[a-z][a-z0-9_]*$/;
const KEYWORDS = new Set(
    'as async await break const continue crate dyn else enum extern false fn for gen if impl in let loop match mod move mut pub ref return self static struct super trait true try type unsafe use where while abstract become box do final macro override priv typeof unsized virtual yield union'.split(' '),
);
const SKIP = new Set(['a', 'an', 'the']);

// ─── The catalogs as they are ───────────────────────────────────────────────────────────────────

const readJson = (file) => (existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {});
const areasIn = (dir) => (existsSync(dir) ? readdirSync(dir).filter((name) => name.endsWith('.json')).map((name) => name.slice(0, -5)) : []);

/** Russian by key, per area: what has been moved already. */
const ru = new Map(areasIn(RU).map((area) => [area, readJson(path.join(RU, `${area}.json`))]));
/** English per area: keyed lines and, until moved, lines keyed by a Russian text. */
const en = new Map(areasIn(EN).map((area) => [area, readJson(path.join(EN, `${area}.json`))]));
if (!en.has(TABLES)) en.set(TABLES, {});

/** A Russian text → `area.key`, for the texts that have a key. */
const keyOf = new Map();
for (const [area, texts] of ru) for (const [key, text] of Object.entries(texts)) if (!keyOf.has(text)) keyOf.set(text, `${area}.${key}`);

/** A Russian text → { area, english } from an old line, in the order of the files (tables last). */
const oldLine = new Map();
for (const [area, texts] of [...en].sort(([a], [b]) => (a === TABLES) - (b === TABLES) || a.localeCompare(b))) {
    for (const [source, english] of Object.entries(texts)) {
        if (KEY.test(source) && area !== TABLES) continue;
        if (!oldLine.has(source)) oldLine.set(source, { area: area === TABLES ? null : area, english });
    }
}

// ─── The code ───────────────────────────────────────────────────────────────────────────────────

function rustFiles() {
    const roots = [path.join(ROOT, 'gateway', 'src'), ...readdirSync(path.join(ROOT, 'crates')).map((name) => path.join(ROOT, 'crates', name, 'src'))];
    const out = [];
    const walk = (dir) => {
        if (!existsSync(dir)) return;
        for (const name of readdirSync(dir)) {
            const file = path.join(dir, name);
            if (statSync(file).isDirectory()) walk(file);
            else if (name.endsWith('.rs') && !file.endsWith(path.join('locale', 'text.rs'))) out.push(file);
        }
    };
    roots.forEach(walk);
    return out.sort();
}

/** A Rust string literal from the `"` at `at`: its end (after the closing quote) and its value. */
function literal(code, at) {
    let value = '';
    let index = at + 1;
    while (index < code.length) {
        const char = code[index];
        if (char === '"') return { end: index + 1, value };
        if (char === '\\') {
            const next = code[index + 1];
            if (next === '\n') {
                index += 2;
                while (/\s/.test(code[index] ?? '')) index += 1;
                continue;
            }
            const simple = { n: '\n', t: '\t', r: '\r', '0': '\0', '\\': '\\', '"': '"', "'": "'" }[next];
            if (simple !== undefined) {
                value += simple;
                index += 2;
                continue;
            }
            if (next === 'u') {
                const close = code.indexOf('}', index);
                value += String.fromCodePoint(parseInt(code.slice(index + 3, close), 16));
                index = close + 1;
                continue;
            }
            throw new Error(`an escape \\${next} the script does not read`);
        }
        value += char;
        index += 1;
    }
    throw new Error('a literal without its end');
}

/** Every `tr!("…")` of a file: where its literal starts and ends, and its text. */
function calls(code) {
    const found = [];
    const start = /(^|[^A-Za-z0-9_])tr!\(\s*"/g;
    for (let match = start.exec(code); match; match = start.exec(code)) {
        // A line comment (a doc's example) is not a call.
        const lineStart = code.lastIndexOf('\n', match.index) + 1;
        if (/^\s*\/\//.test(code.slice(lineStart, match.index + 1))) continue;
        const quote = match.index + match[0].length - 1;
        const { end, value } = literal(code, quote);
        found.push({ quote, end, value });
        start.lastIndex = end;
    }
    return found;
}

// ─── Keys ───────────────────────────────────────────────────────────────────────────────────────

function words(english) {
    return english
        .replace(/\{(\w+)\}/g, ' $1 ')
        .normalize('NFD')
        .replace(/[̀-ͯ]/g, '')
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, ' ')
        .trim()
        .split(' ')
        .filter((word) => word && !SKIP.has(word));
}

/** A new key in `area` for a text, from its English: short, free in that area, never a Rust keyword. */
function newKey(area, english, taken) {
    const all = words(english);
    const fits = (key) => KEY.test(key) && !KEYWORDS.has(key) && !taken.has(key);
    let count = Math.min(all.length, 3);
    for (;;) {
        let key = all.slice(0, Math.max(count, 1)).join('_') || 'text';
        if (/^[0-9]/.test(key)) key = `n_${key}`;
        while (key.length > 48 && key.includes('_')) key = key.slice(0, key.lastIndexOf('_'));
        if (KEYWORDS.has(key)) key = `${key}_text`;
        if (fits(key)) return key;
        if (count < all.length && count < 8) {
            count += 1;
            continue;
        }
        for (let n = 2; ; n += 1) if (fits(`${key}_${n}`)) return `${key}_${n}`;
    }
}

// ─── The move ───────────────────────────────────────────────────────────────────────────────────

const files = rustFiles();
const left = [];
const unknown = [];
const rewritten = new Map();
let moved = 0;

for (const file of files) {
    const code = readFileSync(file, 'utf8');
    const found = calls(code);
    if (!found.length) continue;
    if (CHECK) {
        for (const call of found) left.push(`${path.relative(ROOT, file)}: ${call.value}`);
        continue;
    }
    let out = '';
    let from = 0;
    for (const call of found) {
        let full = keyOf.get(call.value);
        if (!full) {
            const old = oldLine.get(call.value);
            if (!old) {
                unknown.push(`${path.relative(ROOT, file)}: ${call.value}`);
                continue;
            }
            const area = old.area ?? 'misc';
            if (!ru.has(area)) ru.set(area, {});
            if (!en.has(area)) en.set(area, {});
            const key = newKey(area, old.english, new Set(Object.keys(ru.get(area))));
            ru.get(area)[key] = call.value;
            en.get(area)[key] = old.english;
            full = `${area}.${key}`;
            keyOf.set(call.value, full);
        }
        out += code.slice(from, call.quote) + full.replace('.', '::');
        from = call.end;
        moved += 1;
    }
    out += code.slice(from);
    if (out !== code) rewritten.set(file, out);
}

if (CHECK) {
    if (left.length) {
        console.error(`${left.length} tr!("…") left the old way; run: node scripts/i18n/keys-from-texts.mjs\n${left.slice(0, 20).join('\n')}`);
        process.exit(1);
    }
    console.log('every tr! names its key');
    process.exit(0);
}

// The old lines: a text that got a key leaves its old line; the rest are the tables' words.
const tables = en.get(TABLES);
for (const [area, texts] of en) {
    for (const source of Object.keys(texts)) {
        if (KEY.test(source) && area !== TABLES) continue;
        if (area === TABLES) {
            if (keyOf.has(source)) delete texts[source];
            continue;
        }
        if (!keyOf.has(source) && !(source in tables)) tables[source] = texts[source];
        delete texts[source];
    }
}

for (const [file, code] of rewritten) writeFileSync(file, code);
mkdirSync(RU, { recursive: true });
const write = (dir, area, texts) => writeFileSync(path.join(dir, `${area}.json`), `${JSON.stringify(texts, null, 2)}\n`);
for (const [area, texts] of ru) write(RU, area, texts);
for (const [area, texts] of en) write(EN, area, texts);

console.log(`${moved} calls in ${rewritten.size} files name their keys; ${Object.keys(tables).length} lines of the tables keep their Russian`);
if (unknown.length) {
    console.error(`${unknown.length} calls have no English line, left as they are:\n${unknown.join('\n')}`);
    process.exit(1);
}
