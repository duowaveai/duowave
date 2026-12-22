#!/usr/bin/env node
// Drafts the live phrases (docs/plans/continuous-talk-b.md, Б8) for the languages nobody has written yet: each case's
// phrases of the English set, said as people of the language say them — fillers, false starts, slang, slips of
// recognition and mixed-in English kept in the language's own way —, with the same works acting (their titles and
// lines in the language, their labels by the language's work label) and the same right answers. Russian and English
// are written by hand and never drafted. A draft says "status": "draft"; a language already in the file is left as it
// is unless --force. With --more, a drafted language only gets what English has beyond it (docs/plans/
// continuous-talk-b9.md, step 3): a works set it lacks, a case it lacks, and the phrases at the end of a case — the
// cases follow English phrase by phrase.
//
//   node scripts/packs/draft-live-phrases.mjs [--force | --more] [language …]
//
// The model as scripts/i18n/model.mjs asks it (GLM at Z.ai by default, its key from ~/.config/duowave/glm-key, never
// printed). Node's built-in modules only.
import { mkdirSync, readFileSync, rmdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { ask } from '../i18n/model.mjs';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const FILE = path.join(ROOT, 'crates', 'duowave-brain', 'src', 'dialog', 'live_phrases.json');
const BY_HAND = ['ru', 'en'];
const NAMES = {
    de: 'German',
    es: 'Spanish',
    fr: 'French',
    pt: 'Portuguese',
    uk: 'Ukrainian',
    tr: 'Turkish',
    hi: 'Hindi',
    id: 'Indonesian',
    bn: 'Bengali',
    vi: 'Vietnamese',
    tl: 'Filipino (Tagalog)',
    ur: 'Urdu',
};

const args = process.argv.slice(2);
const force = args.includes('--force');
const more = args.includes('--more');
const asked = args.filter((arg) => !arg.startsWith('--'));
const langs = (asked.length ? asked : Object.keys(NAMES)).filter((lang) => !BY_HAND.includes(lang));
if (!process.env.DRAFT_API_KEY) {
    console.error('No model key: DRAFT_API_KEY, or ~/.config/duowave/glm-key');
    process.exit(1);
}

/** The work label of a language («р» in Russian, «w» in English), from its talk pack. */
function labelOf(lang) {
    const pack = JSON.parse(readFileSync(path.join(ROOT, 'gateway', 'locales', 'talk', `${lang}.json`), 'utf8'));
    return pack.work?.label ?? 'w';
}

/** The first JSON value in the model's reply. */
function jsonOf(text) {
    const start = text.search(/[[{]/);
    const end = Math.max(text.lastIndexOf(']'), text.lastIndexOf('}'));
    return JSON.parse(text.slice(start, end + 1));
}

const RULES = `Write as people really speak to a voice assistant in that language, not as a book: keep each phrase's
hesitations, fillers, false starts, slang, repeated words and the like, in the language's own form (its own fillers,
not English ones). A phrase in English inside the English set that is a slip of speech recognition («stahp») becomes a
slip of the same kind in the language. A phrase mixing in English stays mixed. Keep the punctuation of each phrase's
end (?, !, …, a full stop or none). A work's label such as w3 becomes the language's label with the same number. Keep
the meaning of each phrase exactly: a stop stays a stop, a question about a work stays one, words for a work stay
words for it, a new task stays new, a phrase for the assistant itself stays that, a sound with no meaning stays a
sound. Answer with a JSON array of strings only, one for each phrase, in the same order, nothing else.`;

/** The texts in the language, asked in parts of 40: a long list came back with two alike phrases merged into one. */
async function translated(lang, what, texts, context = '') {
    const out = [];
    for (let from = 0; from < texts.length; from += 40) {
        out.push(...(await translatedPart(lang, what, texts.slice(from, from + 40), context)));
    }
    return out;
}

async function translatedPart(lang, what, texts, context) {
    for (let attempt = 1; attempt <= 3; attempt++) {
        const reply = await ask([
            {
                role: 'user',
                content: `Translate these ${what} into ${NAMES[lang] ?? lang}. ${RULES} The array has exactly ${texts.length} strings, one for each phrase, also when two phrases are alike.\n${context}\nThe phrases (a JSON array):\n${JSON.stringify(texts)}`,
            },
        ]);
        try {
            const out = jsonOf(reply);
            if (Array.isArray(out) && out.length === texts.length && out.every((text) => typeof text === 'string' && text.trim())) {
                return out.map((text) => text.trim());
            }
            console.log(`  ${lang} ${what}: ${Array.isArray(out) ? out.length : 'no'} of ${texts.length}; again`);
        } catch (error) {
            console.log(`  ${lang} ${what}: ${error.message.slice(0, 80)}; again`);
        }
    }
    throw new Error(`${lang}: ${what} not drafted`);
}

/** One entry per line, as the hand-written sets are laid out. */
function dump(sets) {
    const lines = ['{'];
    const langs = Object.entries(sets);
    langs.forEach(([lang, set], li) => {
        lines.push(`  "${lang}": {`);
        lines.push(`    "status": "${set.status}",`);
        lines.push('    "works": {');
        const works = Object.entries(set.works);
        works.forEach(([name, list], wi) => {
            lines.push(`      "${name}": [`);
            list.forEach((work, i) => lines.push(`        ${JSON.stringify(work)}${i + 1 < list.length ? ',' : ''}`));
            lines.push(`      ]${wi + 1 < works.length ? ',' : ''}`);
        });
        lines.push('    },');
        lines.push('    "cases": {');
        const cases = Object.entries(set.cases);
        cases.forEach(([name, list], ci) => {
            lines.push(`      "${name}": [`);
            list.forEach((item, i) => lines.push(`        ${JSON.stringify(item)}${i + 1 < list.length ? ',' : ''}`));
            lines.push(`      ]${ci + 1 < cases.length ? ',' : ''}`);
        });
        lines.push('    }');
        lines.push(`  }${li + 1 < langs.length ? ',' : ''}`);
    });
    lines.push('}');
    return `${lines.join('\n')}\n`;
}

/** What a case is about, for the drafting model: the moment it is said in. */
const MOMENTS = {
    pause: 'said to stop a task that is going (it will be held, to go on later)',
    cancel: 'said to cancel a task for good',
    resume: 'said to a task that was stopped, so that it goes on',
    quiet: 'said while the assistant is speaking, so that its voice stops',
    status: 'asking how a task is going',
    correct: 'said to a task that was stopped: new or changed wishes for it',
    nod: 'a listener\'s nod, said while the assistant works or speaks: nothing is asked',
};

async function draft(lang, english, before = { works: {}, cases: {} }) {
    const letter = labelOf(lang);
    const relabel = (label) => label.replace(/^w/, letter);
    // The works: their titles and lines in the language, their labels by its letter. With --more, only the sets the
    // language lacks.
    const works = { ...before.works };
    const flat = Object.entries(english.works)
        .filter(([name]) => !works[name])
        .flatMap(([name, list]) => list.map((work) => ({ name, work })));
    if (flat.length) {
        const words = await translated(lang, 'titles and status lines of tasks', flat.flatMap(({ work }) => [work.title, work.line]));
        flat.forEach(({ name, work }, i) => {
            (works[name] ??= []).push({ ...work, label: relabel(work.label), title: words[2 * i], line: words[2 * i + 1] });
        });
    }
    const context = `The tasks going on, as the phrases may name them: ${JSON.stringify(Object.values(works).flat().map(({ label, title }) => ({ label, title })))}.`;
    const cases = {};
    for (const [name, list] of Object.entries(english.cases)) {
        const had = before.cases[name] ?? [];
        // The case follows English phrase by phrase: the same works and answer at each place.
        const apart = had.findIndex((item, i) => item.works !== list[i]?.works || item.pick !== list[i]?.pick);
        if (apart >= 0) {
            throw new Error(`${name}: phrase ${apart} is not English's (${had[apart].text})`);
        }
        const rest = list.slice(had.length);
        if (!rest.length) {
            cases[name] = had;
            continue;
        }
        const what = `phrases said while tasks run (case «${name}»${MOMENTS[name] ? `: ${MOMENTS[name]}` : ''})`;
        const texts = await translated(lang, what, rest.map((item) => item.text), context);
        cases[name] = [...had, ...rest.map((item, i) => ({ ...item, text: texts[i], ...(item.to ? { to: relabel(item.to) } : {}) }))];
        console.log(`  ${lang} ${name}: ${texts.length}`);
    }
    return { status: 'draft', works, cases };
}

/** Runs `write` alone: several runs at once (one per language) each take the file in turn. */
async function alone(write) {
    const lock = `${FILE}.lock`;
    for (let waited = 0; ; waited += 100) {
        try {
            mkdirSync(lock);
            break;
        } catch (error) {
            if (error.code !== 'EEXIST' || waited > 60_000) throw error;
            await new Promise((done) => setTimeout(done, 100));
        }
    }
    try {
        write();
    } finally {
        rmdirSync(lock);
    }
}

const sets = JSON.parse(readFileSync(FILE, 'utf8'));
const english = sets.en;
for (const lang of langs) {
    if (sets[lang] && !force && !more) {
        console.log(`${lang}: already there; --force drafts it again, --more drafts what English has beyond it`);
        continue;
    }
    console.log(`${lang}: drafting${more && sets[lang] ? ' what English has beyond it' : ''}`);
    try {
        const set = await draft(lang, english, more && sets[lang] ? sets[lang] : undefined);
        // Read again before writing: another run may have written its language meanwhile.
        await alone(() => {
            const now = JSON.parse(readFileSync(FILE, 'utf8'));
            now[lang] = set;
            writeFileSync(FILE, dump(now));
        });
        console.log(`${lang}: written`);
    } catch (error) {
        console.log(`${lang}: ${error.message}`);
    }
}
