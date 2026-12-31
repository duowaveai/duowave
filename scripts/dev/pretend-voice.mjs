#!/usr/bin/env node
// Pretend speech clouds for hand runs of a gateway: one program that stands in for OpenAI, ElevenLabs and the rest, so that
// a live talk, a cloud's voice and a cloud's hearing are tried on a phone and in the panel with no key, no money and no
// word going out. Any key is taken, but for one with `wrong` in it.
//
//   node scripts/dev/pretend-voice.mjs                 # http://127.0.0.1:7970, the scenes are at the address itself
//   node scripts/dev/pretend-voice.mjs --port 7971 --quiet
//
// A debug build of a gateway asks it instead of the clouds while this variable names it (asked_at in
// crates/duowave-speech/src/services/cards.rs), every request with the cloud's host in its path:
//
//   DUOWAVE_PRETEND_SPEECH=http://127.0.0.1:7970
//
// scripts/dev/phone-hub.mjs starts both, with a home that is set up and a line for a phone.
//
// What it does:
//   - OpenAI's live talk, as openai_live.rs asks for it. It hears nobody: a scene says what the person said and what comes
//     of it. `curl http://127.0.0.1:7970/scene/usual` plays one now, or as soon as a call begins.
//   - The voices of OpenAI and ElevenLabs, and of any server with /audio/speech. On a Mac they are said by its own voice
//     (`say`), a little higher or lower for each name; elsewhere it is a hum. `--quiet` turns it down.
//   - Hearing by /audio/transcriptions (OpenAI, OpenRouter, Groq, Mistral): the words are always the ones `/heard` was given.
//   - A model for «Thinking» at /llm/v1 that answers with one of a few phrases.
// Gemini and Soniox take a key here and nothing more.
import { execFile } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

/** The live voice and OpenAI's: 24 kHz, 16-bit, mono. */
const RATE = 24_000;
/** A piece of the live voice, and how soon the next one goes: four times faster than it is said. */
const PIECE = RATE / 10;
const PACE_MS = 25;

const SCENES = {
    usual: 'The live model answers by itself, in two sentences',
    long: 'It tells a story of half a minute: press on the phone, or play «over»',
    over: 'The person speaks over it: the story stops',
    duowave: 'A request goes to DuoWave, and its answer is said in the live voice',
    moment: 'The same, but the live model says a word of its own first',
    tv: 'Words that come to nothing: a television',
    break: 'The line breaks: the call goes on with the usual ear and voice',
    'no-live': 'The service takes no call, there were too many. Until «back»',
    'no-key': 'It does not take the key. Until «back»',
    back: 'Calls are taken again',
};

const WORDS = {
    ru: {
        usual: ['Расскажи что-нибудь хорошее.', 'Сегодня в саду зацвели пионы. А соседский кот наконец подружился с собакой.'],
        long: [
            'Расскажи сказку.',
            'Жил-был на краю леса старый мельник. Была у него мельница, которая молола не муку, а облака. ' +
                'Каждое утро он засыпал в неё туман с реки. К полудню над полем уже плыли белые барашки. ' +
                'Однажды к мельнику пришла девочка и попросила облако в форме кита. ' +
                'Мельник долго думал, а потом насыпал тумана вдвое больше обычного. ' +
                'Мельница заскрипела, и над лесом медленно поднялся огромный белый кит. ' +
                'Он проплыл над деревней, махнул хвостом и ушёл к морю. ' +
                'С тех пор девочка каждое лето ждёт его на берегу.',
        ],
        over: ['Стой, хватит.', 'Хорошо, остановилась.'],
        duowave: ['Что посадить на балконе?'],
        moment: ['Что посадить на балконе?', 'Сейчас узнаю, минутку.'],
        tv: ['А теперь о погоде на завтра'],
        heard: 'Который час?',
        answers: [
            [/балкон/i, 'На балконе хорошо растут петунии, бархатцы и базилик. Поливайте их вечером.'],
            [/./, 'Это отвечает DuoWave. Думает за неё притворная модель, она знает только про цветы на балконе.'],
        ],
    },
    en: {
        usual: ['Tell me something nice.', 'The peonies came out in the garden today. And the cat next door has made friends with the dog.'],
        long: [
            'Tell me a story.',
            'At the edge of a forest there lived an old miller. His mill ground no flour, it ground clouds. ' +
                'Every morning he filled it with mist from the river. By noon there were small white sheep over the field. ' +
                'One day a girl came to him and asked for a cloud like a whale. ' +
                'The miller thought for a long time, and then he poured in twice as much mist as ever. ' +
                'The mill creaked, and a huge white whale rose slowly over the forest. ' +
                'It swam over the village, waved its tail and went off to the sea. ' +
                'Every summer since then the girl waits for it on the shore.',
        ],
        over: ['Stop, that is enough.', 'All right, I have stopped.'],
        duowave: ['What should I plant on the balcony?'],
        moment: ['What should I plant on the balcony?', 'Let me find that out for you.'],
        tv: ['And now the weather for tomorrow'],
        heard: 'What time is it?',
        answers: [
            [/balcony/i, 'Petunias, marigolds and basil grow well on a balcony. Water them in the evening.'],
            [/./, 'This is DuoWave. A pretend model thinks for it, and it knows only of flowers on a balcony.'],
        ],
    },
};

const state = {
    /** The scene that waits for a call. */
    waits: null,
    /** What a new call is answered with instead of being taken: `no-live` or `no-key`. */
    refuses: null,
    /** What the hearing by /audio/transcriptions hears; none: the language's own phrase. */
    heard: null,
    /** The live lines, the newest last. */
    lines: [],
    /** What was asked, the newest last: for a look at what a gateway sends. */
    asked: [],
    quiet: false,
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const isRussian = (text) => /[а-яё]/i.test(text);
const languageOf = (text) => (isRussian(text) ? 'ru' : 'en');
const wordsOf = (language) => WORDS[language] ?? WORDS.en;

// ───────── The voice ─────────

const said = new Map();

/** A text's sound at `RATE`, said by the computer's own voice. Kept: a scene is played many times. */
function voiced(text, voice = '') {
    const place = `${voice}\n${state.quiet}\n${text}`;
    if (!said.has(place)) said.set(place, spoken(text, voice).catch(() => hum(text)));
    return said.get(place);
}

async function spoken(text, voice) {
    if (process.platform !== 'darwin') return hum(text);
    const folder = await mkdtemp(join(tmpdir(), 'pretend-voice-'));
    try {
        const file = join(folder, 'said.wav');
        const by = isRussian(text) ? 'Milena' : 'Samantha';
        const how = ['-v', by, '-o', file, '--file-format=WAVE', `--data-format=LEI16@${RATE}`, text];
        await new Promise((resolve, reject) => execFile('/usr/bin/say', how, (why) => (why ? reject(why) : resolve())));
        const bytes = await readFile(file);
        const data = bytes.indexOf('data', 12, 'latin1') + 8;
        const pcm = new Int16Array(bytes.buffer.slice(bytes.byteOffset + data, bytes.byteOffset + bytes.length - ((bytes.length - data) % 2)));
        if (!pcm.length) return hum(text);
        return tuned(pcm, voice);
    } finally {
        await rm(folder, { recursive: true, force: true });
    }
}

/** Higher or lower by the voice's name, so that a choice is heard, and quieter when asked. */
function tuned(pcm, voice) {
    const step = voice ? 0.88 + (createHash('sha1').update(voice).digest()[0] / 255) * 0.28 : 1;
    const loud = state.quiet ? 0.15 : 0.7;
    return Int16Array.from({ length: Math.floor(pcm.length / step) }, (_, at) => (pcm[Math.floor(at * step)] ?? 0) * loud);
}

/** For a computer that cannot speak: 65 ms a letter, a pause for every space. */
function hum(text) {
    const letter = Math.round(RATE * 0.065);
    const loud = state.quiet ? 1_500 : 6_000;
    const pcm = new Int16Array(text.length * letter);
    [...text].forEach((one, at) => {
        if (/\s/.test(one)) return;
        for (let n = 0; n < letter; n += 1) pcm[at * letter + n] = Math.sin((2 * Math.PI * 180 * n) / RATE) * loud;
    });
    return pcm;
}

const written = (pcm) => Buffer.from(pcm.buffer, pcm.byteOffset, pcm.byteLength).toString('base64');

function wav(pcm) {
    const head = Buffer.alloc(44);
    head.write('RIFF', 0, 'latin1');
    head.writeUInt32LE(36 + pcm.byteLength, 4);
    head.write('WAVEfmt ', 8, 'latin1');
    head.writeUInt32LE(16, 16);
    head.writeUInt16LE(1, 20);
    head.writeUInt16LE(1, 22);
    head.writeUInt32LE(RATE, 24);
    head.writeUInt32LE(RATE * 2, 28);
    head.writeUInt16LE(2, 32);
    head.writeUInt16LE(16, 34);
    head.write('data', 36, 'latin1');
    head.writeUInt32LE(pcm.byteLength, 40);
    return Buffer.concat([head, Buffer.from(pcm.buffer, pcm.byteOffset, pcm.byteLength)]);
}

// ───────── A WebSocket's end, as much of it as is needed here ─────────

class Socket {
    constructor(request, socket, heard, over) {
        const key = `${request.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`;
        const accepted = createHash('sha1').update(key).digest('base64');
        socket.write(
            `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accepted}\r\n\r\n`,
        );
        Object.assign(this, { socket, heard, over, held: Buffer.alloc(0), parts: [], open: true });
        socket.on('data', (piece) => this.read(piece));
        socket.on('error', () => this.gone());
        socket.on('close', () => this.gone());
    }

    gone() {
        if (!this.open) return;
        this.open = false;
        this.over?.();
    }

    read(piece) {
        this.held = Buffer.concat([this.held, piece]);
        while (this.held.length >= 2) {
            const [first, second] = this.held;
            let [size, at] = [second & 0x7f, 2];
            if (size === 126) [size, at] = [this.held.length >= 4 ? this.held.readUInt16BE(2) : Infinity, 4];
            else if (size === 127) [size, at] = [this.held.length >= 10 ? Number(this.held.readBigUInt64BE(2)) : Infinity, 10];
            const mask = second & 0x80 ? 4 : 0;
            if (this.held.length < at + mask + size) return;
            const body = Buffer.from(this.held.subarray(at + mask, at + mask + size));
            if (mask) for (let n = 0; n < size; n += 1) body[n] ^= this.held[at + (n % 4)];
            this.held = this.held.subarray(at + mask + size);
            this.frame(first & 0x0f, !!(first & 0x80), body);
        }
    }

    frame(kind, last, body) {
        if (kind === 8) return this.close();
        if (kind === 9) return this.write(10, body);
        if (kind === 10) return undefined;
        this.parts.push(body);
        if (!last) return undefined;
        const whole = Buffer.concat(this.parts.splice(0)).toString('utf8');
        try {
            this.heard(JSON.parse(whole));
        } catch (why) {
            console.error('a message was not understood:', why.message);
        }
        return undefined;
    }

    write(kind, body) {
        if (!this.open || this.socket.destroyed) return;
        const size = body.length;
        const head = size < 126 ? Buffer.from([0x80 | kind, size]) : size < 65_536 ? Buffer.alloc(4) : Buffer.alloc(10);
        if (size >= 126) {
            head[0] = 0x80 | kind;
            head[1] = size < 65_536 ? 126 : 127;
            if (size < 65_536) head.writeUInt16BE(size, 2);
            else head.writeBigUInt64BE(BigInt(size), 2);
        }
        this.socket.write(Buffer.concat([head, body]));
    }

    send(message) {
        this.write(1, Buffer.from(JSON.stringify(message)));
    }

    close() {
        this.write(8, Buffer.from([0x03, 0xe8]));
        this.socket.end();
        this.gone();
    }

    /** As a line that is lost: with no word of it. */
    cut() {
        this.socket.destroy();
        this.gone();
    }
}

// ───────── OpenAI's live talk ─────────

class LiveLine {
    constructor(request, socket) {
        this.line = new Socket(
            request,
            socket,
            (message) => this.told(message),
            () => {
                this.hush();
                state.lines = state.lines.filter((one) => one !== this);
            },
        );
        Object.assign(this, { began: Date.now(), language: 'en', voice: '', turn: 0, asks: 0, heardMs: 0, loudest: 0, spokeMs: 0 });
        /** What it was told: DuoWave's answers, what it is only to know, how often it was hushed. */
        Object.assign(this, { answers: [], knows: [], hushed: 0, scene: null, mouth: Promise.resolve() });
        state.lines.push(this);
    }

    view() {
        const { language, voice, heardMs, loudest, spokeMs, answers, knows, hushed, scene } = this;
        const dbfs = loudest ? Math.round(20 * Math.log10(loudest / 32_768)) : null;
        return { seconds: Math.round((Date.now() - this.began) / 1000), language, voice, scene, heardMs: Math.round(heardMs), loudestDbfs: dbfs, spokeMs, answers, knows, hushed };
    }

    told(message) {
        switch (message.type) {
            case 'session.start': {
                const { instructions = '', audio } = message.session;
                this.language = /Language: speak Russian/.test(instructions) ? 'ru' : 'en';
                this.voice = audio?.output?.voice ?? '';
                this.line.send({ type: 'session.started', session: { id: `s-${randomBytes(4).toString('hex')}`, expires_at: Math.floor(Date.now() / 1000) + 3_600 } });
                if (state.waits) setTimeout(() => this.play(state.waits), 700);
                break;
            }
            case 'session.input_audio.append': {
                const sound = Buffer.from(message.audio, 'base64');
                for (let at = 0; at + 1 < sound.length; at += 2) this.loudest = Math.max(this.loudest, Math.abs(sound.readInt16LE(at)));
                this.heardMs += sound.length / 2 / (RATE / 1000);
                break;
            }
            case 'session.commentary.append':
                this.answers.push(message.content);
                this.says(message.content);
                break;
            case 'session.thinking.append':
                this.knows.push(message.content);
                break;
            case 'session.instructions.append':
                this.hushed += 1;
                this.hush();
                break;
            case 'session.close':
                this.line.send({ type: 'session.closed', reason: 'client' });
                this.line.close();
                break;
        }
    }

    /** What it was saying and was going to say is dropped. */
    hush() {
        this.turn += 1;
        this.mouth = Promise.resolve();
    }

    says(text) {
        const turn = this.turn;
        this.mouth = this.mouth.then(() => this.speak(text, turn));
        return this.mouth;
    }

    async speak(text, turn) {
        const pcm = await voiced(text, this.voice);
        const words = text.match(/\S+\s*/g) ?? [];
        const count = Math.ceil(pcm.length / PIECE);
        let told = 0;
        for (let at = 0; at < count; at += 1) {
            if (turn !== this.turn || !this.line.open) return;
            const until = Math.ceil((words.length * (at + 1)) / count);
            // The words of the next phrase follow with a space of their own, as OpenAI writes them.
            if (until > told) this.line.send({ type: 'session.output_transcript.delta', delta: words.slice(told, until).join('') + (until === words.length ? ' ' : '') });
            told = until;
            this.line.send({ type: 'session.output_audio.delta', delta: written(pcm.subarray(at * PIECE, (at + 1) * PIECE)) });
            this.spokeMs += 100;
            await sleep(PACE_MS);
        }
    }

    /** The person's words, as fast as people speak. */
    async hears(text) {
        for (const word of text.match(/\S+\s*/g) ?? []) {
            await sleep(220);
            const end = Math.round(this.heardMs);
            this.line.send({ type: 'session.input_transcript.delta', delta: ` ${word.trim()}`, start_ms: Math.max(0, end - 200), end_ms: end });
        }
    }

    asksDuowave() {
        this.asks += 1;
        const id = `item_${this.asks}`;
        this.line.send({ type: 'session.delegation.created', offset_ms: Math.round(this.heardMs) + 50, delegation: { id, type: 'delegation', target: 'client' } });
    }

    async play(scene) {
        const [person, answer] = wordsOf(this.language)[scene] ?? [];
        [this.scene, state.waits] = [scene, null];
        if (scene === 'break') return this.line.cut();
        if (scene === 'over') this.hush();
        await this.hears(person);
        await sleep(400);
        if (scene === 'moment') {
            await this.says(answer);
            return this.asksDuowave();
        }
        if (scene === 'duowave') return this.asksDuowave();
        return answer && this.says(answer);
    }
}

// ───────── OpenAI's voice, by its Realtime API: a text read aloud ─────────

function readAloud(request, socket) {
    const line = new Socket(request, socket, async (message) => {
        if (message.type !== 'response.create') return;
        const { instructions, audio } = message.response;
        const text = JSON.parse(instructions.slice(instructions.lastIndexOf('\n\n{'))).response_text;
        note('voice', { voice: audio.output.voice, text });
        const pcm = await voiced(text, audio.output.voice);
        for (let at = 0; at < pcm.length; at += PIECE * 2) line.send({ type: 'response.output_audio.delta', delta: written(pcm.subarray(at, at + PIECE * 2)) });
        line.send({ type: 'response.output_audio_transcript.done', transcript: text });
        line.send({ type: 'response.done', response: { status: 'completed' } });
    });
}

// ───────── Everything that is one request ─────────

/** Enough of them for a search and filters to be of use. */
const ELEVEN = ['Alice', 'Aria', 'Bella', 'Brian', 'Callum', 'Charlie', 'Charlotte', 'Chris', 'Clara', 'Daniel', 'Elena', 'Emil', 'Eric', 'Finn', 'George', 'Grace', 'Hugo', 'Irina', 'Jessica', 'Karl', 'Laura', 'Liam', 'Lily', 'Marcus', 'Maria', 'Matilda', 'Nadia', 'Nina', 'Oleg', 'Otto', 'Paula', 'Rachel', 'River', 'Roger', 'Rosa', 'Sarah', 'Sofia', 'Stefan', 'Vera', 'Will'];
const MEN = new Set(['Brian', 'Callum', 'Charlie', 'Chris', 'Daniel', 'Emil', 'Eric', 'Finn', 'George', 'Hugo', 'Karl', 'Liam', 'Marcus', 'Oleg', 'Otto', 'Roger', 'Stefan', 'Will']);
const ABOUT = ['Calm and low, for stories', 'Bright and quick', 'Warm, as a friend', 'Clear, for the news', 'Soft, for the evening', 'Deep and slow'];
const elevenVoices = () =>
    ELEVEN.map((name, at) => ({ voice_id: `pretend${name}`, name, labels: { gender: MEN.has(name) ? 'male' : 'female' }, description: ABOUT[at % ABOUT.length] }));

const KEYED = [
    'api.openai.com/v1/models',
    'openrouter.ai/api/v1/key',
    'generativelanguage.googleapis.com/v1beta/models',
    'api.soniox.com/v1/tts-models',
    'api.groq.com/openai/v1/models',
    'api.mistral.ai/v1/models',
    'api.elevenlabs.io/v2/voices',
];

function note(what, more) {
    state.asked.push({ at: new Date().toISOString(), what, ...more });
    state.asked.splice(0, Math.max(0, state.asked.length - 50));
}

const wrongKey = (request) => /wrong/i.test(`${request.headers.authorization} ${request.headers['xi-api-key']} ${request.headers['x-goog-api-key']}`);

async function bodyOf(request) {
    const pieces = [];
    for await (const piece of request) pieces.push(piece);
    return Buffer.concat(pieces);
}

/** One of the model's few answers, whole or piece by piece. */
async function thinks(asked, answer) {
    const last = asked.messages?.findLast((one) => one.role === 'user')?.content ?? '';
    const words = typeof last === 'string' ? last : last.map((part) => part.text ?? '').join(' ');
    const [, text] = wordsOf(languageOf(words)).answers.find(([about]) => about.test(words)) ?? WORDS.en.answers.at(-1);
    note('model', { words: words.slice(-200), text });
    const chunk = (more) => ({ id: 'pretend', object: 'chat.completion.chunk', model: asked.model, choices: [{ index: 0, finish_reason: null, ...more }] });
    if (!asked.stream) {
        const whole = { id: 'pretend', object: 'chat.completion', model: asked.model, choices: [{ index: 0, finish_reason: 'stop', message: { role: 'assistant', content: text } }] };
        return json(answer, 200, whole);
    }
    answer.writeHead(200, { 'content-type': 'text/event-stream' });
    await sleep(600);
    for (const word of text.match(/\S+\s*/g)) {
        answer.write(`data: ${JSON.stringify(chunk({ delta: { role: 'assistant', content: word } }))}\n\n`);
        await sleep(30);
    }
    answer.write(`data: ${JSON.stringify(chunk({ delta: {}, finish_reason: 'stop' }))}\n\n`);
    return answer.end('data: [DONE]\n\n');
}

function json(answer, status, body) {
    answer.writeHead(status, { 'content-type': 'application/json' });
    answer.end(JSON.stringify(body));
}

function sound(answer, pcm) {
    answer.writeHead(200, { 'content-type': 'audio/wav' });
    answer.end(wav(pcm));
}

/** Plays a scene now, or as soon as a call begins. What came of it, in words. */
export function play(scene) {
    if (!(scene in SCENES)) return `there is no scene «${scene}», there are: ${Object.keys(SCENES).join(', ')}`;
    if (scene === 'back') {
        [state.refuses, state.waits] = [null, null];
        return 'calls are taken';
    }
    if (scene.startsWith('no-')) {
        state.refuses = scene;
        return 'the next calls are refused until «back»';
    }
    const line = state.lines.at(-1);
    if (line) {
        line.play(scene).catch((why) => console.error(why));
        return `${scene} is played`;
    }
    if (scene === 'break') return 'there is no call to break';
    state.waits = scene;
    return `${scene} is played when a call begins`;
}

const view = () => ({ waits: state.waits, refuses: state.refuses, heard: state.heard, calls: state.lines.map((line) => line.view()), asked: state.asked });

async function answers(request, answer) {
    const { pathname, searchParams } = new URL(request.url, 'http://pretend');
    const body = await bodyOf(request);
    const asked = () => JSON.parse(body.toString('utf8'));
    if (pathname === '/') return page(answer);
    if (pathname === '/state') return json(answer, 200, view());
    if (pathname.startsWith('/scene/')) {
        answer.writeHead(200, { 'content-type': 'text/plain; charset=utf-8' });
        return answer.end(`${play(pathname.slice('/scene/'.length))}\n`);
    }
    if (pathname === '/heard') {
        state.heard = searchParams.get('words') || body.toString('utf8') || null;
        return json(answer, 200, { heard: state.heard });
    }
    if (pathname === '/llm/v1/chat/completions') return thinks(asked(), answer);
    if (pathname === '/llm/v1/models') return json(answer, 200, { data: [{ id: 'pretend-1' }] });

    if (wrongKey(request)) return json(answer, 401, { error: { code: 'invalid_api_key', message: 'Incorrect API key provided.' }, detail: { status: 'invalid_api_key', message: 'Invalid API key' } });
    const place = pathname.slice(1);
    if (place === 'api.elevenlabs.io/v2/voices') return json(answer, 200, { voices: elevenVoices() });
    if (KEYED.includes(place) || /\/(models|health)$/.test(place)) return json(answer, 200, { data: [], models: [] });
    if (place.endsWith('/audio/transcriptions')) {
        const text = state.heard ?? wordsOf(/name="language"\r\n\r\nen/.test(body.toString('latin1')) ? 'en' : 'ru').heard;
        note('hearing', { by: place, bytes: body.length, text });
        return json(answer, 200, { text });
    }
    if (place.endsWith('/audio/speech')) {
        const { input, voice } = asked();
        note('voice', { by: place, voice, text: input });
        return sound(answer, await voiced(input, voice));
    }
    const eleven = /^api\.elevenlabs\.io\/v1\/text-to-speech\/([^/]+)$/.exec(place);
    if (eleven) {
        const { text } = asked();
        note('voice', { by: 'elevenlabs', voice: eleven[1], text });
        return sound(answer, await voiced(text, eleven[1]));
    }
    note('not here', { method: request.method, place });
    return json(answer, 501, { error: { code: 'pretend', message: 'The pretend service does not do this.' } });
}

function page(answer) {
    const buttons = Object.entries(SCENES).map(([id, about]) => `<p><button data-scene="${id}">${id}</button> ${about}</p>`);
    answer.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    answer.end(`<!doctype html><meta name="viewport" content="width=device-width"><title>Pretend voice</title>
<style>body{font:15px system-ui;margin:24px;max-width:760px}button{min-width:92px;font:inherit}pre{white-space:pre-wrap;background:#8882;padding:12px;border-radius:8px}</style>
<h1>Pretend voice</h1>${buttons.join('')}<p id="said"></p><pre id="state"></pre>
<script>
const told = document.getElementById('said'), state = document.getElementById('state');
document.querySelectorAll('button').forEach((one) => one.onclick = async () => { told.textContent = await (await fetch('/scene/' + one.dataset.scene)).text(); });
const look = async () => { state.textContent = JSON.stringify(await (await fetch('/state')).json(), null, 1); };
look(); setInterval(look, 1000);
</script>`);
}

function upgrades(request, socket) {
    const { pathname } = new URL(request.url, 'http://pretend');
    const refuse = (status, error) => {
        const words = JSON.stringify({ error });
        socket.end(`HTTP/1.1 ${status}\r\ncontent-type: application/json\r\ncontent-length: ${Buffer.byteLength(words)}\r\nconnection: close\r\n\r\n${words}`);
    };
    if (wrongKey(request) || (state.refuses === 'no-key' && pathname.endsWith('/live/sessions'))) return refuse('401 Unauthorized', { code: 'invalid_api_key', message: 'Incorrect API key provided.' });
    if (pathname === '/api.openai.com/v1/live/sessions') {
        if (state.refuses) return refuse('429 Too Many Requests', { code: 'rate_limit_exceeded', message: 'Rate limit reached for requests.' });
        return new LiveLine(request, socket);
    }
    if (pathname === '/api.openai.com/v1/realtime') return readAloud(request, socket);
    note('not here', { place: pathname.slice(1) });
    return refuse('501 Not Implemented', { code: 'pretend', message: 'The pretend service does not do this.' });
}

/** Begins to serve on this computer alone. */
export async function start({ port = 7970, quiet = false } = {}) {
    state.quiet = quiet;
    const server = createServer((request, answer) => {
        answers(request, answer).catch((why) => {
            console.error(request.method, request.url.split('?')[0], why);
            if (!answer.headersSent) json(answer, 500, { error: { code: 'pretend', message: String(why) } });
        });
    });
    server.on('upgrade', upgrades);
    await new Promise((resolve, reject) => server.once('error', reject).listen(port, '127.0.0.1', resolve));
    return server;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
    const at = process.argv.indexOf('--port');
    const port = at > 0 ? Number(process.argv[at + 1]) : 7970;
    await start({ port, quiet: process.argv.includes('--quiet') });
    console.log(`DUOWAVE_PRETEND_SPEECH=http://127.0.0.1:${port}\nThe scenes: http://127.0.0.1:${port}`);
}
