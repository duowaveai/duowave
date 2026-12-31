// An agent of the home for a phone's trials: `phone-hub.mjs up --agent` starts it. It can do one thing. Given any task, it
// asks the home to begin a work in a folder the home has found by itself, so on the agent's call the home puts a question
// of its own to the person: «Папку «recipes» я нашла сама. Работать в ней?» (docs/plans/home-questions.md). Then the agent
// says what came of it. Its call waits half a minute, as of any agent connected by hand: a later answer comes into its
// task as words of the home, and it says those.
import { createServer } from 'node:http';

const WORDS = {
    ru: { waits: 'Жду вашего ответа.', own: (words) => `Поняла: «${words}». Работу не начинаю.`, none: 'Работу не начинаю.' },
    en: { waits: 'I wait for your answer.', own: (words) => `Got it: «${words}». I begin nothing.`, none: 'I begin nothing.' },
};

/** Words of the home that came into the task after the agent's call was over. */
const LATER = /^\(The home, about your earlier call of \w+: ([\s\S]*)\)$/;

/**
 * Begins to serve on this computer alone. `folders`: whose turn it is to be asked about, the first first. The result:
 * `calls({ url, token })` tells it where the home is and the key it has there.
 */
export async function start({ port, language, folders }) {
    const words = WORDS[language] ?? WORDS.en;
    let home = null;
    let turn = 0;

    /** A tool of the home. What it answered. */
    async function call(name, args) {
        const headers = { 'content-type': 'application/json', authorization: `Bearer ${home.token}` };
        const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } });
        const { result, error } = await (await fetch(home.url, { method: 'POST', headers, body })).json();
        if (error || result.isError) throw new Error(error?.message ?? result.content[0].text);
        return JSON.parse(result.content[0].text);
    }

    /** What came of a call, for the person: `said` is the home's own words of what it did. */
    function told({ state = '', said, person_said: own }) {
        if (state.startsWith('waits')) return words.waits;
        return own ? words.own(own) : (said ?? words.none);
    }

    async function turnOf(messages) {
        const last = messages.findLast((one) => one.role === 'user').content.trim();
        const later = LATER.exec(last);
        if (later) return told(JSON.parse(later[1]));
        const [task] = /\bdw-\w+/.exec(messages[0].content);
        const folder = folders[turn++ % folders.length];
        return told(await call('work_start', { task: last, folder, from_task: task }));
    }

    async function answers(request, answer) {
        const pieces = [];
        for await (const piece of request) pieces.push(piece);
        if (request.url === '/v1/models') {
            answer.writeHead(200, { 'content-type': 'application/json' });
            return answer.end(JSON.stringify({ data: [{ id: 'pretend-agent' }] }));
        }
        const { messages } = JSON.parse(Buffer.concat(pieces).toString('utf8'));
        answer.writeHead(200, { 'content-type': 'text/event-stream' });
        answer.flushHeaders();
        const text = await turnOf(messages).catch((why) => String(why.message));
        answer.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta: { content: text } }] })}\n\n`);
        return answer.end('data: [DONE]\n\n');
    }

    const server = createServer((request, answer) => {
        answers(request, answer).catch((why) => {
            console.error('the pretend agent:', why);
            answer.destroy();
        });
    });
    await new Promise((resolve, reject) => server.once('error', reject).listen(port, '127.0.0.1', resolve));
    return { server, address: `http://127.0.0.1:${port}`, calls: (its) => (home = its) };
}
