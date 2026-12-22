#!/usr/bin/env node
// Drafts of the panel's and the gateway's words in a language by a model (docs/plans/panel-languages.md, stage 2).
//
// - The panel: every dictionary file panel/src/i18n/locales/en/<ns>.ts becomes locales/<code>/<ns>.ts, the same
//   TypeScript with the language's words, and locales/<code>/index.ts gathers them (PartialTranslation: a line left
//   out shows English).
// - The gateway: every area gateway/locales/en/<area>.json becomes gateway/locales/<code>/<area>.json, in parts of
//   PART keys.
// - One glossary per language first, scripts/i18n/glossary/<code>.json: the product's words, so every file says
//   «hub» and «Turbo» the same way. A glossary there is kept; a term added to TERMS later is asked alone and added.
//
// Checks of a draft before it is written, each fault named back to the model (up to DRAFT_TRIES tries, 4):
//   the module runs (TypeScript transpiled, its helpers the panel's), the same keys as English and none new, every
//   line of the same kind (a function of the same parameters), every {name} of a line and every value a function
//   shows kept, no Cyrillic letters left (Ukrainian: no line the same as the Russian with ы, э, ъ or ё), JSON with the same keys and
//   {names}. What still fails is left out and named; English shows in its place. After the files, TypeScript over the
//   panel: a file it refuses is mended the same way, else removed. The private-terms check runs over the drafts.
//
// A file whose first line is `// checked` (a person read it) is never drafted again; nor a gateway area listed in
// gateway/locales/<code>/checked. `--missing`: only the keys a language lacks or that fail the checks go to the model;
// every other line of a file stays as it was, and a key English no longer has goes.
//
//   DRAFT_API=anthropic DRAFT_BASE_URL=https://api.z.ai/api/anthropic DRAFT_MODEL=glm-5.4 DRAFT_API_KEY=… \
//     node scripts/i18n/draft-panel.mjs de es [--panel | --gateway] [--missing] [--files=common,chat] [--check]
//
// Without DRAFT_API_KEY the key comes from ~/.config/duowave/glm-key (one line, the file only its owner reads), and
// GLM at Z.ai is the model: then `node scripts/i18n/draft-panel.mjs de es --gateway --missing` is enough.
//
//   --check     drafts nothing: checks the drafts there are and names the faults
//   --packs=talk,sense   the language packs of these kinds too, gateway/locales/<kind>/<code>.json from en.json: only
//               the lines (strings, not lists) a pack lacks or whose {names} differ, each put in its place after the
//               line English has before it, so the rest of the file keeps its own form. A line is one English and
//               Russian both have: a table keyed by a language's own letters or words (`fold`) is never drafted
//   --terms=desk   lines whose English uses the term must say the glossary's word (after a glossary word changed)
//   DRAFT_PARALLEL   requests at once over all languages (6)
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

import { ask } from './model.mjs';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const PANEL = path.join(ROOT, 'panel', 'src', 'i18n', 'locales');
const GATEWAY = path.join(ROOT, 'gateway', 'locales');
const GLOSSARIES = path.join(ROOT, 'scripts', 'i18n', 'glossary');
const ts = createRequire(path.join(ROOT, 'panel', 'package.json'))('typescript');

const TRIES = Math.max(1, Number(process.env.DRAFT_TRIES ?? 4));
const PARALLEL = Math.max(1, Number(process.env.DRAFT_PARALLEL ?? 6));
const PART = 90;
process.env.DRAFT_MAX_TOKENS ??= '64000';

/** How the panel speaks to a person in each language: as the Russian «вы», the polite form consumer software uses. */
const LANGUAGES = {
    de: { name: 'German', style: 'address the person as «Sie»; quotes „…“' },
    es: { name: 'Spanish', style: 'address the person as «tú», neutral Latin American and Spain Spanish' },
    fr: { name: 'French', style: 'address the person as «vous»; quotes « … »' },
    pt: { name: 'Portuguese', style: 'Brazilian Portuguese, address the person as «você»' },
    uk: { name: 'Ukrainian', style: 'address the person as «ви»; Ukrainian words, never Russian ones' },
    tr: { name: 'Turkish', style: 'address the person with the polite «siz» forms' },
    id: { name: 'Indonesian', style: 'address the person as «Anda»' },
    tl: { name: 'Tagalog (Filipino)', style: 'Filipino as phone apps write it: Tagalog, with the English word where Filipinos use it' },
    vi: { name: 'Vietnamese', style: 'address the person as «bạn»' },
    hi: { name: 'Hindi', style: 'address the person as «आप»; everyday Hindi, with the English word where people use it' },
    bn: { name: 'Bengali', style: 'address the person as «আপনি»' },
    ur: { name: 'Urdu', style: 'address the person as «آپ»; Urdu script' },
};

/** The product's words a glossary fixes, with what they mean here (as the English panel uses them). */
const TERMS = {
    DuoWave: 'the product\'s name, never translated',
    Deevi: 'the assistant\'s name (Russian «ДиВи», brand/DIVI.md): «Deevi» in Latin letters in every language, Hindi, Bengali and Urdu included; Ukrainian «ДіВі»; never «DiVi» or «Divi»; never declined',
    MagicPlace: 'the app store\'s name, never translated',
    Turbo: 'a computer that does the home\'s heavy work; a name, keep «Turbo»',
    hub: 'the one device that runs the home and that the others connect to (Russian «хаб»)',
    panel: 'this app itself, the control panel of the home in a browser or a window: «the panel will remember this device» (Russian «пульт»); never a button',
    speaker: 'a smart speaker (Russian «колонка»)',
    desk: 'the start screen with widgets, like a phone\'s home screen (Russian «стол»); not a piece of furniture',
    desktop: 'the computer\'s own desktop, the wallpaper under every window where the system shows its own widgets, as macOS and Windows call it (Russian «рабочий стол»); not the desk',
    widget: 'a small card on the desk',
    app: 'an app from the store',
    home: 'the household with its devices, «the home»',
    helper: 'a computer that helps the home',
    agent: 'an AI agent that does work for a person',
    work: 'a task an agent does, «a work» (Russian «работа»)',
    project: 'a project with its files and chats',
    chat: 'a conversation with the assistant',
    model: 'an AI model',
    voice: 'a synthetic voice',
    'wake word': 'the word that wakes the assistant',
    dictation: 'speech typed as text',
    island: 'the small floating strip at the top of the screen (Russian «островок»)',
    settings: 'the settings screen',
    'sign in': 'to sign in',
    key: 'an API key',
    connection: 'a service connected to DuoWave (Russian «связь»)',
    skill: 'something the assistant can do',
    memory: 'what the assistant remembers',
};

// ─── Arguments ──────────────────────────────────────────────────────────────────────────────────

const args = process.argv.slice(2);
const flag = (name) => args.includes(`--${name}`);
const option = (name) => args.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
const codes = args.filter((arg) => !arg.startsWith('--'));
const onlyFiles = option('files')?.split(',');
const doPanel = !flag('gateway');
const doGateway = !flag('panel');
const missing = flag('missing');
const checkOnly = flag('check');
const packKinds = (option('packs') ?? '').split(',').filter(Boolean);
/**
 * `--terms=desk`: a line whose English uses one of these product words must say the glossary's word for it, else it is
 * a fault, drafted again with `--missing`: for a glossary word changed after the drafts (20.12: «desk» became «Desk» in
 * French, Bengali and Tagalog, where it had the desktop's word). A longer glossary word that holds it («Desktop» holds
 * «Desk») does not count.
 */
const termsToHold = option('terms')?.split(',').filter(Boolean) ?? [];
const unknown = codes.filter((code) => !LANGUAGES[code]);
if (!codes.length || unknown.length) {
    console.error(`usage: node scripts/i18n/draft-panel.mjs <code>… [--panel|--gateway] [--missing] [--files=a,b] [--packs=talk] [--check]
languages: ${Object.keys(LANGUAGES).join(' ')}${unknown.length ? `\nnot known: ${unknown.join(' ')}` : ''}`);
    process.exit(2);
}
if (!checkOnly && process.env.DRAFT_API !== 'hand' && (!process.env.DRAFT_API_KEY || !process.env.DRAFT_MODEL)) {
    console.error('DRAFT_API_KEY and DRAFT_MODEL are needed (and DRAFT_API, DRAFT_BASE_URL for another endpoint)');
    process.exit(2);
}

// ─── A pool of requests over every language ─────────────────────────────────────────────────────

let running = 0;
const waiting = [];
async function slot(work) {
    if (running >= PARALLEL) await new Promise((resolve) => waiting.push(resolve));
    running++;
    try {
        return await work();
    } finally {
        running--;
        waiting.shift()?.();
    }
}

const log = (code, what) => console.log(`${new Date().toISOString().slice(11, 19)} ${code} ${what}`);

// ─── The glossary ───────────────────────────────────────────────────────────────────────────────

async function glossary(code) {
    const file = path.join(GLOSSARIES, `${code}.json`);
    const kept = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : null;
    // A kept glossary stays as it is; only the terms it lacks are asked, beside the words it has, in the same voice.
    const wanted = kept ? Object.fromEntries(Object.entries(TERMS).filter(([term]) => !(term in kept))) : TERMS;
    if (kept && Object.keys(wanted).length === 0) return kept;
    if (checkOnly) return kept ?? {};
    const { name, style } = LANGUAGES[code];
    const already = kept ? `\n\nThe words already chosen for the other terms, to stay consistent with:\n${JSON.stringify(kept, null, 2)}` : '';
    const reply = await slot(() =>
        ask([
            {
                role: 'user',
                content: `DuoWave is a home voice assistant and an app to run the home. For each term below, what it means is said beside it: give the ${name} word DuoWave's interface should use for it, the one a ${name} phone app would show (${style}). A name stays as it is. Answer with a JSON object alone: the same keys, the ${name} words as values.

${JSON.stringify(wanted, null, 2)}${already}`,
            },
        ], { think: true }),
    );
    const answer = jsonOf(reply);
    if (!answer || typeof answer !== 'object') throw new Error(`${code}: the glossary is not JSON`);
    const added = Object.fromEntries(Object.keys(wanted).filter((term) => typeof answer[term] === 'string').map((term) => [term, answer[term]]));
    const words = { ...(kept ?? {}), ...added };
    mkdirSync(GLOSSARIES, { recursive: true });
    writeFileSync(file, `${JSON.stringify(words, null, 2)}\n`);
    log(code, `glossary: ${Object.keys(words).length} words${kept ? `, ${Object.keys(added).length} new` : ''}`);
    return words;
}

function jsonOf(reply) {
    const fenced = reply.match(/```(?:json)?\s*([\s\S]*?)```/);
    const text = (fenced ? fenced[1] : reply).trim();
    const start = text.indexOf('{');
    const end = text.lastIndexOf('}');
    try {
        return JSON.parse(text.slice(start, end + 1));
    } catch {
        return null;
    }
}

function brief(code, words) {
    const { name, style } = LANGUAGES[code];
    const categories = new Intl.PluralRules(code).resolvedOptions().pluralCategories;
    return `Language: ${name} (BCP 47 "${code}"). Style: ${style}. Plain everyday words, as short as the English; the
words a phone app in ${name} uses for the same thing; quotation marks as ${name} writes them. Plural forms of
${name}: ${categories.join(', ')}.
The product's words, the same in every file (what each means in brackets: «desk» is DuoWave's own start screen,
«desktop» the computer's):
${Object.entries(words)
    .map(([term, word]) => `  ${term} → ${word}${TERMS[term] ? ` (${TERMS[term]})` : ''}`)
    .join('\n')}`;
}

// ─── Checks: the module run and compared with English ───────────────────────────────────────────

const CYRILLIC = /[Ѐ-ӿ]/;
const NAMES = /\{(\w+)\}/g;
const namesOf = (text) => [...new Set([...String(text).matchAll(NAMES)].map((found) => found[1]))].sort().join(',');

/** The panel's helpers for a module under check, in the language under check. */
const helpers = { code: 'en' };
globalThis.__draft_i18n = {
    plural(count, forms) {
        const category = new Intl.PluralRules(helpers.code).select(count);
        return forms[category] ?? forms.other ?? forms.many ?? forms.one ?? '';
    },
    fmt: (text, params = {}) => String(text).replace(/\{(\w+)\}/g, (all, name) => (name in params ? String(params[name]) : all)),
    formatList: (items) => new Intl.ListFormat(helpers.code).format(items),
    formatNumber: (value) => new Intl.NumberFormat(helpers.code).format(value),
    formatDate: (value) => new Intl.DateTimeFormat(helpers.code).format(new Date(value)),
    locale: () => helpers.code,
    pick: (variants) => variants?.[helpers.code] ?? variants?.en,
};

/** A dictionary file run: its default export, its helpers the ones above. A file that does not run — its error. */
async function run(source) {
    let js = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 } }).outputText;
    js = js.replace(/^import\s*\{([^}]*)\}\s*from\s*['"][./]*format(\.ts)?['"];?$/gm, (all, names) =>
        names
            .split(',')
            .map((name) => name.trim())
            .filter(Boolean)
            .map((name) => `const ${name} = (...args) => globalThis.__draft_i18n.${name}(...args);`)
            .join('\n'),
    );
    if (/^import\s/m.test(js)) throw new Error('it imports something besides the panel\'s helpers');
    const module = await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
    return module.default;
}

/** The parameters' types of every function of a dictionary file, by its path: `a.b` → ['number', 'string']. */
function parameters(source) {
    const file = ts.createSourceFile('x.ts', source, ts.ScriptTarget.ES2022, true);
    const out = new Map();
    const walk = (node, at) => {
        if (ts.isObjectLiteralExpression(node)) {
            for (const property of node.properties) {
                const name = property.name && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null;
                if (!name) continue;
                const here = at ? `${at}.${name}` : name;
                const value = ts.isPropertyAssignment(property) ? property.initializer : property;
                if (ts.isArrowFunction(value) || ts.isFunctionExpression(value) || ts.isMethodDeclaration(value)) {
                    out.set(here, value.parameters.map((parameter) => (parameter.type ? parameter.type.getText(file) : 'unknown')));
                } else if (value) walk(value, here);
            }
            return;
        }
        ts.forEachChild(node, (child) => walk(child, at));
    };
    walk(file, '');
    return out;
}

/** Values to call a function with, by its parameters' types; a type it cannot make — none. */
function samples(types) {
    const one = (type, index) => {
        const t = type.replace(/\s*\|\s*(undefined|null)\b/g, '').trim();
        if (t === 'number') return [1, 2, 5, 21];
        if (t === 'string') return [`Zq${'abcdefgh'[index]}x`];
        if (t === 'boolean') return [true, false];
        if (t === 'string[]') return [[`Zq${'abcdefgh'[index]}1`, `Zq${'abcdefgh'[index]}2`]];
        const literal = t.match(/^'([^']*)'/);
        if (literal) return [literal[1]];
        return null;
    };
    const lists = types.map(one);
    if (lists.some((list) => list === null)) return [];
    // Every parameter's first value, then each number parameter through its values.
    const base = lists.map((list) => list[0]);
    const out = [base];
    lists.forEach((list, index) => list.slice(1).forEach((value) => out.push(base.map((item, at) => (at === index ? value : item)))));
    return out;
}

const tokensOf = (value) => [...String(value).matchAll(/Zq[a-h][x12]/g)].map((found) => found[0]);
const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);

/** The faults of a draft against English (and Russian, for Ukrainian), by key path. */
function compare(code, english, draft, russian, params, at = '', faults = []) {
    const name = (key) => (at ? `${at}.${key}` : key);
    if (!isObject(draft)) {
        faults.push({ path: at, why: 'not an object of words' });
        return faults;
    }
    for (const key of Object.keys(draft)) if (!(key in english)) faults.push({ path: name(key), why: 'no such key in English' });
    for (const [key, base] of Object.entries(english)) {
        const here = name(key);
        if (!(key in draft)) {
            faults.push({ path: here, why: 'missing', missing: true });
            continue;
        }
        const value = draft[key];
        const ru = russian?.[key];
        if (isObject(base)) {
            if (!isObject(value)) faults.push({ path: here, why: 'English has a group of words here' });
            else compare(code, base, value, isObject(ru) ? ru : null, params, here, faults);
            continue;
        }
        if (typeof base === 'string') {
            if (typeof value !== 'string') faults.push({ path: here, why: 'English has a string here' });
            else faults.push(...textFaults(code, here, base, value, typeof ru === 'string' ? ru : null));
            continue;
        }
        if (Array.isArray(base)) {
            if (!Array.isArray(value) || value.length !== base.length) faults.push({ path: here, why: `English has a list of ${base.length} here` });
            else base.forEach((item, index) => faults.push(...textFaults(code, `${here}[${index}]`, String(item), String(value[index]), null)));
            continue;
        }
        if (typeof base === 'function') {
            if (typeof value !== 'function') {
                faults.push({ path: here, why: 'English has a function here' });
                continue;
            }
            if (value.length !== base.length) {
                faults.push({ path: here, why: `the function takes ${value.length} parameters, English ${base.length}` });
                continue;
            }
            for (const sample of samples(params.get(here) ?? [])) {
                let wanted;
                try {
                    helpers.code = 'en';
                    wanted = base(...sample);
                } catch {
                    continue;
                }
                let got;
                try {
                    helpers.code = code;
                    got = value(...sample);
                } catch (error) {
                    faults.push({ path: here, why: `it throws with ${JSON.stringify(sample)}: ${error.message}` });
                    break;
                }
                if (typeof wanted === 'string') {
                    if (typeof got !== 'string') {
                        faults.push({ path: here, why: `it gives ${typeof got}, not a string` });
                        break;
                    }
                    const lost = tokensOf(wanted).filter((token) => !got.includes(token));
                    if (lost.length) {
                        faults.push({ path: here, why: `called with ${JSON.stringify(sample)} it leaves out what it was given: «${got}»` });
                        break;
                    }
                    if (code !== 'uk' && CYRILLIC.test(got)) {
                        faults.push({ path: here, why: `Cyrillic letters left: «${got}»` });
                        break;
                    }
                    if (/undefined|NaN|\[object/.test(got) && !/undefined|NaN|\[object/.test(wanted)) {
                        faults.push({ path: here, why: `it shows «${got}»` });
                        break;
                    }
                    const term = termFaults(code, here, wanted, got);
                    if (term.length) {
                        faults.push(term[0]);
                        break;
                    }
                }
            }
        }
    }
    return faults;
}

const glossaryNow = new Map();
function glossaryWords(code) {
    if (!glossaryNow.has(code)) {
        const file = path.join(GLOSSARIES, `${code}.json`);
        glossaryNow.set(code, existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {});
    }
    return glossaryNow.get(code);
}

/** `--terms`: the glossary's word for each named term, where the English line uses the term. */
function termFaults(code, here, english, text) {
    const out = [];
    const words = glossaryWords(code);
    for (const term of termsToHold) {
        const word = words[term];
        if (typeof word !== 'string' || !new RegExp(`\\b${term}s?\\b`, 'i').test(english)) continue;
        const own = word.toLowerCase();
        let rest = text.toLowerCase();
        for (const other of Object.values(words)) if (typeof other === 'string' && other.toLowerCase() !== own && other.toLowerCase().includes(own)) rest = rest.split(other.toLowerCase()).join(' ');
        if (!rest.includes(own)) out.push({ path: here, why: `«${term}» is «${word}» in this language` });
    }
    return out;
}

function textFaults(code, here, english, text, russian) {
    const out = [...termFaults(code, here, english, text)];
    if (english.trim() && !text.trim()) out.push({ path: here, why: 'empty' });
    if (namesOf(english) !== namesOf(text)) out.push({ path: here, why: `{names} differ: English {${namesOf(english)}}, here {${namesOf(text)}}` });
    if (code !== 'uk' && CYRILLIC.test(text)) out.push({ path: here, why: `Cyrillic letters left: «${text}»` });
    // «Модель колонки» is Ukrainian too: only a line with a letter Ukrainian lacks is Russian left over.
    if (code === 'uk' && russian && russian.length > 12 && text === russian && /[ыэъё]/i.test(text)) out.push({ path: here, why: 'the same as the Russian: Ukrainian words, please' });
    return out;
}

// ─── The panel ──────────────────────────────────────────────────────────────────────────────────

const read = (file) => readFileSync(file, 'utf8');
const panelFiles = () =>
    readdirSync(path.join(PANEL, 'en'))
        .filter((name) => name.endsWith('.ts') && name !== 'index.ts')
        .map((name) => name.slice(0, -3))
        .filter((ns) => !onlyFiles || onlyFiles.includes(ns))
        .sort();

/** A draft's source as the language's file: its first line says it is a draft; a Translation type becomes partial. */
function asFile(code, ns, source) {
    let body = source.replace(/^\s*\/\/[^\n]*\n/, '');
    body = body.replace(/import type \{ Translation \} from '\.\.\/\.\.\/types';/, "import type { PartialTranslation } from '../../types';");
    body = body.replace(/: Translation<typeof ru>/g, ': PartialTranslation<typeof ru>');
    // The file's own name for its words, unless the file has a helper of that name (dictation's `words(n)`).
    const name = /\b(?:const|let|function)\s+words\b/.test(body) ? 'lines' : 'words';
    body = body.replace(/\bconst en\b/g, `const ${name}`).replace(/export default en;/, `export default ${name};`);
    return `// ${LANGUAGES[code].name}: a draft by scripts/i18n/draft-panel.mjs from en/${ns}.ts (a person who checked it writes «// checked» here).\n${body.trimStart()}`;
}

function sourceOf(reply) {
    const fenced = [...reply.matchAll(/```(?:ts|typescript)?\s*\n([\s\S]*?)```/g)].map((found) => found[1]);
    return (fenced.sort((a, b) => b.length - a.length)[0] ?? reply).trim() + '\n';
}

/** The object of words a dictionary file exports by default (`export default en;` naming a `const`), or null. */
function rootObject(file) {
    let name = null;
    let inline = null;
    for (const statement of file.statements) {
        if (ts.isExportAssignment(statement)) {
            if (ts.isIdentifier(statement.expression)) name = statement.expression.text;
            else if (ts.isObjectLiteralExpression(statement.expression)) inline = statement.expression;
        }
    }
    if (inline) return inline;
    for (const statement of file.statements) {
        if (!ts.isVariableStatement(statement)) continue;
        for (const declaration of statement.declarationList.declarations) {
            let value = declaration.initializer;
            while (value && (ts.isAsExpression(value) || ts.isSatisfiesExpression?.(value) || ts.isParenthesizedExpression(value))) value = value.expression;
            if (ts.isIdentifier(declaration.name) && declaration.name.text === name && value && ts.isObjectLiteralExpression(value)) return value;
        }
    }
    return null;
}

const keyOf = (property) => (property.name && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) ? property.name.text : null);

/** The properties of the object of words by key path, each with its object and its group's path (a key may hold a dot
 * itself, `'station.switched'`): `a.b` → { property, object, parent }. */
/** The object of words a property holds, a cast one too (`settingWords: { … } as Record<…>`), or null. */
function groupOf(property) {
    let value = property && ts.isPropertyAssignment(property) ? property.initializer : null;
    while (value && (ts.isAsExpression(value) || ts.isSatisfiesExpression(value) || ts.isParenthesizedExpression(value))) value = value.expression;
    return value && ts.isObjectLiteralExpression(value) ? value : null;
}

function propertiesOf(file) {
    const out = new Map();
    const walk = (object, at) => {
        for (const property of object.properties) {
            const name = keyOf(property);
            if (!name) continue;
            const here = at ? `${at}.${name}` : name;
            out.set(here, { property, object, parent: at });
            const group = groupOf(property);
            if (group) walk(group, here);
        }
    };
    const root = rootObject(file);
    if (root) walk(root, '');
    return { out, root };
}

/** The end of a property with its comma, if it has one. */
const endOf = (source, property) => (source[property.end] === ',' ? property.end + 1 : property.end);

/** A draft with the keys at `paths` taken out (their English shows). */
function without(source, paths) {
    const file = ts.createSourceFile('x.ts', source, ts.ScriptTarget.ES2022, true);
    const { out } = propertiesOf(file);
    const cuts = [...paths].filter((at) => out.has(at)).map((at) => [out.get(at).property.getFullStart(), endOf(source, out.get(at).property)]);
    let result = source;
    for (const [start, end] of cuts.sort((a, b) => b[0] - a[0])) result = result.slice(0, start) + result.slice(end);
    return result;
}

/** The English file with only the keys at `paths` and the groups that hold them: the lines a language lacks. */
function only(source, paths) {
    const file = ts.createSourceFile('x.ts', source, ts.ScriptTarget.ES2022, true);
    const { out } = propertiesOf(file);
    const wanted = (at) => paths.has(at) || [...paths].some((path) => path.startsWith(`${at}.`));
    const cuts = [];
    for (const [at, { property, parent }] of out) {
        // Only a property whose group is kept whole-ish is looked at: inside a cut group nothing is.
        if (parent && (!wanted(parent) || paths.has(parent))) continue;
        if (!wanted(at)) cuts.push([property.getFullStart(), endOf(source, property)]);
    }
    let result = source;
    for (const [start, end] of cuts.sort((a, b) => b[0] - a[0])) result = result.slice(0, start) + result.slice(end);
    return result;
}

/** The names a file takes from the panel's helpers (`import { plural } from '../../format'`). */
const helpersOf = (source) => new Set((source.match(/^import\s*\{([^}]*)\}\s*from\s*'\.\.\/\.\.\/format';$/m)?.[1] ?? '').split(',').map((name) => name.trim()).filter(Boolean));

/**
 * The language's file with the lines of `draft` at `paths` put in, each after the line English has before it (or first
 * in its group), and the helpers they call imported. Everything else of the file stays as it was.
 */
function insertInto(source, draft, paths, english) {
    const file = ts.createSourceFile('x.ts', source, ts.ScriptTarget.ES2022, true);
    const draftFile = ts.createSourceFile('d.ts', draft, ts.ScriptTarget.ES2022, true);
    const here = propertiesOf(file);
    const from = propertiesOf(draftFile).out;
    const order = propertiesOf(ts.createSourceFile('e.ts', english, ts.ScriptTarget.ES2022, true)).out;
    const inserts = new Map();
    for (const at of [...order.keys()].filter((key) => paths.has(key) && from.has(key))) {
        const parent = order.get(at).parent;
        const object = parent ? groupOf(here.out.get(parent)?.property) : here.root;
        if (!object || !ts.isObjectLiteralExpression(object)) continue;
        // The English siblings before this key, the nearest the file has.
        const siblings = [...order.keys()].filter((key) => order.get(key).parent === parent);
        const before = siblings.slice(0, siblings.indexOf(at)).reverse().find((key) => here.out.has(key) && here.out.get(key).object === object);
        const anchor = before ? here.out.get(before).property : null;
        const position = anchor ? endOf(source, anchor) : object.getStart(file) + 1;
        const lineStart = source.lastIndexOf('\n', (anchor ?? object.properties[0] ?? object).getStart(file)) + 1;
        const indent = anchor || object.properties[0] ? source.slice(lineStart).match(/^\s*/)[0] : `${source.slice(lineStart).match(/^\s*/)[0]}    `;
        const comma = anchor && source[anchor.end] !== ',' ? ',' : '';
        const text = from.get(at).property.getText(draftFile);
        // The English line's own comment (they are English in every language) goes in above it.
        const said = (ts.getLeadingCommentRanges(english, order.get(at).property.getFullStart()) ?? []).map((range) => `\n${indent}${english.slice(range.pos, range.end)}`).join('');
        inserts.set(position, `${inserts.get(position) ?? comma}${said}\n${indent}${text},`);
    }
    let result = source;
    for (const [position, text] of [...inserts].sort((a, b) => b[0] - a[0])) result = result.slice(0, position) + text + result.slice(position);
    const lacking = [...helpersOf(draft)].filter((name) => !helpersOf(result).has(name) && new RegExp(`\\b${name}\\(`).test(result));
    if (lacking.length) {
        const all = [...new Set([...helpersOf(result), ...lacking])].sort();
        const line = `import { ${all.join(', ')} } from '../../format';`;
        result = helpersOf(result).size ? result.replace(/^import\s*\{[^}]*\}\s*from\s*'\.\.\/\.\.\/format';$/m, line) : result.replace(/^(import type \{ PartialTranslation \}[^\n]*\n)/m, `${line}\n$1`);
    }
    return result;
}

async function checkPanel(code, ns, source, english = read(path.join(PANEL, 'en', `${ns}.ts`))) {
    const russian = read(path.join(PANEL, 'ru', `${ns}.ts`));
    let draft;
    try {
        draft = await run(source);
    } catch (error) {
        return [{ path: '', why: `the file does not run: ${error.message}` }];
    }
    return compare(code, await run(english), draft, await run(russian), parameters(english));
}

async function draftPanel(code, ns, words) {
    const target = path.join(PANEL, code, `${ns}.ts`);
    if (existsSync(target) && read(target).startsWith('// checked')) return log(code, `panel ${ns}: checked by a person, kept`);
    if (missing && existsSync(target)) {
        const faults = await checkPanel(code, ns, read(target));
        if (!faults.length) return;
        // A file that runs keeps its lines: the ones English no longer has or that no longer fit go, the gaps are drafted.
        if (!faults.some((fault) => fault.path === '')) return draftGaps(code, ns, words, target, faults);
    }
    const english = read(path.join(PANEL, 'en', `${ns}.ts`));
    const russian = read(path.join(PANEL, 'ru', `${ns}.ts`));
    const messages = [
        {
            role: 'user',
            content: `Translate a dictionary file of DuoWave's app (a home voice assistant and the app to run the home) from English.
${brief(code, words)}

Keep the TypeScript exactly as it is: the imports, the keys, the types, every parameter, every \${…} expression, every
call of plural(), formatList() and the other helpers, every {name} in a string, the layout, the comments in English.
Change only the human words inside the strings and template strings, and the words small helper functions choose
(like a function that picks «file» or «files»: write it for ${LANGUAGES[code].name}'s grammar, same parameters). plural()
takes the forms ${LANGUAGES[code].name} has. A key you cannot translate well: leave it out rather than guess. Answer with
the whole file in one \`\`\`ts block.

The English file, the one to translate:
\`\`\`ts
${english}\`\`\`

The Russian original, for the meaning where the English is unclear:
\`\`\`ts
${russian}\`\`\``,
        },
    ];
    let source = null;
    let faults = [];
    for (let attempt = 1; attempt <= TRIES; attempt++) {
        const reply = await slot(() => ask(messages));
        source = sourceOf(reply);
        faults = (await checkPanel(code, ns, source)).filter((fault) => !fault.missing);
        if (!faults.length) break;
        if (faults.some((fault) => fault.path === '') && attempt === TRIES) break;
        log(code, `panel ${ns}: try ${attempt}, ${faults.length} faults`);
        messages.push({ role: 'assistant', content: reply });
        messages.push({
            role: 'user',
            content: `These lines are not right yet:\n${faults.map((fault) => `- ${fault.path || 'the file'}: ${fault.why}`).join('\n')}\nSend the whole file again, corrected, in one \`\`\`ts block.`,
        });
    }
    if (faults.some((fault) => fault.path === '')) {
        log(code, `panel ${ns}: LEFT OUT, ${faults[0].why}`);
        return;
    }
    if (faults.length) {
        source = without(source, new Set(faults.map((fault) => fault.path)));
        const still = (await checkPanel(code, ns, source)).filter((fault) => !fault.missing);
        if (still.length) {
            log(code, `panel ${ns}: LEFT OUT, ${still.length} faults remain after cutting`);
            return;
        }
        log(code, `panel ${ns}: left out ${faults.map((fault) => fault.path).join(', ')}`);
    }
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, asFile(code, ns, source));
    log(code, `panel ${ns}: written`);
}

/** `--missing` on a file there is: only its gaps go to the model, every other line stays as it was. */
async function draftGaps(code, ns, words, target, faults) {
    let current = read(target);
    // A list's item (`voice.put[0]`) goes out with its list: a list is drafted whole.
    const stale = [...new Set(faults.filter((fault) => !fault.missing).map((fault) => fault.path.replace(/\[\d+\]$/, '')))];
    if (stale.length) {
        current = without(current, new Set(stale));
        log(code, `panel ${ns}: took out ${stale.join(', ')}`);
    }
    const left = await checkPanel(code, ns, current);
    const worst = left.find((fault) => !fault.missing);
    if (worst) return log(code, `panel ${ns}: LEFT AS IT WAS, ${worst.path ? `${worst.path}: ` : ''}${worst.why}`);
    // With `--terms` only the lines taken out are drafted again: a line the file lacks for another reason waits.
    const redo = (at) => stale.some((cut) => at === cut || at.startsWith(`${cut}.`) || at.startsWith(`${cut}[`));
    const gaps = new Set(left.map((fault) => fault.path).filter((at) => !termsToHold.length || redo(at)));
    if (!gaps.size) return termsToHold.length ? undefined : writeFileSync(target, current);
    const english = only(read(path.join(PANEL, 'en', `${ns}.ts`)), gaps);
    const russian = read(path.join(PANEL, 'ru', `${ns}.ts`));
    const messages = [
        {
            role: 'user',
            content: `Translate the new lines of a dictionary file of DuoWave's app (a home voice assistant and the app to run the home) from English.
${brief(code, words)}

The rest of the file is translated already (below, for its words and its tone): translate only the English lines given,
the same way. Keep the TypeScript exactly as it is: the keys, the types, every parameter, every \${…} expression, every
call of plural(), formatList() and the other helpers, every {name} in a string. Change only the human words. plural()
takes the forms ${LANGUAGES[code].name} has. A key you cannot translate well: leave it out rather than guess. Answer with
the English lines translated, the whole of the English below, in one \`\`\`ts block.

The English lines to translate:
\`\`\`ts
${english}\`\`\`

The file in ${LANGUAGES[code].name} as it is:
\`\`\`ts
${current}\`\`\`

The Russian original, for the meaning where the English is unclear:
\`\`\`ts
${russian}\`\`\``,
        },
    ];
    let source = null;
    let wrong = [];
    for (let attempt = 1; attempt <= TRIES; attempt++) {
        const reply = await slot(() => ask(messages));
        source = sourceOf(reply);
        wrong = (await checkPanel(code, ns, source, english)).filter((fault) => !fault.missing);
        if (!wrong.length) break;
        log(code, `panel ${ns}: try ${attempt}, ${wrong.length} faults`);
        messages.push({ role: 'assistant', content: reply });
        messages.push({
            role: 'user',
            content: `These lines are not right yet:\n${wrong.map((fault) => `- ${fault.path || 'the file'}: ${fault.why}`).join('\n')}\nSend the English lines translated again, corrected, in one \`\`\`ts block.`,
        });
    }
    if (wrong.some((fault) => fault.path === '')) {
        writeFileSync(target, current);
        return log(code, `panel ${ns}: gaps LEFT OUT, ${wrong[0].why}`);
    }
    if (wrong.length) source = without(source, new Set(wrong.map((fault) => fault.path)));
    const drafted = (await checkPanel(code, ns, source, english)).filter((fault) => !fault.missing).length ? new Set() : gaps;
    const lacking = new Set((await checkPanel(code, ns, source, english)).filter((fault) => fault.missing).map((fault) => fault.path));
    const merged = insertInto(current, source, new Set([...drafted].filter((at) => !lacking.has(at))), read(path.join(PANEL, 'en', `${ns}.ts`)));
    const after = await checkPanel(code, ns, merged);
    if (after.some((fault) => !fault.missing)) {
        writeFileSync(target, current);
        return log(code, `panel ${ns}: gaps LEFT OUT, the file with them: ${after.find((fault) => !fault.missing).why}`);
    }
    writeFileSync(target, merged);
    const still = after.map((fault) => fault.path).filter((at) => gaps.has(at));
    log(code, `panel ${ns}: ${gaps.size - still.length} of ${gaps.size} new lines${still.length ? `, left out ${still.join(', ')}` : ''}`);
}

/** locales/<code>/index.ts: the files there are, gathered as English gathers them. */
function writeIndex(code) {
    const files = readdirSync(path.join(PANEL, code))
        .filter((name) => name.endsWith('.ts') && name !== 'index.ts')
        .map((name) => name.slice(0, -3))
        .sort();
    const order = read(path.join(PANEL, 'en', 'index.ts'))
        .split('\n')
        .map((line) => line.match(/^import (\w+) from '\.\/(\w+)';$/)?.[2])
        .filter(Boolean);
    const present = order.filter((ns) => files.includes(ns));
    const body = `// ${LANGUAGES[code].name}: drafts by scripts/i18n/draft-panel.mjs, laid over English (docs/plans/panel-languages.md).

import type { Messages } from '../ru';
import type { PartialTranslation } from '../../types';
${present.map((ns) => `import ${ns} from './${ns}';`).join('\n')}

const words: PartialTranslation<Messages> = {
${present.map((ns) => `    ${ns},`).join('\n')}
};

export default words;
`;
    writeFileSync(path.join(PANEL, code, 'index.ts'), body);
}

/** TypeScript over the panel: the language files it refuses, with its words. */
function typeFaults(codes) {
    try {
        execFileSync(path.join(ROOT, 'panel', 'node_modules', '.bin', 'tsc'), ['--noEmit', '-p', '.'], { cwd: path.join(ROOT, 'panel'), encoding: 'utf8', stdio: 'pipe' });
        return new Map();
    } catch (error) {
        const out = new Map();
        for (const line of String(error.stdout).split('\n')) {
            const found = line.match(/^src\/i18n\/locales\/(\w+)\/(\w+)\.ts\((\d+),\d+\): (.*)$/);
            if (!found || !codes.includes(found[1])) continue;
            const key = `${found[1]}/${found[2]}`;
            out.set(key, [...(out.get(key) ?? []), `line ${found[3]}: ${found[4]}`]);
        }
        return out;
    }
}

async function mendTypes(code, ns, errors, words) {
    const target = path.join(PANEL, code, `${ns}.ts`);
    const english = read(path.join(PANEL, 'en', `${ns}.ts`));
    const messages = [
        {
            role: 'user',
            content: `This ${LANGUAGES[code].name} dictionary file of DuoWave's app, translated from the English one below, does not compile:
${errors.join('\n')}
${brief(code, words)}
Keep the TypeScript as in the English file; change only what the errors name. Send the whole file again in one \`\`\`ts block.

The file:
\`\`\`ts
${read(target)}\`\`\`

The English file:
\`\`\`ts
${english}\`\`\``,
        },
    ];
    const reply = await slot(() => ask(messages));
    const source = sourceOf(reply);
    const faults = (await checkPanel(code, ns, source)).filter((fault) => !fault.missing);
    if (faults.length) return false;
    writeFileSync(target, source.startsWith('//') ? source : asFile(code, ns, source));
    return true;
}

// ─── The gateway ────────────────────────────────────────────────────────────────────────────────

const gatewayAreas = () =>
    readdirSync(path.join(GATEWAY, 'en'))
        .filter((name) => name.endsWith('.json'))
        .map((name) => name.slice(0, -5))
        .filter((area) => !onlyFiles || onlyFiles.includes(area))
        .sort();

function gatewayFaults(code, english, russian, draft) {
    const faults = [];
    for (const key of Object.keys(draft)) if (!(key in english)) faults.push({ path: key, why: 'no such key' });
    for (const [key, text] of Object.entries(draft)) {
        if (!(key in english)) continue;
        if (typeof text !== 'string') faults.push({ path: key, why: 'not a string' });
        else faults.push(...textFaults(code, key, english[key], text, russian[key] ?? null));
    }
    return faults;
}

async function draftPart(code, area, keys, english, russian, words) {
    const part = Object.fromEntries(keys.map((key) => [key, english[key]]));
    const source = Object.fromEntries(keys.map((key) => [key, russian[key] ?? key]));
    const messages = [
        {
            role: 'user',
            content: `Translate these messages of DuoWave's gateway (a home voice assistant: errors and notices the app shows) from English.
${brief(code, words)}

Answer with a JSON object alone: the same keys, the translations as values. Keep every {name} as it is and the product
names; quotation marks as ${LANGUAGES[code].name} writes them (the Russian «» are Russian). A message you cannot translate well: leave its key out.

English:
${JSON.stringify(part, null, 2)}

The Russian originals, for the meaning:
${JSON.stringify(source, null, 2)}`,
        },
    ];
    let draft = {};
    for (let attempt = 1; attempt <= TRIES; attempt++) {
        const reply = await slot(() => ask(messages));
        const got = jsonOf(reply);
        if (!got || typeof got !== 'object') {
            messages.push({ role: 'assistant', content: reply }, { role: 'user', content: 'That is not one JSON object. Send the JSON object alone.' });
            continue;
        }
        draft = got;
        const faults = gatewayFaults(code, english, area === 'tables' ? Object.fromEntries(keys.map((key) => [key, key])) : russian, draft);
        if (!faults.length) return draft;
        if (attempt === TRIES) {
            for (const fault of faults) delete draft[fault.path];
            log(code, `gateway ${area}: left out ${faults.map((fault) => fault.path).join(', ')}`);
            return draft;
        }
        messages.push({ role: 'assistant', content: reply });
        messages.push({
            role: 'user',
            content: `These are not right yet:\n${faults.map((fault) => `- ${fault.path}: ${fault.why}`).join('\n')}\nSend the whole JSON object again, corrected.`,
        });
    }
    return draft;
}

async function draftArea(code, area, words) {
    const english = JSON.parse(read(path.join(GATEWAY, 'en', `${area}.json`)));
    const russianFile = path.join(GATEWAY, 'ru', `${area}.json`);
    const russian = existsSync(russianFile) ? JSON.parse(read(russianFile)) : {};
    const target = path.join(GATEWAY, code, `${area}.json`);
    const checked = path.join(GATEWAY, code, 'checked');
    if (existsSync(checked) && read(checked).split('\n').includes(area)) return log(code, `gateway ${area}: checked by a person, kept`);
    const had = existsSync(target) ? JSON.parse(read(target)) : {};
    const keep = missing ? Object.fromEntries(Object.entries(had).filter(([key, text]) => !gatewayFaults(code, english, area === 'tables' ? { [key]: key } : russian, { [key]: text }).length)) : {};
    // With `--terms` only the texts there are and that fail are drafted again, not the ones the file lacks.
    const todo = Object.keys(english).filter((key) => !(key in keep) && (!termsToHold.length || key in had));
    if (!todo.length) return;
    const parts = [];
    for (let index = 0; index < todo.length; index += PART) parts.push(todo.slice(index, index + PART));
    const drafted = await Promise.all(parts.map((keys) => draftPart(code, area, keys, english, russian, words)));
    const all = Object.assign({}, keep, ...drafted);
    const ordered = Object.fromEntries(Object.keys(english).filter((key) => key in all).map((key) => [key, all[key]]));
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, `${JSON.stringify(ordered, null, 2)}\n`);
    log(code, `gateway ${area}: ${Object.keys(ordered).length} of ${Object.keys(english).length}`);
}

// ─── The language packs ─────────────────────────────────────────────────────────────────────────

const PATH_SEP = '\u0000';

/**
 * Where each key of a JSON text stands: its key's first quote and its value's end, by path; each object's keys; and
 * where each empty object's `{` stands, so a new group's first line has a place to go.
 */
function scanJson(text) {
    const spots = new Map();
    const objects = new Map();
    const empties = new Map();
    let at = 0;
    const space = () => {
        while (at < text.length && /\s/.test(text[at])) at++;
    };
    const string = () => {
        const start = at++;
        while (text[at] !== '"') at += text[at] === '\\' ? 2 : 1;
        at++;
        return JSON.parse(text.slice(start, at));
    };
    const value = (here) => {
        space();
        if (text[at] === '{') {
            at++;
            const keys = [];
            const open = at - 1;
            space();
            if (text[at] === '}') {
                empties.set(here.join(PATH_SEP), open);
                at++;
            }
            else
                for (;;) {
                    space();
                    const keyStart = at;
                    const key = string();
                    space();
                    at++;
                    value([...here, key]);
                    spots.set([...here, key].join(PATH_SEP), { keyStart, valueEnd: at });
                    keys.push(key);
                    space();
                    if (text[at++] !== ',') break;
                }
            objects.set(here.join(PATH_SEP), keys);
        } else if (text[at] === '[') {
            at++;
            space();
            if (text[at] === ']') at++;
            else
                for (;;) {
                    value([...here, '#']);
                    space();
                    if (text[at++] !== ',') break;
                }
        } else if (text[at] === '"') string();
        else while (at < text.length && !/[\s,}\]]/.test(text[at])) at++;
    };
    value([]);
    return { spots, objects, empties };
}

/** The string lines of a pack, by their paths; lists are a person's to fill. */
function packLines(value, here = [], out = new Map()) {
    if (typeof value === 'string' && here.length) out.set(here.join(PATH_SEP), value);
    else if (isObject(value)) for (const [key, inner] of Object.entries(value)) packLines(inner, [...here, key], out);
    return out;
}

const shown = (key) => key.split(PATH_SEP).join('.');

/** Puts the line `key` in the pack's text: in place of a wrong one, else after the line English has before it. */
function putLine(text, english, key, line) {
    const { spots, objects, empties } = scanJson(text);
    const here = key.split(PATH_SEP);
    const name = here.at(-1);
    const parent = here.slice(0, -1).join(PATH_SEP);
    const entry = `${JSON.stringify(name)}: ${JSON.stringify(line)}`;
    const spot = spots.get(key);
    if (spot) return text.slice(0, spot.keyStart) + entry + text.slice(spot.valueEnd);
    const keys = objects.get(parent);
    if (!keys?.length) {
        // An empty group (a new section given to the language as `{}`): its first line goes inside its braces.
        const open = empties.get(parent);
        if (open === undefined) return null;
        const close = text.indexOf('}', open);
        const lineStart = text.lastIndexOf('\n', open) + 1;
        const indent = text.slice(lineStart, open).match(/^\s*/)[0];
        return `${text.slice(0, open + 1)}\n${indent}  ${entry}\n${indent}${text.slice(close)}`;
    }
    const order = Object.keys(here.slice(0, -1).reduce((value, part) => value?.[part], english) ?? {});
    const before = order.slice(0, order.indexOf(name)).filter((one) => keys.includes(one)).at(-1);
    const near = spots.get([...here.slice(0, -1), before ?? keys[0]].join(PATH_SEP));
    const lineStart = text.lastIndexOf('\n', near.keyStart) + 1;
    const indent = text.slice(lineStart, near.keyStart);
    if (before === undefined) return `${text.slice(0, near.keyStart)}${entry},\n${indent}${text.slice(near.keyStart)}`;
    let after = near.valueEnd;
    while (/\s/.test(text[after])) after++;
    if (text[after] === ',') return `${text.slice(0, after + 1)}\n${indent}${entry},${text.slice(after + 1)}`;
    return `${text.slice(0, near.valueEnd)},\n${indent}${entry}${text.slice(near.valueEnd)}`;
}

async function draftPackPart(code, kind, keys, english, russian, words) {
    const part = Object.fromEntries(keys.map((key) => [shown(key), english.get(key)]));
    const source = Object.fromEntries(keys.map((key) => [shown(key), russian.get(key) ?? english.get(key)]));
    const messages = [
        {
            role: 'user',
            content: `Translate these lines of DuoWave's ${kind} pack from English. DuoWave is a home voice assistant: most lines are
said aloud by its voice, whose name and gender the person chooses, so the lines are impersonal and never take a gender.
${brief(code, words)}

Answer with a JSON object alone: the same keys, the translations as values. Keep every {name} as it is and the product
names; quotation marks as ${LANGUAGES[code].name} writes them (the Russian «» are Russian). A line you cannot translate well: leave its key out.

English:
${JSON.stringify(part, null, 2)}

The Russian lines, for the meaning:
${JSON.stringify(source, null, 2)}`,
        },
    ];
    for (let attempt = 1; attempt <= TRIES; attempt++) {
        const reply = await slot(() => ask(messages));
        const got = jsonOf(reply);
        if (!got || typeof got !== 'object') {
            messages.push({ role: 'assistant', content: reply }, { role: 'user', content: 'That is not one JSON object. Send the JSON object alone.' });
            continue;
        }
        const faults = [];
        for (const [path, text] of Object.entries(got)) {
            const key = path.split('.').join(PATH_SEP);
            if (!keys.includes(key)) faults.push({ path, why: 'no such key' });
            else if (typeof text !== 'string') faults.push({ path, why: 'not a string' });
            else faults.push(...textFaults(code, path, english.get(key), text, russian.get(key) ?? null));
        }
        if (!faults.length || attempt === TRIES) {
            for (const fault of faults) delete got[fault.path];
            if (faults.length) log(code, `${kind} pack: left out ${faults.map((fault) => fault.path).join(', ')}`);
            return new Map(Object.entries(got).map(([path, text]) => [path.split('.').join(PATH_SEP), text]));
        }
        messages.push({ role: 'assistant', content: reply });
        messages.push({
            role: 'user',
            content: `These are not right yet:\n${faults.map((fault) => `- ${fault.path}: ${fault.why}`).join('\n')}\nSend the whole JSON object again, corrected.`,
        });
    }
    return new Map();
}

/** The lines a pack lacks, or whose {names} or letters are wrong: what goes to the model. */
/** The head of every pack: what it is, never a line to draft. */
const PACK_HEAD = new Set(['language', 'status']);

/**
 * The lines a pack lacks or has wrong. A line is one English and Russian both have, the two written by hand: a part
 * keyed by a language's own letters or words (the sense pack's `fold`, the commands' `halves` and `numbers`) differs
 * between them, and is that language's own, never drafted from English.
 */
function packGaps(code, english, russian, have) {
    const gaps = [];
    for (const [key, line] of english) {
        if (PACK_HEAD.has(key) || (russian.size && !russian.has(key))) continue;
        const there = have.get(key);
        if (typeof there !== 'string' || textFaults(code, shown(key), line, there, russian.get(key) ?? null).length) gaps.push(key);
    }
    return gaps;
}

async function draftPack(code, kind, words) {
    const folder = path.join(GATEWAY, kind);
    const target = path.join(folder, `${code}.json`);
    if (!existsSync(target)) return log(code, `${kind} pack: none here, a person makes it first`);
    const englishPack = JSON.parse(read(path.join(folder, 'en.json')));
    const english = packLines(englishPack);
    const russian = existsSync(path.join(folder, 'ru.json')) ? packLines(JSON.parse(read(path.join(folder, 'ru.json')))) : new Map();
    let text = read(target);
    const gaps = packGaps(code, english, russian, packLines(JSON.parse(text)));
    if (!gaps.length) return;
    const parts = [];
    for (let index = 0; index < gaps.length; index += PART) parts.push(gaps.slice(index, index + PART));
    const drafted = await Promise.all(parts.map((keys) => draftPackPart(code, kind, keys, english, russian, words)));
    let put = 0;
    for (const lines of drafted)
        for (const [key, line] of lines) {
            const next = putLine(text, englishPack, key, line);
            if (next === null) {
                log(code, `${kind} pack: ${shown(key)} has no object to go in`);
                continue;
            }
            text = next;
            put++;
        }
    JSON.parse(text);
    writeFileSync(target, text);
    log(code, `${kind} pack: ${put} of ${gaps.length} lines put in`);
}

// ─── A language ─────────────────────────────────────────────────────────────────────────────────

async function checkLanguage(code) {
    let count = 0;
    if (doPanel && existsSync(path.join(PANEL, code))) {
        for (const ns of panelFiles()) {
            const file = path.join(PANEL, code, `${ns}.ts`);
            if (!existsSync(file)) continue;
            const faults = await checkPanel(code, ns, read(file));
            const missingKeys = faults.filter((fault) => fault.missing).length;
            const real = faults.filter((fault) => !fault.missing);
            for (const fault of real) console.log(`${code} panel ${ns} ${fault.path}: ${fault.why}`);
            if (missingKeys) console.log(`${code} panel ${ns}: ${missingKeys} lines in English only`);
            count += real.length;
        }
    }
    for (const kind of packKinds) {
        const file = path.join(GATEWAY, kind, `${code}.json`);
        if (!existsSync(file)) continue;
        const english = packLines(JSON.parse(read(path.join(GATEWAY, kind, 'en.json'))));
        const russianFile = path.join(GATEWAY, kind, 'ru.json');
        const russian = existsSync(russianFile) ? packLines(JSON.parse(read(russianFile))) : new Map();
        for (const key of packGaps(code, english, russian, packLines(JSON.parse(read(file))))) {
            console.log(`${code} ${kind} pack ${shown(key)}: missing or wrong`);
            count++;
        }
    }
    if (doGateway && existsSync(path.join(GATEWAY, code))) {
        for (const area of gatewayAreas()) {
            const file = path.join(GATEWAY, code, `${area}.json`);
            if (!existsSync(file)) continue;
            const english = JSON.parse(read(path.join(GATEWAY, 'en', `${area}.json`)));
            const russianFile = path.join(GATEWAY, 'ru', `${area}.json`);
            const russian = area === 'tables' ? Object.fromEntries(Object.keys(english).map((key) => [key, key])) : existsSync(russianFile) ? JSON.parse(read(russianFile)) : {};
            for (const fault of gatewayFaults(code, english, russian, JSON.parse(read(file)))) {
                console.log(`${code} gateway ${area} ${fault.path}: ${fault.why}`);
                count++;
            }
        }
    }
    return count;
}

async function draftLanguage(code) {
    const started = Date.now();
    const words = await glossary(code);
    const work = [];
    if (doPanel) work.push(...panelFiles().map((ns) => draftPanel(code, ns, words).catch((error) => log(code, `panel ${ns}: FAILED ${error.message}`))));
    if (doGateway) work.push(...gatewayAreas().map((area) => draftArea(code, area, words).catch((error) => log(code, `gateway ${area}: FAILED ${error.message}`))));
    work.push(...packKinds.map((kind) => draftPack(code, kind, words).catch((error) => log(code, `${kind} pack: FAILED ${error.message}`))));
    await Promise.all(work);
    if (doPanel && existsSync(path.join(PANEL, code))) writeIndex(code);
    log(code, `drafted in ${Math.round((Date.now() - started) / 60000)} min`);
}

if (checkOnly) {
    let faults = 0;
    for (const code of codes) faults += await checkLanguage(code);
    console.log(faults ? `${faults} faults` : 'no faults');
    process.exit(faults ? 1 : 0);
}

// The glossaries first: every file of a language uses its words.
for (const code of codes) await glossary(code);
await Promise.all(codes.map((code) => draftLanguage(code)));

// TypeScript over the whole panel, then each refused file mended once, else removed.
if (doPanel) {
    const words = Object.fromEntries(codes.map((code) => [code, existsSync(path.join(GLOSSARIES, `${code}.json`)) ? JSON.parse(read(path.join(GLOSSARIES, `${code}.json`))) : {}]));
    for (let round = 1; round <= 2; round++) {
        const refused = typeFaults(codes);
        if (!refused.size) break;
        await Promise.all(
            [...refused].map(async ([key, errors]) => {
                const [code, ns] = key.split('/');
                if (ns === 'index') return;
                const mended = round === 1 && (await mendTypes(code, ns, errors, words[code]).catch(() => false));
                if (!mended) {
                    rmSync(path.join(PANEL, code, `${ns}.ts`));
                    log(code, `panel ${ns}: REMOVED, TypeScript refuses it: ${errors[0]}`);
                } else log(code, `panel ${ns}: mended for TypeScript`);
            }),
        );
        for (const code of codes) if (existsSync(path.join(PANEL, code))) writeIndex(code);
    }
}

// Nothing private in a model's words.
const folders = codes.flatMap((code) => [path.join(PANEL, code), path.join(GATEWAY, code)]).filter(existsSync);
for (const folder of folders) execFileSync(process.execPath, [path.join(ROOT, 'scripts', 'release', 'check-private.mjs'), '--dir', folder], { cwd: ROOT, stdio: 'inherit' });
for (const kind of packKinds) execFileSync(process.execPath, [path.join(ROOT, 'scripts', 'release', 'check-private.mjs'), '--dir', path.join(GATEWAY, kind)], { cwd: ROOT, stdio: 'inherit' });
console.log('done');
