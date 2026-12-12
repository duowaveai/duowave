#!/usr/bin/env node
// The live check of the built-in «Новости» feed catalog (docs/plans/radio-and-package-languages.md, part B3): every
// feed of packages/news/backend.js is fetched as the app fetches it (same User-Agent, redirects followed one by one),
// and must answer with RSS or Atom that has titled items. A feed that fails is reported; a dead «main» feed of any
// list makes the exit code 1. Also reported, without failing: stale feeds (newest item older than STALE_DAYS), big
// ones (over 512 KB: the station reads a feed whole), and redirects to a host the manifest's `net:` rights do not name.
//
//   node scripts/packs/check-feeds.mjs [list…]     all lists, or only the named ones (ru, en, de, es-ES, pt-BR…)
//   node scripts/packs/check-feeds.mjs --json      the results as JSON on stdout
import { readFileSync } from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
// NEWS_DIR: another copy of the package (a draft list) instead of packages/news.
const PACKAGE = process.env.NEWS_DIR ? path.resolve(process.env.NEWS_DIR) : path.join(ROOT, 'packages', 'news');
const TIMEOUT_MS = 10_000;
const MAX_REDIRECTS = 5;
const STALE_DAYS = 14;
// The gateway cuts a plugin's answer at 1 MB (MAX_RESPONSE of host_api.rs); a feed is read whole on the station too.
const MAX_BYTES = 1024 * 1024;
const BIG_BYTES = 512 * 1024;
const PARALLEL = 8;
const USER_AGENT = 'duowave-news/1.0';

// The lists as the backend holds them: its source with one export added, imported as a module. The backend touches
// `host` only inside its functions, so nothing runs on import.
async function catalog() {
    const source = readFileSync(path.join(PACKAGE, 'backend.js'), 'utf8');
    const module = `${source}\nexport const __lists = { ru: FEEDS, en: FEEDS_EN, ...FEEDS_BY };\n`;
    const { __lists } = await import(`data:text/javascript;base64,${Buffer.from(module).toString('base64')}`);
    return __lists;
}

function allowedHosts() {
    const manifest = JSON.parse(readFileSync(path.join(PACKAGE, 'manifest.json'), 'utf8'));
    return new Set(manifest.permissions.filter((right) => right.startsWith('net:')).map((right) => right.slice(4)));
}

// The item titles and the newest date, read with the same patterns the backend uses.
function parse(xml) {
    const titles = [];
    let newest = null;
    for (const block of xml.match(/<(item|entry)[\s>][\s\S]*?<\/(item|entry)>/g) ?? []) {
        const title = block.match(/<title[^>]*>([\s\S]*?)<\/title>/);
        const text = title ? title[1].replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, '$1').replace(/<[^>]+>/g, '').trim() : '';
        if (text) titles.push(text);
        const date = block.match(/<(pubDate|updated|published|dc:date)[^>]*>([\s\S]*?)<\/\1>/);
        const at = date ? Date.parse(date[2].replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, '$1').trim()) : NaN;
        if (!Number.isNaN(at) && (newest === null || at > newest)) newest = at;
    }
    return { titles, newest };
}

async function check(feed, allowed) {
    const result = { url: feed.url, title: feed.title, topic: feed.topic ?? 'main', ok: false, notes: [] };
    const started = Date.now();
    try {
        let url = feed.url;
        let answer;
        for (let hop = 0; ; hop += 1) {
            if (!url.startsWith('https://')) throw new Error(`not https: ${url}`);
            const host = new URL(url).host;
            if (!allowed.has(host)) result.notes.push(`host ${host} is not in net: rights`);
            answer = await fetch(url, {
                redirect: 'manual',
                headers: { 'User-Agent': USER_AGENT },
                signal: AbortSignal.timeout(TIMEOUT_MS),
            });
            if (answer.status < 300 || answer.status >= 400) break;
            const location = answer.headers.get('location');
            if (!location || hop >= MAX_REDIRECTS) throw new Error(`redirect ${answer.status} without an end`);
            url = new URL(location, url).href;
            result.notes.push(`redirects to ${url}`);
        }
        if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
        const body = await answer.text();
        const bytes = Buffer.byteLength(body);
        result.kb = Math.round(bytes / 1024);
        if (bytes > MAX_BYTES) throw new Error(`${result.kb} KB, over the gateway's 1 MB`);
        if (!/<(rss|feed|rdf:RDF)[\s>]/.test(body.slice(0, 4096))) throw new Error('not RSS or Atom');
        // The gateway reads every answer as UTF-8: a feed in another encoding would be read as broken letters.
        const declared = body.slice(0, 200).match(/<\?xml[^>]*encoding=["']([^"']+)/i);
        if ((declared && !/^utf-?8$/i.test(declared[1])) || body.includes('\uFFFD')) throw new Error(`not UTF-8${declared ? ` (${declared[1]})` : ''}`);
        const { titles, newest } = parse(body);
        if (titles.length === 0) throw new Error('no titled items');
        result.items = titles.length;
        result.first = titles[0].slice(0, 80);
        if (newest !== null) {
            result.ageHours = Math.round((Date.now() - newest) / 3_600_000);
            if (result.ageHours > STALE_DAYS * 24) result.notes.push(`stale: newest item ${Math.round(result.ageHours / 24)} days old`);
        } else {
            result.notes.push('items carry no dates');
        }
        if (bytes > BIG_BYTES) result.notes.push(`big: ${result.kb} KB`);
        result.ok = true;
    } catch (error) {
        result.error = error.name === 'TimeoutError' ? `no answer in ${TIMEOUT_MS / 1000} s` : error.message;
    }
    result.ms = Date.now() - started;
    return result;
}

async function pool(tasks, size) {
    const results = new Array(tasks.length);
    let next = 0;
    await Promise.all(
        Array.from({ length: size }, async () => {
            while (next < tasks.length) {
                const index = next++;
                results[index] = await tasks[index]();
            }
        }),
    );
    return results;
}

const args = process.argv.slice(2);
const json = args.includes('--json');
const wanted = args.filter((arg) => !arg.startsWith('--'));
const lists = await catalog();
const allowed = allowedHosts();
const names = wanted.length > 0 ? wanted : Object.keys(lists);
const unknown = names.filter((name) => !lists[name]);
if (unknown.length > 0) {
    console.error(`no such list: ${unknown.join(', ')} (known: ${Object.keys(lists).join(', ')})`);
    process.exit(2);
}
const jobs = names.flatMap((name) => lists[name].map((feed) => ({ name, feed })));
const results = await pool(
    jobs.map(({ name, feed }) => async () => ({ list: name, ...(await check(feed, allowed)) })),
    PARALLEL,
);

let failed = false;
const report = {};
for (const name of names) {
    const mine = results.filter((result) => result.list === name);
    const deadMain = mine.filter((result) => !result.ok && result.topic === 'main');
    if (deadMain.length > 0) failed = true;
    report[name] = mine;
    if (json) continue;
    const dead = mine.filter((result) => !result.ok).length;
    console.log(`\n${name}: ${mine.length - dead}/${mine.length} alive${deadMain.length ? `, ${deadMain.length} main dead` : ''}`);
    for (const result of mine) {
        const state = result.ok ? `ok   ${String(result.items).padStart(3)} items ${String(result.kb).padStart(4)} KB` : `DEAD ${result.error}`;
        const age = result.ageHours !== undefined ? ` ${result.ageHours}h` : '';
        console.log(`  ${state}${age}  [${result.topic}] ${result.title}  ${result.url}`);
        for (const note of result.notes) console.log(`        ${note}`);
    }
}
if (json) console.log(JSON.stringify(report, null, 2));
process.exit(failed ? 1 : 0);
