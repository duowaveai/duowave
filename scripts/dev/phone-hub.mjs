#!/usr/bin/env node
// A throwaway hub to try a phone's app with: the live talk, the list of voices, everything of «Voice». It needs no key and
// no money, and no word leaves this computer: pretend-voice.mjs beside it stands in for the clouds, and every other request
// goes to a closed port.
//
//   cargo build -p duowave --features pc
//   node scripts/dev/phone-hub.mjs up                  # until Ctrl-C
//   node scripts/dev/phone-hub.mjs line                # in another terminal: a new line that binds a phone
//   curl http://127.0.0.1:7970/scene/usual             # what is said in a call, the scenes are at http://127.0.0.1:7970
//
// The home is set up at its first start: OpenAI hears, speaks and holds the live talk, a pretend model thinks. Options:
//
//   --dir <folder>      where the home is kept, by default in the system's temporary folder; without it nothing is left of it
//   --program <file>    the debug gateway, by default the one cargo has built
//   --port <port>       the hub's (7980), phones come to the next one; --speech <port>: the pretend service's (7970)
//   --language en       the home's language, `ru` by default
//   --quiet             the pretend voice is turned down
//   --agent             a pretend agent takes the tasks (pretend-agent.mjs, at the port after the pretend service's). Give it
//                       any: the home asks whether to work in a folder it found by itself. There are three folders, each
//                       is asked about once, and a new start asks about all of them again
//
// The line is written into `<folder>/line.txt`, for its owner's eyes alone, and is never printed: whoever has it is let into
// the home. It is good for 15 minutes and one phone. The password of the home («Проба») is in `<folder>/password.txt`.
import { execFileSync, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { constants, existsSync, openSync } from 'node:fs';
import { copyFile, mkdir, open, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { start as startAgent } from './pretend-agent.mjs';
import { start } from './pretend-voice.mjs';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const option = (name, fallback) => {
    const at = args.indexOf(`--${name}`);
    return at >= 0 && args[at + 1] ? args[at + 1] : fallback;
};
const PORT = Number(option('port', '7980'));
const SPEECH = Number(option('speech', '7970'));
const DIR = resolve(option('dir', join(tmpdir(), 'duowave-phone-hub')));
const LANGUAGE = option('language', 'ru');
const HUB = `http://127.0.0.1:${PORT}`;
const CLOUDS = `http://127.0.0.1:${SPEECH}`;
const NAME = 'Проба';

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

let token = null;

async function ask(method, path, body) {
    const headers = { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) };
    const answer = await fetch(`${HUB}${path}`, { method, headers, body: body && JSON.stringify(body) });
    const got = await answer.json().catch(() => ({}));
    if (!answer.ok) throw new Error(`${method} ${path}: ${answer.status} ${typeof got.message === 'string' ? got.message : ''}`);
    return got.message ?? got;
}

/** A file for its owner alone. */
async function keep(name, words) {
    const file = await open(join(DIR, name), 'w', 0o600);
    await file.writeFile(words);
    await file.close();
    return join(DIR, name);
}

/** True: the home has just been made. */
async function signIn() {
    const at = join(DIR, 'password.txt');
    if (!existsSync(at)) await keep('password.txt', `trial-${randomBytes(12).toString('hex')}`);
    const person = { name: NAME, password: await readFile(at, 'utf8') };
    const made = await ask('POST', '/api/v1/auth/setup', person).catch(() => null);
    token = (made ?? (await ask('POST', '/api/v1/auth/login', person))).token;
    return !!made;
}

/** OpenAI hears, speaks and holds the live talk, a pretend model thinks. */
async function setUp() {
    await ask('PUT', '/api/v1/speech/choices/key/openai', { part: 'voice', key: 'sk-pretend' });
    await ask('PUT', '/api/v1/speech/choices', { part: 'voice', id: 'openai:marin', both: true });
    await ask('PUT', '/api/v1/speech/choices', { part: 'live', on: true, group: 'openai' });
    const model = { preset: 'custom-openai', title: 'Pretend', baseUrl: `${CLOUDS}/llm/v1`, key: 'pretend' };
    const { id } = await ask('POST', '/api/v1/brain/providers', model);
    const pick = { provider: id, model: 'pretend-1' };
    await ask('PUT', '/api/v1/brain/choice', { fast: pick, smart: pick });
}

/** The folders the pretend agent asks for. They have git and lie beside the home: it works in none of its own. */
const FOLDERS = ['recipes', 'garden', 'travel'];

async function makeFolders() {
    const { folders } = await ask('GET', '/api/v1/work-folders');
    for (const name of FOLDERS.filter((one) => !folders.some((kept) => kept.name === one))) {
        const path = join(`${DIR}-folders`, name);
        const git = (...words) => execFileSync('git', ['-C', path, ...words], { env: { ...process.env, HOME: join(DIR, 'me') } });
        await mkdir(path, { recursive: true });
        await writeFile(join(path, 'README.md'), `# ${name}\n`);
        git('init', '-q');
        git('config', 'user.name', 'probe');
        git('config', 'user.email', 'probe@localhost');
        git('add', '.');
        git('commit', '-qm', 'start', '--allow-empty');
        await ask('POST', '/api/v1/work-folders', { path, name });
    }
}

/** Stands in for Claude Code, who works in the folders: it answers what the hub asks and adds a line to a file. */
const CLAUDE = `#!/bin/sh
case "$1" in
--version) echo '2.1.302 (Claude Code)' ;;
auth) echo '{"authMethod":"claude.ai"}' ;;
*)
    cat >/dev/null
    echo '{"type":"system","subtype":"init","session_id":"pretend","apiKeySource":"none"}'
    sleep 5
    date >>notes.md
    echo '{"type":"result","subtype":"success","is_error":false,"result":"${LANGUAGE === 'ru' ? 'Добавила строку в notes.md.' : 'One line is added to notes.md.'}","session_id":"pretend","total_cost_usd":0}'
    ;;
esac
`;

async function linkAgent(agent) {
    const path = join(DIR, 'claude');
    await writeFile(path, CLAUDE, { mode: 0o755 });
    await ask('PUT', '/api/v1/harnesses/claude-code', { path, auth: 'terminal' });
    const { link, snippet } = await ask('POST', '/api/v1/agent-links', { address: agent.address, key: 'pretend' });
    await ask('PUT', `/api/v1/agent-links/${link.id}/takes`, { on: true });
    agent.calls(snippet);
}

async function line() {
    const { line: words, paths = [] } = await ask('POST', '/api/v1/helpers/dial/key', {});
    if (!words) throw new Error('the hub gives no line: this computer has no address in a home network');
    return `${await keep('line.txt', `${words}\n`)} (${paths.map((path) => path.addr).join(', ')})`;
}

async function up() {
    const built = join(process.env.CARGO_TARGET_DIR ?? join(REPO, 'target'), 'debug/duowave');
    for (const folder of ['me', 'files', 'state']) await mkdir(join(DIR, folder), { recursive: true, mode: 0o700 });
    // A copy: a build may put another one in its place while this one runs. On a Mac it takes no room.
    const program = join(DIR, 'duowave');
    await copyFile(option('program', built), program, constants.COPYFILE_FICLONE);
    const clouds = await start({ port: SPEECH, quiet: args.includes('--quiet') });
    const log = openSync(join(DIR, 'hub.log'), 'a', 0o600);
    const nowhere = 'http://127.0.0.1:9';
    const begin = () => spawn(program, [], {
        cwd: join(REPO, 'gateway'),
        stdio: ['ignore', log, log],
        env: {
            PATH: process.env.PATH,
            TMPDIR: tmpdir(),
            HOME: join(DIR, 'me'),
            DUOWAVE_SYSTEM_LANGUAGE: LANGUAGE,
            DATA_DIR: DIR,
            STATE_DIR: join(DIR, 'state'),
            HOME_FILES: join(DIR, 'files'),
            SECRETS_KEY_PLACE: 'file',
            PORT: String(PORT),
            LINK_PORT: String(PORT + 1),
            // It looks for no speaker in the home network and for no program that works on this computer.
            DUOWAVE_PRETEND: 'turbo',
            DUOWAVE_PRETEND_ADDRESS: '10.77.0.1',
            WORK_SYSTEMS_POLL: '0',
            WORK_SYSTEMS_FIND: '0',
            DUOWAVE_PRETEND_SPEECH: CLOUDS,
            ASR_BASE_URL: `${CLOUDS}/own/v1`,
            TTS_OWN_URL: `${CLOUDS}/own/v1`,
            HTTPS_PROXY: nowhere,
            HTTP_PROXY: nowhere,
            NO_PROXY: 'localhost,127.0.0.1',
        },
    });
    let hub = null;
    const stop = () => hub?.kill('SIGTERM');
    const over = (code) => {
        console.log(`the hub is stopped${code ? ` (${code}, see ${join(DIR, 'hub.log')})` : ''}`);
        process.exit(code ?? 0);
    };
    const run = async () => {
        hub = begin().on('exit', over);
        while (!(await fetch(`${HUB}/health`).catch(() => null))?.ok) await sleep(200);
        return signIn();
    };
    process.on('SIGINT', stop);
    process.on('SIGTERM', stop);
    process.on('exit', stop);
    if (await run()) await setUp();
    if (args.includes('--agent')) {
        const agent = await startAgent({ port: SPEECH + 1, language: LANGUAGE, folders: FOLDERS });
        await makeFolders();
        // That the home found a folder by itself is no request's to say: the mark is put into its base between two runs.
        const gone = new Promise((done) => hub.off('exit', over).once('exit', done));
        stop();
        await gone;
        execFileSync('sh', [join(REPO, 'scripts/dev/home-questions-check.sh'), 'again', DIR]);
        await run();
        await linkAgent(agent);
        console.log('The pretend agent takes the tasks: give it any, and the home asks about a folder.');
    }
    console.log(`The hub: ${HUB}, phones come to port ${PORT + 1}. Its home: ${DIR}`);
    console.log(`The line for a phone, good for 15 minutes: ${await line()}`);
    console.log(`The scenes of a call: ${CLOUDS}. Ctrl-C stops everything.`);
}

const what = args[0];
if (what === 'up') await up();
else if (what === 'line') {
    await signIn();
    console.log(await line());
} else console.log('phone-hub.mjs up | line, see the beginning of the file');
