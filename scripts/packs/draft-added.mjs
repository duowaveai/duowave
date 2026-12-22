// Drafts keys added to a language pack's English and Russian files into every other language of it, and nothing else
// (docs/plans/continuous-talk-b9.md, step 1). The packs are laid out by hand: each new key goes in after the key
// before it in the English file, in the target file's own layout, and the file's version goes up by one. Ask the model
// as every drafting script does (scripts/i18n/model.mjs).
//
//   node scripts/packs/draft-added.mjs --pack talk --keys work.say.resumed,screen.busy \
//       [--note work.say.resumed="said when a held work goes on"] [--langs uk,de] [--dry]
//   node scripts/packs/draft-added.mjs --pack sense --keys steer.cancel --from reviewed.json
//
// `--from`: values written or reviewed by hand, by language and key path ({"de": {"steer.cancel": [...]}}), put in
// with the same layout and checks and no model asked.
//
// A string keeps its {slots}. A list is words a person says: lowercase, no punctuation, matched whole. A file that
// has all the keys is left alone; a reply that breaks a rule is refused and that language is left as it was.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ask } from '../i18n/model.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SOURCES = ['en', 'ru'];
const WIDTH = 120;

function argument(name) {
    const at = process.argv.indexOf(`--${name}`);
    return at < 0 ? undefined : process.argv[at + 1];
}

const pack = argument('pack');
const keys = (argument('keys') ?? '').split(',').map((key) => key.trim()).filter(Boolean);
if (!pack || !keys.length) {
    console.error('usage: node scripts/packs/draft-added.mjs --pack <talk|sense|…> --keys a.b,c.d [--langs uk] [--dry]');
    process.exit(2);
}
const notes = Object.fromEntries(
    process.argv
        .flatMap((value, at) => (process.argv[at - 1] === '--note' ? [value] : []))
        .map((note) => [note.slice(0, note.indexOf('=')), note.slice(note.indexOf('=') + 1)]),
);
const dry = process.argv.includes('--dry');
const given = argument('from') ? JSON.parse(readFileSync(argument('from'), 'utf8')) : undefined;
const folder = path.join(ROOT, 'gateway', 'locales', pack);
const asked = (argument('langs') ?? '').split(',').filter(Boolean);
const languages = readdirSync(folder)
    .filter((file) => file.endsWith('.json'))
    .map((file) => file.slice(0, -'.json'.length))
    .filter((code) => !SOURCES.includes(code) && (!asked.length || asked.includes(code)))
    .sort();

/** The language's English name, for the model. */
function nameOf(code) {
    try {
        return new Intl.DisplayNames(['en'], { type: 'language' }).of(code) ?? code;
    } catch {
        return code;
    }
}

/** Every key path of a JSON text with the spans of its key and value. */
function spans(text) {
    const found = new Map();
    let at = 0;
    const space = () => {
        while (/\s/.test(text[at])) at++;
    };
    const string = () => {
        const start = at++;
        while (text[at] !== '"') at += text[at] === '\\' ? 2 : 1;
        at++;
        return JSON.parse(text.slice(start, at));
    };
    const value = (where) => {
        space();
        if (text[at] === '{') {
            at++;
            space();
            if (text[at] === '}') return at++;
            for (;;) {
                space();
                const keyAt = at;
                const key = string();
                space();
                at++;
                space();
                const valueAt = at;
                const inner = where === null ? null : where ? `${where}.${key}` : key;
                value(inner);
                if (inner !== null) found.set(inner, { keyAt, valueAt, end: at });
                space();
                if (text[at++] === '}') return;
            }
        }
        if (text[at] === '[') {
            at++;
            space();
            if (text[at] === ']') return at++;
            for (;;) {
                value(null);
                space();
                if (text[at++] === ']') return;
            }
        }
        if (text[at] === '"') return string();
        while (at < text.length && !/[\s,\]}]/.test(text[at])) at++;
    };
    value('');
    return found;
}

function get(object, key) {
    return key.split('.').reduce((value, part) => (value == null ? undefined : value[part]), object);
}

/** A value as the file lays it out at `indent`: a long list wraps at the file's width. */
function laid(key, value, indent) {
    const head = `${indent}${JSON.stringify(key)}: `;
    if (!Array.isArray(value)) return head + JSON.stringify(value);
    const flat = head + `[${value.map((item) => JSON.stringify(item)).join(', ')}]`;
    if (flat.length <= WIDTH) return flat;
    const inner = `${indent}  `;
    const lines = [];
    let line = '';
    for (const item of value.map((item) => JSON.stringify(item))) {
        if (line && inner.length + line.length + item.length + 2 > WIDTH) {
            lines.push(inner + line.trimEnd());
            line = '';
        }
        line += `${item}, `;
    }
    lines.push(inner + line.trimEnd().replace(/,$/, ''));
    return `${head}[\n${lines.join('\n')}\n${indent}]`;
}

/** The text with `key` put in after the key before it in English's order, and the version one up. */
function put(text, key, value, english) {
    const where = spans(text);
    const parent = key.includes('.') ? key.slice(0, key.lastIndexOf('.')) : '';
    const own = key.slice(key.lastIndexOf('.') + 1);
    const siblings = Object.keys(parent ? get(english, parent) : english);
    const before = siblings.slice(0, siblings.indexOf(own)).reverse().find((sibling) => where.has(parent ? `${parent}.${sibling}` : sibling));
    if (!before) throw new Error(`${key}: no key before it in the file`);
    const anchor = where.get(parent ? `${parent}.${before}` : before);
    const indent = text.slice(text.lastIndexOf('\n', anchor.keyAt) + 1, anchor.keyAt);
    let after = anchor.end;
    while (/[ \t]/.test(text[after])) after++;
    const line = laid(own, value, indent);
    // Between the key before and the next: «vA,» + «\n<line>,» + «\n  "B"…». The last of its object: «vA» + «,\n<line>».
    return text[after] === ','
        ? `${text.slice(0, after + 1)}\n${line},${text.slice(after + 1)}`
        : `${text.slice(0, anchor.end)},\n${line}${text.slice(anchor.end)}`;
}

/** The slots of a text: «{title}». */
const slots = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort().join(',');

/** Why a drafted value is refused; none — it is taken. */
function refused(key, value, englishValue) {
    if (typeof englishValue === 'string') {
        if (typeof value !== 'string' || !value.trim()) return 'not a text';
        if (slots(value) !== slots(englishValue)) return `slots ${slots(value)} for ${slots(englishValue)}`;
        return undefined;
    }
    if (Array.isArray(englishValue)) {
        if (!Array.isArray(value) || value.length < 3) return 'not a list of words';
        const bad = value.find((item) => typeof item !== 'string' || !item.trim() || /[.,!?;:«»"“”¿¡…]/.test(item));
        return bad === undefined ? undefined : `«${bad}» is not plain words`;
    }
    return 'not a text or a list';
}

function prompt(code, missing, english, russian) {
    const lines = missing.map((key) => {
        const note = notes[key] ? ` — ${notes[key]}` : '';
        return `"${key}": English ${JSON.stringify(get(english, key))}; Russian ${JSON.stringify(get(russian, key))}${note}`;
    });
    return `You draft new keys of the "${pack}" language pack of DuoWave, a voice assistant, in ${nameOf(code)} (BCP 47
tag "${code}"). Return only one JSON object whose keys are exactly the key paths below, each with its value.
- A text is what DuoWave says aloud or shows: as a native speaker says it, in the language's usual script, about as
  short as the English; every {slot} of the English kept as it is; quotes as the language writes them.
- A list is words a person says to DuoWave, matched whole after lowercasing and dropping punctuation: 5 to 15 short
  phrases with the same meaning as the English and Russian lists, the ones native speakers really say, everyday ones
  too, lowercase, no punctuation, correctly spelled. Every phrase one you are sure of: fewer is better than a wrong
  one. Leave out any phrase that could also mean something else.
Keys:
${lines.join('\n')}`;
}

/** The JSON object of a reply: from its first brace to its last, else its first whole object (a model writes a word
 * after it now and then). A key path may come as nested objects: both are read. */
function jsonOf(reply) {
    const from = reply.indexOf('{');
    try {
        return JSON.parse(reply.slice(from, reply.lastIndexOf('}') + 1));
    } catch (error) {
        let depth = 0;
        let quoted = false;
        for (let at = from; at < reply.length; at++) {
            const char = reply[at];
            if (quoted) {
                if (char === '\\') at++;
                else if (char === '"') quoted = false;
            } else if (char === '"') quoted = true;
            else if (char === '{') depth++;
            else if (char === '}' && --depth === 0) return JSON.parse(reply.slice(from, at + 1));
        }
        throw error;
    }
}

/** The lists of a draft checked once more by the model: only the phrases it keeps stay (a list's words act on works,
 * so a doubtful one goes). */
async function checked(code, drafted, missing, english) {
    const lists = Object.fromEntries(
        missing.filter((key) => Array.isArray(get(english, key))).map((key) => [key, draftedOf(drafted, key)]),
    );
    if (!Object.keys(lists).length) return drafted;
    const meanings = Object.keys(lists)
        .map((key) => `"${key}": ${notes[key] ?? 'the same meaning as the English list'}; English ${JSON.stringify(get(english, key))}`)
        .join('\n');
    const reply = await ask([
        {
            role: 'user',
            content: `You check lists of ${nameOf(code)} phrases a person says to a voice assistant. For each list, keep
only the phrases that are natural ${nameOf(code)}, correctly spelled, and have exactly the list's meaning; drop every
phrase that is not real ${nameOf(code)}, is in another language, is misspelled, means something else, or could also
mean something else. Return only one JSON object with the same keys and the kept phrases.
Meanings:
${meanings}
Lists:
${JSON.stringify(lists, null, 1)}`,
        },
    ]);
    const kept = jsonOf(reply);
    const out = { ...drafted };
    for (const key of Object.keys(lists)) {
        const keep = new Set((draftedOf(kept, key) ?? []).map((item) => String(item).trim().toLowerCase()));
        out[key] = lists[key].filter((item) => keep.has(String(item).trim().toLowerCase()));
        const dropped = lists[key].filter((item) => !keep.has(String(item).trim().toLowerCase()));
        if (dropped.length) console.log(`  ${code} ${key}: the check dropped ${JSON.stringify(dropped)}`);
    }
    return out;
}

/** A drafted key's value: by its path as a key, or as nested objects. */
const draftedOf = (drafted, key) => drafted[key] ?? get(drafted, key);

const english = JSON.parse(readFileSync(path.join(folder, 'en.json'), 'utf8'));
const russian = JSON.parse(readFileSync(path.join(folder, 'ru.json'), 'utf8'));
for (const key of keys) {
    if (get(english, key) === undefined || get(russian, key) === undefined) {
        console.error(`${key}: not in en.json and ru.json of ${pack}`);
        process.exit(2);
    }
}
let failed = 0;
for (const code of languages) {
    const file = path.join(folder, `${code}.json`);
    let text = readFileSync(file, 'utf8');
    const missing = keys.filter((key) => get(JSON.parse(text), key) === undefined);
    if (!missing.length) {
        console.log(`${code}: has them all`);
        continue;
    }
    let drafted;
    try {
        if (given) {
            if (!given[code]) {
                console.log(`${code}: none given`);
                continue;
            }
            drafted = given[code];
        } else {
            drafted = jsonOf(await ask([{ role: 'user', content: prompt(code, missing, english, russian) }]));
            drafted = await checked(code, drafted, missing, english);
        }
    } catch (error) {
        console.log(`${code}: no draft (${error.message.slice(0, 160)})`);
        failed++;
        continue;
    }
    const faults = missing
        .map((key) => [key, refused(key, draftedOf(drafted, key), get(english, key))])
        .filter(([, why]) => why);
    if (faults.length) {
        console.log(`${code}: refused, ${faults.map(([key, why]) => `${key}: ${why}`).join('; ')}`);
        failed++;
        continue;
    }
    for (const key of missing) {
        const value = draftedOf(drafted, key);
        const clean = Array.isArray(value) ? [...new Set(value.map((item) => item.trim().toLowerCase()))] : value.trim();
        text = put(text, key, clean, english);
    }
    text = text.replace(/"version": (\d+)/, (_, version) => `"version": ${Number(version) + 1}`);
    const back = JSON.parse(text);
    for (const key of missing) {
        if (get(back, key) === undefined) throw new Error(`${code}: ${key} did not land`);
    }
    if (dry) {
        console.log(`${code}: would add ${missing.join(', ')}`);
        for (const key of missing) console.log(`  ${key}: ${JSON.stringify(get(back, key))}`);
        continue;
    }
    writeFileSync(file, text);
    console.log(`${code}: added ${missing.join(', ')}`);
}
process.exit(failed ? 1 : 0);
