#!/usr/bin/env node
// Grows a drafted language's word lists on the live phrases its words missed (docs/plans/continuous-talk-b9.md,
// step 3): the report of the drafted languages names, per case, the phrases that are the words' own (a stop, a
// cancel, a resume, «замолчи», a status, a nod, a sound, «Разговор» begun) that no list took. The model proposes the
// entries that would take them — whole phrases as people say them, never a word that means another act —, and they
// go into the language's sense pack (`steer.*`) and talk pack (`talk.begin`), each list in its own layout, the file's
// version up by one. A second look drops what says more or other than its list, and a filler that is a word with
// meaning in the language's own lists never goes in. Russian and English are written by hand and never grown here.
// Read the report again after: a grown list must not make the words wrong anywhere (`wrong,` lines).
//
//   cargo test -p duowave-brain --lib the_words_on_the_drafted_live_phrases -- --ignored --nocapture > report.txt
//   node scripts/packs/grow-words.mjs --report report.txt [--langs de,uk] [--dry]
//
// The model as scripts/i18n/model.mjs asks it (GLM at Z.ai by default, its key from ~/.config/duowave/glm-key, never
// printed). Node's built-in modules only.
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ask } from '../i18n/model.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const BY_HAND = ['ru', 'en'];
const MOST = 20;

function argument(name) {
    const at = process.argv.indexOf(`--${name}`);
    return at < 0 ? undefined : process.argv[at + 1];
}

const reportFile = argument('report');
if (!reportFile) {
    console.error('usage: node scripts/packs/grow-words.mjs --report <report.txt> [--langs de,uk] [--dry]');
    process.exit(2);
}
const only = (argument('langs') ?? '').split(',').map((lang) => lang.trim()).filter(Boolean);
const dry = process.argv.includes('--dry');
if (!process.env.DRAFT_API_KEY) {
    console.error('No model key: DRAFT_API_KEY, or ~/.config/duowave/glm-key');
    process.exit(1);
}

/** Each case's list, and what its phrases mean for the model. */
const LISTS = {
    pause: {
        pack: 'sense',
        key: ['steer', 'stop'],
        means: 'a stop of a task that is going: it holds, to go on later. "Forget it", "drop it", "never mind" are stops too',
    },
    cancel: {
        pack: 'sense',
        key: ['steer', 'cancel'],
        means: 'a cancel: the task ends for good, said in so many words (cancel, abort, call it off, scrap it)',
    },
    resume: { pack: 'sense', key: ['steer', 'resume'], means: 'a task that was stopped goes on' },
    quiet: { pack: 'sense', key: ['steer', 'quiet'], means: "the assistant's voice stops: be quiet, stop talking" },
    status: { pack: 'sense', key: ['steer', 'status'], means: 'asking how a task is going: what it does, how long' },
    nod: { pack: 'sense', key: ['steer', 'nod'], means: "a listener's nod: yes, I see, okay — nothing is asked" },
    empty: { pack: 'sense', key: ['steer', 'filler'], means: 'a sound or a hesitation word that says nothing alone' },
    talk_on: { pack: 'talk', key: ['talk', 'begin'], means: 'the person wants a conversation of several turns' },
};

/** The report's misses: language → case → phrases. */
function misses(text) {
    const out = {};
    let lang = null;
    for (const line of text.split('\n')) {
        const head = line.match(/^([a-z]{2,3}) \(draft\):/);
        if (head) {
            lang = head[1];
            continue;
        }
        const missed = line.match(/^ {2}missed, ([a-z_]+): «(.*)»$/);
        if (lang && missed && LISTS[missed[1]]) {
            ((out[lang] ??= {})[missed[1]] ??= []).push(missed[2]);
        }
    }
    return out;
}

/** The [start, end) of the array at `keys` in a pack's text. */
function span(text, keys) {
    let at = 0;
    for (const key of keys) {
        const found = new RegExp(`"${key}"\\s*:\\s*`, 'g');
        found.lastIndex = at;
        const match = found.exec(text);
        if (!match) throw new Error(`no ${keys.join('.')}`);
        at = match.index + match[0].length;
    }
    if (text[at] !== '[') throw new Error(`${keys.join('.')} is no list`);
    let depth = 0;
    let quoted = false;
    let escaped = false;
    for (let i = at; i < text.length; i++) {
        const c = text[i];
        if (quoted) {
            if (escaped) escaped = false;
            else if (c === '\\') escaped = true;
            else if (c === '"') quoted = false;
        } else if (c === '"') quoted = true;
        else if (c === '[') depth++;
        else if (c === ']' && --depth === 0) return [at, i + 1];
    }
    throw new Error(`${keys.join('.')} never ends`);
}

/** The list written as it was laid out: on its key's line, several a line up to 120, or one a line. */
function render(items, old, indent) {
    const words = items.map((item) => JSON.stringify(item));
    if (!old.includes('\n')) return `[${words.join(', ')}]`;
    const pad = ' '.repeat(indent);
    if (!/\n\s+"[^"\n]*", "/.test(old)) return `[\n${words.map((word) => pad + word).join(',\n')}\n${' '.repeat(indent - 2)}]`;
    const lines = [];
    let line = '';
    words.forEach((word, i) => {
        const piece = word + (i < words.length - 1 ? ',' : '');
        if (line && indent + line.length + 1 + piece.length > 120) {
            lines.push(line);
            line = piece;
        } else {
            line = line ? `${line} ${piece}` : piece;
        }
    });
    lines.push(line);
    return `[\n${lines.map((one) => pad + one).join('\n')}\n${' '.repeat(indent - 2)}]`;
}

/** The pack with `added` put into its lists, the version up by one. */
function grown(text, added) {
    for (const { key, entries } of added) {
        const [start, end] = span(text, key);
        const old = text.slice(start, end);
        const items = JSON.parse(old);
        const fresh = entries.filter((entry) => !items.includes(entry));
        if (!fresh.length) continue;
        const indent = (old.match(/\n(\s+)"/) ?? [null, ' '.repeat(6)])[1].length;
        text = text.slice(0, start) + render([...items, ...fresh], old, indent) + text.slice(end);
    }
    text = text.replace(/"version":\s*(\d+)/, (_, version) => `"version": ${Number(version) + 1}`);
    JSON.parse(text);
    return text;
}

/** An entry as the lists hold them: lowercase words, no punctuation, a few of them. */
function clean(entry) {
    const flat = String(entry)
        .toLowerCase()
        .replace(/[.,!?¿¡;:«»"“”…()\[\]{}؟।]/g, ' ')
        .split(/\s+/)
        .filter(Boolean)
        .join(' ');
    return flat.split(' ').length <= 6 ? flat : '';
}

const RULES = `Lists of a language's words for a voice assistant decide what a whole short phrase does while a task runs.
A phrase is taken when it is, whole, entries of the lists one after another: fillers (sounds, hesitations), then one
entry of an act's list (and for a resume or a nod, nods may stand around it too). Propose only the entries to ADD so
that the phrases below are taken by the right list. Rules: an entry is a whole short phrase as people say it, in
lowercase, with no punctuation, at most 6 words; never add an entry that also means another act (a stop is not a
cancel, a nod is not a stop, a status question asks how the task goes); a filler is only a sound or a hesitation word
that says nothing alone, never a word with meaning; never name a task (no hotels, no shopping list), say what the act
is; at most ${MOST} entries for each list; leave out what the lists already hold. Answer with a JSON object only: its keys
the list names given, each an array of strings (empty when nothing is needed).`;

async function proposals(lang, cases, lists) {
    const asked = Object.entries(cases).map(([name, phrases]) => ({
        list: name,
        means: LISTS[name].means,
        holds_now: lists[name],
        missed: phrases.slice(0, 60),
    }));
    const others = Object.fromEntries(Object.entries(lists).filter(([name]) => !cases[name]));
    for (let attempt = 1; attempt <= 3; attempt++) {
        const reply = await ask([
            {
                role: 'user',
                content: `${RULES}\n\nThe language: ${lang}. The other lists as they are: ${JSON.stringify(others)}.\nThe lists to grow, with the phrases they missed:\n${JSON.stringify(asked)}`,
            },
        ]);
        try {
            const json = JSON.parse(reply.slice(reply.indexOf('{'), reply.lastIndexOf('}') + 1));
            const out = {};
            for (const name of Object.keys(cases)) {
                const entries = (Array.isArray(json[name]) ? json[name] : []).map(clean).filter(Boolean);
                out[name] = [...new Set(entries)].filter((entry) => !lists[name].includes(entry)).slice(0, MOST);
            }
            // An entry proposed for two lists says two things: neither keeps it.
            const seen = new Map();
            for (const [name, entries] of Object.entries(out)) {
                for (const entry of entries) seen.set(entry, (seen.get(entry) ?? 0) + 1);
            }
            for (const name of Object.keys(out)) out[name] = out[name].filter((entry) => seen.get(entry) === 1);
            return out;
        } catch (error) {
            console.log(`  ${lang}: ${error.message.slice(0, 80)}; again`);
        }
    }
    throw new Error(`${lang}: no proposal`);
}

const REVIEW = `You check entries proposed for a voice assistant's word lists. Each list says one thing, given as "means".
For each proposed entry decide keep or drop. Drop it when: it is misspelled or not how people of the language speak;
said alone while a task runs, it could mean anything other than its list's meaning; it is a statement about the task
and not a request (a nod and a filler excepted); in a filler list, it has any meaning of its own (a question word such
as "what", a conjunction such as "and", a word that asks or answers); in a stop list, it says cancel in so many words
("cancel", "abort", "call it off") or only asks to wait a moment ("wait", "one second": that is the person still
speaking); in a cancel list, it does not say cancel in so many words ("forget it", "drop it", "never mind" are stops: a
hold can be undone, an end cannot); in a
nod list, it agrees to something asked or asks for anything; in a status list, it is not a question about the task;
in a conversation list, it holds a request of another kind (go on, stop). Answer with a JSON object only: the list
names given as keys, each an array of the entries to KEEP, written exactly as given.`;

/** The entries a second look keeps: each list's proposals checked against what the list means. */
async function reviewed(lang, added) {
    const asked = Object.fromEntries(
        Object.entries(added)
            .filter(([, entries]) => entries.length)
            .map(([name, entries]) => [name, { means: LISTS[name].means, proposed: entries }]),
    );
    if (!Object.keys(asked).length) return added;
    for (let attempt = 1; attempt <= 3; attempt++) {
        const reply = await ask([
            { role: 'user', content: `${REVIEW}\n\nThe language: ${lang}.\n${JSON.stringify(asked)}` },
        ]);
        try {
            const json = JSON.parse(reply.slice(reply.indexOf('{'), reply.lastIndexOf('}') + 1));
            return Object.fromEntries(
                Object.entries(added).map(([name, entries]) => {
                    const kept = new Set(Array.isArray(json[name]) ? json[name].map(clean) : []);
                    return [name, entries.filter((entry) => kept.has(entry))];
                }),
            );
        } catch (error) {
            console.log(`  ${lang}: review ${error.message.slice(0, 80)}; again`);
        }
    }
    throw new Error(`${lang}: no review`);
}

const report = misses(readFileSync(reportFile, 'utf8'));
for (const [lang, cases] of Object.entries(report)) {
    if (BY_HAND.includes(lang) || (only.length && !only.includes(lang))) continue;
    const files = Object.fromEntries(
        ['sense', 'talk'].map((pack) => [pack, path.join(ROOT, 'gateway', 'locales', pack, `${lang}.json`)]),
    );
    const texts = Object.fromEntries(Object.entries(files).map(([pack, file]) => [pack, readFileSync(file, 'utf8')]));
    const lists = Object.fromEntries(
        Object.entries(LISTS).map(([name, { pack, key }]) => [name, key.reduce((at, part) => at?.[part], JSON.parse(texts[pack])) ?? []]),
    );
    try {
        const proposed = await proposals(lang, cases, lists);
        // A filler that is a word with meaning in the language's own lists (a hanging «und», a short «ja») is no
        // filler: it never goes in, whatever the model says.
        const sense = JSON.parse(texts.sense);
        const meaningful = new Set([...(sense.thought?.short ?? []), ...(sense.thought?.hanging ?? [])]);
        proposed.empty = (proposed.empty ?? []).filter((entry) => !meaningful.has(entry) && entry.split(' ').length <= 2);
        const added = await reviewed(lang, proposed);
        const dropped = Object.entries(proposed).flatMap(([name, entries]) =>
            entries.filter((entry) => !added[name]?.includes(entry)).map((entry) => `${name}: ${entry}`),
        );
        if (dropped.length) console.log(`${lang} dropped on review: ${dropped.join(' | ')}`);
        for (const pack of ['sense', 'talk']) {
            const mine = Object.entries(added)
                .filter(([name, entries]) => LISTS[name].pack === pack && entries.length)
                .map(([name, entries]) => ({ key: LISTS[name].key, entries }));
            if (!mine.length) continue;
            console.log(`${lang} ${pack}: ${mine.map(({ key, entries }) => `${key.at(-1)} +${entries.length}`).join(', ')}`);
            for (const { key, entries } of mine) console.log(`  ${key.at(-1)}: ${entries.join(' | ')}`);
            if (!dry) writeFileSync(files[pack], grown(texts[pack], mine));
        }
    } catch (error) {
        console.log(`${lang}: ${error.message}`);
    }
}
