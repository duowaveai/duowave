#!/usr/bin/env node
// Drafts the hearing core's language packs (crates/duowave-hearing/packs/<language>.json) with a language model: one
// pack for each language of the models' catalog that has none yet. A drafted pack says "status": "draft" until a person
// who speaks the language has gone through it and set "checked" (docs/plans/hearing-core-and-apps.md, «Language
// packs»). A checked pack is never drafted again; a draft only with --force.
//
//   DRAFT_API_KEY=… DRAFT_MODEL=… node scripts/packs/draft.mjs [--force] [language …]
//
// The model is any OpenAI-compatible chat endpoint: DRAFT_BASE_URL (OpenRouter by default), DRAFT_MODEL its model id,
// DRAFT_API_KEY its key, from the environment only. Node's built-in modules only. Each reply is checked the way the
// core reads a pack (crates/duowave-hearing/src/packs.rs) before its file is written; the pack test of the crate
// checks them all again (cargo test -p duowave-hearing packs).
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const CORE = path.join(ROOT, 'crates', 'duowave-hearing');
const PACKS = path.join(CORE, 'packs');
const COMMANDS = ['new_line', 'new_paragraph', 'delete_last', 'undo', 'period', 'comma', 'question_mark', 'exclamation_mark'];
// The punctuation commands: a pack may name the marks its language writes for them (packs.rs, `Pack::mark`).
const MARKED = ['period', 'comma', 'question_mark', 'exclamation_mark'];
const MARKS = '«»„“”‘’‚‹›¡¿…–—·•。、，．！？：；「」『』（）《》〈〉【】〔〕،؛؟۔।॥။၊።፣፤፥፦፧፨៕។៖།༎჻';

const args = process.argv.slice(2);
const force = args.includes('--force');
const asked = args.filter((arg) => !arg.startsWith('--'));
const catalog = JSON.parse(readFileSync(path.join(CORE, 'catalog', 'models.json'), 'utf8'));
const languages = asked.length ? asked : Object.keys(catalog.languages).filter((language) => language !== '*').sort();

/** A phrase as the core keeps it (packs.rs, `normalize`). */
function normalize(text) {
    const isMark = (c) => /[!-/:-@[-`{-~]/.test(c) || MARKS.includes(c);
    const trim = (word) => {
        const chars = [...word];
        while (chars.length && isMark(chars[0])) chars.shift();
        while (chars.length && isMark(chars[chars.length - 1])) chars.pop();
        return chars.join('');
    };
    return text.toLowerCase().split(/\s+/).map(trim).filter(Boolean).join(' ');
}

/** The pack's faults, as the core would refuse it. */
function faults(pack, language) {
    const found = [];
    if (pack.language !== language) found.push(`language is ${pack.language}`);
    const owner = new Map();
    for (const [command, phrases] of Object.entries(pack.commands ?? {})) {
        if (!COMMANDS.includes(command)) found.push(`unknown command ${command}`);
        if (!Array.isArray(phrases)) {
            found.push(`${command} is not a list`);
            continue;
        }
        for (const phrase of phrases) {
            if (typeof phrase !== 'string' || !phrase || normalize(phrase) !== phrase) found.push(`${command}: «${phrase}»`);
            else if (owner.has(phrase)) found.push(`«${phrase}» under ${owner.get(phrase)} and ${command}`);
            owner.set(phrase, command);
        }
    }
    for (const filler of pack.fillers ?? []) {
        if (typeof filler !== 'string' || !filler || normalize(filler) !== filler) found.push(`filler «${filler}»`);
        else if (owner.has(filler)) found.push(`filler «${filler}» is a command's phrase`);
    }
    for (const [command, mark] of Object.entries(pack.marks ?? {})) {
        if (!MARKED.includes(command)) found.push(`marks: ${command} puts in no mark`);
        if (typeof mark !== 'string' || !mark || [...mark].length > 2 || /\s/.test(mark)) found.push(`marks: «${mark}»`);
    }
    return found;
}

function prompt(language) {
    const example = readFileSync(path.join(PACKS, 'en.json'), 'utf8');
    return `Write the dictation language pack for the language with the BCP 47 tag "${language}".
A person dictating says a phrase and the program acts on it instead of typing it: new_line, new_paragraph, delete_last
(delete what was just dictated), undo, and the spoken names of the marks period, comma, question_mark,
exclamation_mark. fillers are hesitation sounds a recognizer writes down and the program removes.
Rules: phrases as a native speaker says them, written as a speech recognizer writes them in the language's usual script;
1 to 3 per command, the most common first; lower case where the script has case; no punctuation inside a phrase (an
apostrophe or a hyphen of a word is fine); no digits; no phrase under two commands; fillers: 0 to 5 pure hesitation
sounds, never a word that carries meaning. Unsure of a command: an empty list. Only when the language writes its own
punctuation marks in place of . , ? ! (a Hindi danda, an Arabic comma, a Chinese full stop), add "marks": the
punctuation command ids with the language's mark, {"period": "।"}; otherwise leave marks out. Answer with the JSON
alone, in this shape (the English pack):
${example}`;
}

async function draft(language) {
    const base = (process.env.DRAFT_BASE_URL ?? 'https://openrouter.ai/api/v1').replace(/\/$/, '');
    const response = await fetch(`${base}/chat/completions`, {
        method: 'POST',
        headers: { authorization: `Bearer ${process.env.DRAFT_API_KEY}`, 'content-type': 'application/json' },
        body: JSON.stringify({
            model: process.env.DRAFT_MODEL,
            messages: [{ role: 'user', content: prompt(language) }],
            temperature: 0,
        }),
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}: ${(await response.text()).slice(0, 300)}`);
    const reply = (await response.json()).choices?.[0]?.message?.content ?? '';
    const json = reply.slice(reply.indexOf('{'), reply.lastIndexOf('}') + 1);
    const pack = JSON.parse(json);
    const ordered = {
        language,
        status: 'draft',
        commands: Object.fromEntries(COMMANDS.map((command) => [command, pack.commands?.[command] ?? []])),
        fillers: pack.fillers ?? [],
        ...(pack.marks && Object.keys(pack.marks).length ? { marks: pack.marks } : {}),
    };
    const found = faults(ordered, language);
    if (found.length) throw new Error(found.join('; '));
    return ordered;
}

if (!process.env.DRAFT_API_KEY || !process.env.DRAFT_MODEL) {
    console.error('DRAFT_API_KEY and DRAFT_MODEL are needed (DRAFT_BASE_URL: an OpenAI-compatible endpoint, OpenRouter by default)');
    process.exit(2);
}
let failed = 0;
for (const language of languages) {
    const file = path.join(PACKS, `${language}.json`);
    if (existsSync(file)) {
        const status = JSON.parse(readFileSync(file, 'utf8')).status;
        if (status === 'checked' || !force) {
            console.log(`${language}: ${status}, kept`);
            continue;
        }
    }
    try {
        const pack = await draft(language);
        // One line per list, as the packs are kept: easy to read and to diff.
        const text = JSON.stringify(pack, null, 2).replace(/\[\n\s+([^\]]*?)\n\s+\]/g, (_, inner) => `[${inner.split(/,\n\s+/).join(', ')}]`);
        writeFileSync(file, `${text}\n`);
        console.log(`${language}: drafted`);
    } catch (error) {
        failed++;
        console.error(`${language}: ${error.message}`);
    }
}
process.exit(failed ? 1 : 0);
