#!/usr/bin/env node
// Drafts the speech language packs (docs/plans/multilingual-speech.md, stage 7): for each language of the hearing
// models' catalog, the four kinds (commands, talk, sense, thinking) in gateway/locales/<kind>/<language>.json, written
// by a language model from the checked English and Russian packs. A draft says "status": "draft" until a person who
// speaks the language has gone through it and set "checked". A checked pack is never drafted again; a draft only with
// --force, as a newer version. ru and en are written by hand and built in: never drafted.
//
//   DRAFT_API_KEY=… DRAFT_MODEL=… node scripts/packs/draft-speech.mjs [--force] [--kind=talk,sense] [language …]
//   node scripts/packs/draft-speech.mjs --missing [--under=screen] --kind=talk [language …]
//
// `--missing`: a drafted pack keeps all it has and gets only the texts it lacks, the English pack's keys it has not
// (under `--under`'s part when given), as a newer version; a checked pack is kept. The plural forms a language leaves
// out stay out. Used when the talk takes new lines (21.12: ScreenWave's pause, docs/plans/screenwave-look.md).
//
// The model is any OpenAI-compatible chat endpoint: DRAFT_BASE_URL (OpenRouter by default), DRAFT_MODEL its model id,
// DRAFT_API_KEY its key, from the environment only; DRAFT_MAX_TOKENS the longest reply (32000 by default, a talk pack
// is long). DRAFT_API=anthropic takes an Anthropic-compatible messages endpoint instead (Anthropic's by default, or
// another's, as Z.ai's https://api.z.ai/api/anthropic with its GLM models), its thinking off unless DRAFT_THINKING is
// set. The reply is streamed: a long pack takes
// minutes, and a reply in one piece would wait past fetch's own five minutes for its first byte. Node's built-in
// modules only. Each draft passes the gateway's own check of a pack from the server before
// it is written (crates/duowave-brain/examples/check_pack.rs, built once with cargo). A refused draft is mended: the
// model is told every fault the check finds and sends only what it changes, laid over the draft, up to DRAFT_TRIES (4)
// tries in all; what the check still refuses then is left out of the draft, and the log says what. What the model is
// not sure of stays out: an empty list. The private-terms check runs over the bundle before any publish
// (scripts/packs/bundle-language.mjs).
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ask } from '../i18n/model.mjs';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const LOCALES = path.join(ROOT, 'gateway', 'locales');
const KINDS = ['commands', 'talk', 'sense', 'thinking'];
const BY_HAND = ['ru', 'en'];
const HEADER = ['language', 'version', 'format', 'status'];

/** What each kind holds, for the model: the two packs show the rest. */
const NOTES = {
    commands: `The station's commands. "commands": each command id with its patterns, regular expressions over the
phrase as the program normalizes it (lower case, no punctuation); a {name} in a pattern is a slot its reader fills
({query}, {n}, {station} and the like): keep the slots a command's English patterns have, where the language puts
them. "not": phrases with a command's words that are no command. "examples": for each command id, phrases it takes,
as normalized. "words": the words the slots' readers and the engine read (number words, units, days, the words around
a time, polite and lead words, yes and no, the words that tell a work folder's lesson's kind): the language's own, as
many as people say. "after" is the word said before a duration («in ten minutes»), "after_last" the word said after it
where the language puts it there («10 dakika sonra», «10 मिनट बाद»), so a phrase may start with the duration. Number
words that do not add up as tens and units are listed one by one, to 59 at least. A language with digits of its own
adds "fold" to "words": each of its digits to 0–9 («१»: "1"), as recognition may write either. "model": the words
that tell a command or a hard question to the model. "say": the replies said aloud, by id: short and natural; where the language
has gender, never the past tense of the speaker herself (an impersonal or a present form instead).`,
    talk: `The talk: the built-in assistant (its name stays as it is), the works' rules and phrases, the chat, the store
by voice, the files' lines, a handoff's brief for the next coding agent ("work.handoff"). Every rule is a regular
expression over the phrase as normalized (lower case, no punctuation, an apostrophe or a hyphen as a space); named
groups (?P<name>…) keep their names. "examples": for every rule path with patterns, the phrases it takes, as
normalized. "units" and "megabytes": a form for each CLDR plural category the language has (zero, one, two, few,
many, other), each with {n}. "needs.one": [ending, line] pairs that pick the line by the ending of a thing's title,
for a language whose words agree with a noun; a language without that: one pair with an empty ending. "screen":
«Управление экраном» (Screen control): "calls" are the words a command for the Mac's screen begins with, as people say
them and recognition writes them, lower case, whole words, apostrophes kept («on my mac», «sur l'ordinateur»), not
regular expressions; the other lines are what it says, the settings, pages and buttons in «» named as the panel names
them in English («Settings», «Screen control», «Try again»).`,
    sense: `«Чутьё»'s words, the sense that judges a phrase: short answers, the words a phrase hangs on when it is not
finished, the words of «wait», the words that close the conversation window. Lists of words and phrases as people say
them, lower case.`,
    thinking: `Thinking's words: the phrases that say «not that», yes and no, what the hands say. Lists of words and
phrases as people say them, lower case.`,
};

const args = process.argv.slice(2);
const force = args.includes('--force');
const missingOnly = args.includes('--missing');
const underArg = args.find((arg) => arg.startsWith('--under='));
const under = underArg ? underArg.slice('--under='.length).split('.').filter(Boolean) : [];
const kindArg = args.find((arg) => arg.startsWith('--kind='));
const kinds = kindArg ? kindArg.slice('--kind='.length).split(',') : KINDS;
const unknown = kinds.filter((kind) => !KINDS.includes(kind));
if (unknown.length) {
    console.error(`no such kind: ${unknown.join(', ')} (${KINDS.join(', ')})`);
    process.exit(2);
}
const asked = args.filter((arg) => !arg.startsWith('--'));
const catalog = JSON.parse(readFileSync(path.join(ROOT, 'crates', 'duowave-hearing', 'catalog', 'models.json'), 'utf8'));
const languages = (asked.length ? asked : Object.keys(catalog.languages).filter((language) => language !== '*').sort())
    .filter((language) => {
        if (!BY_HAND.includes(language)) return true;
        console.log(`${language}: written by hand, kept`);
        return false;
    });

/** The language's English name, for the model. */
function nameOf(code) {
    try {
        return new Intl.DisplayNames(['en'], { type: 'language' }).of(code) ?? code;
    } catch {
        return code;
    }
}

function prompt(kind, code) {
    const english = readFileSync(path.join(LOCALES, kind, 'en.json'), 'utf8');
    const russian = readFileSync(path.join(LOCALES, kind, 'ru.json'), 'utf8');
    return `Write the "${kind}" language pack of a voice assistant for ${nameOf(code)} (BCP 47 tag "${code}").
${NOTES[kind]}
Rules: the same JSON shape as the English pack, the same keys and ids, nothing added; every text as a native speaker
says it, in the language's usual script; every {slot} of an English text kept in the same text; a rule you are not
sure of: an empty list and no examples for it, a missing rule is better than a wrong one; every example is taken by
its own rule's pattern; the patterns are Rust regular expressions: no look-ahead or look-behind, no
back-references. The rules are tried in the English pack's order and the first whose pattern takes a phrase
gets it: keep each pattern as narrow as its rule, so no earlier rule takes a later one's examples (an alarm's phrase
is no volume's, no music's). A pattern names each {slot} and each (?P<group>…) once: alternatives go around it,
"(?:for|in) {duration}", never "for {duration}|in {duration}". Leave out "language", "version", "format" and
"status". Answer with the JSON alone.

The English pack, the shape to keep:
${english}
The Russian pack, the same for another language: its own words and word order, not a word-for-word translation:
${russian}`;
}

/** The draft in the English pack's order: its keys as the English pack has them, then any other (the check refuses it). */
function ordered(reference, value) {
    const isObject = (item) => item !== null && typeof item === 'object' && !Array.isArray(item);
    if (!isObject(reference) || !isObject(value)) return value;
    const out = {};
    for (const key of Object.keys(reference)) if (key in value) out[key] = ordered(reference[key], value[key]);
    for (const key of Object.keys(value)) if (!(key in out)) out[key] = value[key];
    return out;
}

/** A pack as the packs are kept: two spaces, a short list of plain items on one line. */
function format(value, indent = '') {
    const inner = `${indent}  `;
    if (Array.isArray(value)) {
        if (!value.length) return '[]';
        const line = `[${value.map((item) => JSON.stringify(item)).join(', ')}]`;
        if (value.every((item) => item === null || typeof item !== 'object') && indent.length + line.length <= 116) return line;
        return `[\n${value.map((item) => inner + format(item, inner)).join(',\n')}\n${indent}]`;
    }
    if (value !== null && typeof value === 'object') {
        const entries = Object.entries(value);
        if (!entries.length) return '{}';
        return `{\n${entries.map(([key, item]) => `${inner}${JSON.stringify(key)}: ${format(item, inner)}`).join(',\n')}\n${indent}}`;
    }
    return JSON.stringify(value);
}

/** The check's program, as cargo builds it at the start: run at once for each draft, not through cargo, so the drafts
 * of several languages at a time do not wait on cargo's lock. */
const CHECK = path.join(
    path.resolve(ROOT, process.env.CARGO_TARGET_DIR ?? 'target'),
    'debug',
    'examples',
    `check_pack${process.platform === 'win32' ? '.exe' : ''}`,
);

/** The gateway's check of the pack, as it checks one from the server; null when it passes, else why not. */
function refusal(kind, code, text) {
    const folder = mkdtempSync(path.join(os.tmpdir(), 'speech-pack-'));
    const file = path.join(folder, `${code}.json`);
    writeFileSync(file, text);
    try {
        execFileSync(CHECK, [kind, file], { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
        return null;
    } catch (error) {
        const said = `${error.stderr ?? ''}`.trim() || error.message;
        return said.split(`${file}: `).pop().trim();
    } finally {
        rmSync(folder, { recursive: true, force: true });
    }
}

/** Where a rule sits in a pack: the object or list that holds it and its key, or null. A commands rule is a command
 * id; a talk rule a path, as "store.install" or "chat.places.desk" (a place is a [name, pattern] pair). */
function placeOf(kind, pack, rule) {
    const keys = kind === 'commands' ? ['commands', rule] : rule.split('.');
    if (kind === 'talk' && keys[0] === 'chat' && keys[1] === 'places') {
        const pair = (pack.chat?.places ?? []).find((item) => Array.isArray(item) && item[0] === keys[2]);
        return pair ? { holder: pair, key: 1 } : null;
    }
    const holder = keys.slice(0, -1).reduce((value, key) => value?.[key], pack);
    return holder !== null && typeof holder === 'object' && keys.at(-1) in holder ? { holder, key: keys.at(-1) } : null;
}

/** The patterns of a command that take a phrase, as the engine reads a pattern (a {slot} any words, the whole phrase);
 * one JavaScript cannot read is not counted. */
function taking(patterns, phrase) {
    return patterns.filter((pattern) => {
        try {
            const source = pattern.replace(/\{[a-z][A-Za-z_]*\}/g, '(?:.+?)').replace(/\(\?P</g, '(?<');
            return new RegExp(`^(?:${source})$`, 'u').test(phrase);
        } catch {
            return false;
        }
    });
}

/** A fault of the check set aside in the pack, so the check goes on to the next one: the example, the pattern or the
 * examples it names taken out. `last`: the last resort's way, which also leaves out what the fault shows wrong: the
 * patterns of a command that take another's example (too broad: a wrong action is worse than none, the model takes the
 * phrase instead), the whole command when none of its patterns can be told, and a rule that takes none of its
 * examples. What was set aside, or null for a fault of another kind. */
function setAside(kind, pack, why, last) {
    const examples = (pack.examples ??= {});
    const without = (rule, example) => {
        examples[rule] = (examples[rule] ?? []).filter((item) => item !== example);
        if (!last || examples[rule].length) return `the example «${example}» of ${rule}`;
        const place = placeOf(kind, pack, rule);
        if (!place || !Array.isArray(place.holder[place.key])) return `the example «${example}» of ${rule}, its only one`;
        place.holder[place.key] = [];
        return `${rule}, which took none of its examples`;
    };
    let fault = why.match(/^«(.+)» is an example of (\S+), taken by (\S+)$/);
    if (fault) {
        const [, example, id, by] = fault;
        const patterns = pack.commands?.[by];
        if (!last || by === 'nothing' || !Array.isArray(patterns)) return without(id, example);
        const wrong = taking(patterns, example);
        pack.commands[by] = patterns.filter((pattern) => !wrong.includes(pattern));
        if (wrong.length && pack.commands[by].length) {
            return `of ${by}, ${wrong.map((pattern) => `«${pattern}»`).join(', ')}, which took «${example}», an example of ${id}`;
        }
        pack.commands[by] = [];
        examples[by] = [];
        return `${by}, which took «${example}», an example of ${id}`;
    }
    if ((fault = why.match(/^examples: «(.+)» is not taken by (\S+)$/))) return without(fault[2], fault[1]);
    // A pattern that does not compile, or names a slot or a group its rule does not read; one two commands say.
    fault = why.match(/^([\w.]+): «([\s\S]*?)»(?:: | names the | does not name the )/);
    const both = why.match(/^«([\s\S]*?)» says both \S+ and (\S+)$/);
    if (fault || both) {
        const [rule, pattern] = fault ? [fault[1], fault[2]] : [both[2], both[1]];
        const place = placeOf(kind, pack, rule);
        const patterns = place?.holder[place.key];
        if (!Array.isArray(patterns) || !patterns.includes(pattern)) return null;
        place.holder[place.key] = patterns.filter((item) => item !== pattern);
        if (!place.holder[place.key].length) examples[rule] = [];
        const reason = fault ? why.slice(rule.length + pattern.length + 4).replace(/^:/, '').trim().split('\n').pop() : 'said by two';
        return `the pattern «${pattern}» of ${rule} (${reason})`;
    }
    if ((fault = why.match(/^examples of (\S+), which the pack does not say$/) ?? why.match(/^examples: (\S+) is no rule$/))) {
        delete examples[fault[1]];
        return `the examples of ${fault[1]}, which is no rule`;
    }
    if ((fault = why.match(/^examples: none for (\S+)$/))) {
        const place = placeOf(kind, pack, fault[1]);
        examples[fault[1]] = [];
        if (!last || !place || !Array.isArray(place.holder[place.key])) return `${fault[1]}, kept without examples`;
        place.holder[place.key] = [];
        return `${fault[1]}, which has no examples`;
    }
    return null;
}

/** Every fault the check finds in a pack, not only its first: a fault is noted, set aside, and the check run again;
 * a fault that cannot be set aside ends the list. */
function faults(kind, code, pack) {
    const found = [];
    const probe = structuredClone(pack);
    for (let round = 0; round < 60; round++) {
        const why = refusal(kind, code, `${format(probe)}\n`);
        if (!why) break;
        found.push(why);
        if (!setAside(kind, probe, why, false)) break;
    }
    return found;
}

/** How many tries a draft gets: the whole pack first, then mends with every fault the check found. */
const TRIES = Math.max(1, Number(process.env.DRAFT_TRIES ?? 4));

/** A mend's shape, by the kind: where a rule's patterns and its examples go. */
const SHAPE = {
    commands: ', as {"commands": {"timerSet": [patterns]}, "examples": {"timerSet": [phrases]}}',
    talk: ', as {"store": {"install": [patterns]}, "examples": {"store.install": [phrases]}}',
};

/** What a mend asks for: only the changes, so what passed stays as it is. */
function mend(kind) {
    return `Answer with a JSON object holding only what you change, each key where the pack has it${SHAPE[kind] ?? ''}:
a list you change with its whole new list, null for a key to take out. What you leave out stays as it is. Fix every
fault: a pattern too broad for its rule, narrow it; an example its rule cannot take, change the pattern or the example;
a rule you are not sure of, an empty list of patterns and an empty list of examples.`;
}

/** A pack's body: without its header. */
function bodyOf(value) {
    return Object.fromEntries(Object.entries(value).filter(([key]) => !HEADER.includes(key)));
}

/** The JSON object of a reply: from its first brace to its last. A mend in several objects one after another, as a
 * model sends one now and then, is one object: the later laid over the earlier, a null kept for the pack. */
function jsonOf(reply) {
    const text = reply.slice(reply.indexOf('{'), reply.lastIndexOf('}') + 1);
    try {
        return JSON.parse(text);
    } catch (error) {
        const pieces = objectsIn(text);
        if (pieces.length < 2) throw error;
        const isObject = (item) => item !== null && typeof item === 'object' && !Array.isArray(item);
        const merged = (value, over) => {
            if (!isObject(value) || !isObject(over)) return over;
            const out = { ...value };
            for (const [key, item] of Object.entries(over)) out[key] = key in value ? merged(value[key], item) : item;
            return out;
        };
        return pieces.map((piece) => JSON.parse(piece)).reduce(merged, {});
    }
}

/** The top-level {…} objects of a text, told by their braces outside strings. */
function objectsIn(text) {
    const out = [];
    let depth = 0;
    let start = 0;
    let inString = false;
    for (let at = 0; at < text.length; at++) {
        const char = text[at];
        if (inString) {
            if (char === '\\') at++;
            else if (char === '"') inString = false;
        } else if (char === '"') {
            inString = true;
        } else if (char === '{') {
            if (depth++ === 0) start = at;
        } else if (char === '}' && depth > 0 && --depth === 0) {
            out.push(text.slice(start, at + 1));
        }
    }
    return out;
}

/** A mend laid over a pack, as a JSON merge patch (RFC 7386): objects merged key by key, a list or a text replaced,
 * null takes the key out. */
function patched(value, patch) {
    const isObject = (item) => item !== null && typeof item === 'object' && !Array.isArray(item);
    if (!isObject(value) || !isObject(patch)) return patch;
    const out = { ...value };
    for (const [key, item] of Object.entries(patch)) {
        if (item === null) delete out[key];
        else out[key] = key in value ? patched(value[key], item) : item;
    }
    return out;
}

/** The last resort for a draft still refused after its tries: what the check refuses is left out, as a rule the model
 * is not sure of (`setAside`). A fault of another kind leaves the draft refused. The pack, or null with the reason,
 * and what was left out. */
function pruned(kind, code, pack) {
    const probe = structuredClone(pack);
    const out = [];
    for (let round = 0; round < 150; round++) {
        const why = refusal(kind, code, `${format(probe)}\n`);
        if (!why) return { pack: probe, out };
        const aside = setAside(kind, probe, why, true);
        if (!aside) return { pack: null, out, why };
        out.push(aside);
    }
    return { pack: null, out, why: 'more faults than the last resort leaves out' };
}

/** A draft of one kind for one language that passed its check: the pack's text. */
async function draft(kind, code, version) {
    const english = JSON.parse(readFileSync(path.join(LOCALES, kind, 'en.json'), 'utf8'));
    const header = { language: code, version, format: english.format, status: 'draft' };
    // A key the pack has not (a command's id put beside "commands", say) is left out: a mend could never take it out,
    // and the check refuses the whole pack for it. The next mend is told.
    let stray = [];
    const whole = (body) => {
        stray = Object.keys(body).filter((key) => !(key in english));
        if (stray.length) console.log(`${kind}/${code}: ${stray.map((key) => `«${key}»`).join(', ')}: no key of the pack, left out`);
        return { ...header, ...ordered(english, Object.fromEntries(Object.entries(body).filter(([key]) => key in english))) };
    };
    const task = { role: 'user', content: prompt(kind, code) };
    // The whole pack first; a reply that is no JSON is asked for again, up to TRIES times (Bengali and Filipino
    // drafts came back with a quote lost now and then).
    let pack = null;
    for (let attempt = 1; !pack; attempt++) {
        try {
            pack = whole(bodyOf(jsonOf(await ask([task]))));
        } catch (error) {
            if (attempt >= TRIES || !(error instanceof SyntaxError)) throw error;
            console.log(`${kind}/${code}: the reply is not JSON (${error.message}), asked again`);
        }
    }
    let found = faults(kind, code, pack);
    // Then mends: the model sends only what it changes, laid over the pack. A mend that is no JSON is told so next.
    let broken = null;
    for (let attempt = 1; found.length && attempt < TRIES; attempt++) {
        console.log(`${kind}/${code}: try ${attempt} of ${TRIES} refused, ${found.length} fault(s)`);
        const keys = Object.keys(bodyOf(english)).join(', ');
        const notes = [
            ...(broken ? [`your last answer was no JSON object (${broken}): answer with one JSON object`] : []),
            ...stray.map((key) => `«${key}» is no key of the pack (its keys: ${keys}): it was left out`),
            ...found,
        ];
        const listed = notes.length > 1 ? notes.map((note, at) => `${at + 1}. ${note}`).join('\n') : notes[0];
        const reply = await ask([
            task,
            { role: 'assistant', content: JSON.stringify(bodyOf(pack)) },
            { role: 'user', content: `The pack was refused:\n${listed}\n${mend(kind)}` },
        ]);
        try {
            pack = whole(patched(bodyOf(pack), bodyOf(jsonOf(reply))));
            broken = null;
        } catch (error) {
            console.log(`${kind}/${code}: the mend is not JSON (${error.message})`);
            broken = error.message;
            continue;
        }
        found = faults(kind, code, pack);
    }
    if (found.length) {
        console.log(`${kind}/${code}: try ${TRIES} of ${TRIES} refused, ${found.length} fault(s); the check's refusals left out:`);
        const { pack: kept, out, why } = pruned(kind, code, pack);
        for (const line of out) console.log(`  ${line}`);
        if (!kept) throw new Error(why);
        pack = kept;
    }
    return `${format(pack)}\n`;
}

/** The plural categories of CLDR: an object of these is a text's forms, and a language may leave some out. */
const PLURAL = ['zero', 'one', 'two', 'few', 'many', 'other'];
const isObject = (item) => item !== null && typeof item === 'object' && !Array.isArray(item);

/** The English texts a pack lacks, by their dotted paths, with the Russian ones beside them. */
function lacking(english, russian, pack, at = []) {
    const out = {};
    for (const [key, value] of Object.entries(english)) {
        if (!at.length && HEADER.includes(key)) continue;
        const here = [...at, key];
        if (under.length && !under.every((part, index) => index >= here.length || here[index] === part)) continue;
        if (isObject(value) && Object.keys(value).every((form) => PLURAL.includes(form))) {
            if (!(key in pack)) out[here.join('.')] = { en: value, ru: russian?.[key] };
            continue;
        }
        if (!(key in pack)) {
            if (here.length >= under.length) out[here.join('.')] = { en: value, ru: russian?.[key] };
            continue;
        }
        if (isObject(value) && isObject(pack[key])) Object.assign(out, lacking(value, russian?.[key] ?? {}, pack[key], here));
    }
    return out;
}

/** A pack with a text set at a dotted path. */
function placed(pack, dotted, value) {
    const keys = dotted.split('.');
    let at = pack;
    for (const key of keys.slice(0, -1)) {
        if (!isObject(at[key])) at[key] = {};
        at = at[key];
    }
    at[keys[keys.length - 1]] = value;
}

/** `--missing`: the pack's text with the lines it lacked, or null when it lacks none. */
async function filled(kind, code, text) {
    const english = JSON.parse(readFileSync(path.join(LOCALES, kind, 'en.json'), 'utf8'));
    const russian = JSON.parse(readFileSync(path.join(LOCALES, kind, 'ru.json'), 'utf8'));
    let pack = JSON.parse(text);
    const lack = lacking(english, russian, pack);
    if (!Object.keys(lack).length) return null;
    const top = Object.keys(lack)[0].split('.')[0];
    const task = {
        role: 'user',
        content: `A "${kind}" language pack of a voice assistant for ${nameOf(code)} (BCP 47 tag "${code}") lacks the lines
below, added to the talk after it was drafted.
${NOTES[kind]}
Each key is the line's dotted path in the pack, with its English and Russian texts. Answer with a JSON object of the
same dotted paths, each with its ${nameOf(code)} text as a native speaker says it, in the language's usual script, every
{slot} of the English text kept, the same shape as the English value (a list for a list). Answer with the JSON alone.

${JSON.stringify(lack, null, 2)}

The pack's own "${top}" part now, for its words and tone:
${JSON.stringify(pack[top] ?? {}, null, 2)}`,
    };
    let notes = [];
    for (let attempt = 1; attempt <= TRIES; attempt++) {
        const messages = notes.length ? [task, { role: 'user', content: `Refused:\n${notes.join('\n')}\nAnswer again, all the lines.` }] : [task];
        let reply;
        try {
            reply = jsonOf(await ask(messages));
        } catch (error) {
            notes = [`your answer was no JSON object (${error.message})`];
            continue;
        }
        const probe = structuredClone(pack);
        const left = Object.keys(lack).filter((dotted) => !(dotted in reply));
        for (const [dotted, value] of Object.entries(reply)) if (dotted in lack) placed(probe, dotted, value);
        const found = left.length ? left.map((dotted) => `${dotted}: missing`) : faults(kind, code, ordered(english, probe));
        if (!found.length) {
            pack = ordered(english, probe);
            pack.version = (pack.version ?? 0) + 1;
            return `${format(pack)}\n`;
        }
        console.log(`${kind}/${code}: try ${attempt} of ${TRIES} refused: ${found.join('; ')}`);
        notes = found;
    }
    throw new Error('the lines it lacks were refused every time');
}

if (!process.env.DRAFT_API_KEY || !process.env.DRAFT_MODEL) {
    console.error(
        'DRAFT_API_KEY and DRAFT_MODEL are needed (DRAFT_BASE_URL: an OpenAI-compatible endpoint, OpenRouter by default; ' +
            'DRAFT_API=anthropic: an Anthropic-compatible one, as https://api.z.ai/api/anthropic)',
    );
    process.exit(2);
}
// The check, built once: each draft then runs it at once.
execFileSync('cargo', ['build', '-q', '-p', 'duowave-brain', '--example', 'check_pack'], { cwd: ROOT, stdio: 'inherit' });
let failed = 0;
for (const language of languages) {
    for (const kind of kinds) {
        const file = path.join(LOCALES, kind, `${language}.json`);
        let version = 1;
        if (missingOnly) {
            const header = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : null;
            if (!header || header.status === 'checked') {
                console.log(`${kind}/${language}: ${header ? 'checked, kept' : 'no pack, nothing to add to'}`);
                continue;
            }
            try {
                const text = await filled(kind, language, readFileSync(file, 'utf8'));
                if (text) writeFileSync(file, text);
                console.log(`${kind}/${language}: ${text ? `the lines it lacked added, version ${header.version + 1}` : 'lacks nothing'}`);
            } catch (error) {
                failed++;
                console.error(`${kind}/${language}: ${error.message}`);
            }
            continue;
        }
        if (existsSync(file)) {
            const header = JSON.parse(readFileSync(file, 'utf8'));
            if (header.status === 'checked' || !force) {
                console.log(`${kind}/${language}: ${header.status}, kept`);
                continue;
            }
            // A new draft is a newer version: the homes that took the old one take it.
            version = (header.version ?? 0) + 1;
        }
        try {
            writeFileSync(file, await draft(kind, language, version));
            console.log(`${kind}/${language}: drafted, version ${version}`);
        } catch (error) {
            failed++;
            console.error(`${kind}/${language}: ${error.message}`);
        }
    }
}
process.exit(failed ? 1 : 0);
