// The drafting model as every drafting script asks it (scripts/packs/draft-speech.mjs, scripts/i18n/draft-panel.mjs):
// an OpenAI-style endpoint (DRAFT_API=openai, the default, OpenRouter) or an Anthropic-style one (DRAFT_API=anthropic,
// Z.ai's for GLM), streamed. DRAFT_BASE_URL, DRAFT_MODEL, DRAFT_API_KEY, DRAFT_MAX_TOKENS (32000), DRAFT_THINKING (off: «low»).
// Without DRAFT_API_KEY the key comes from ~/.config/duowave/glm-key (one line, a file only its owner reads), and GLM
// at Z.ai is the model: importing this module fills the variables before a script checks them.
// DRAFT_API=hand: the replies come from files in DRAFT_HAND_DIR, written by hand (see byHand below).
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const keyFile = path.join(os.homedir(), '.config', 'duowave', 'glm-key');
if (process.env.DRAFT_API !== 'hand' && !process.env.DRAFT_API_KEY && existsSync(keyFile)) {
    process.env.DRAFT_API_KEY = readFileSync(keyFile, 'utf8').trim();
    process.env.DRAFT_API ??= 'anthropic';
    process.env.DRAFT_BASE_URL ??= 'https://api.z.ai/api/anthropic';
    process.env.DRAFT_MODEL ??= 'glm-5.4';
}

/** The `data:` lines of a server-sent event stream, each parsed; the closing `[DONE]` ends it. */
async function* events(body) {
    const decoder = new TextDecoder();
    let rest = '';
    for await (const chunk of body) {
        rest += decoder.decode(chunk, { stream: true });
        const lines = rest.split('\n');
        rest = lines.pop();
        for (const line of lines) {
            const data = line.startsWith('data:') ? line.slice('data:'.length).trim() : '';
            if (!data) continue;
            if (data === '[DONE]') return;
            yield JSON.parse(data);
        }
    }
}

/** The model's reply to the messages; a dropped connection, a busy server or a limit of the moment is asked again,
 * up to three times, after a pause. */
export async function ask(messages, options = {}) {
    if (process.env.DRAFT_API === 'hand') return byHand(messages);
    for (let attempt = 1; ; attempt++) {
        try {
            return await askOnce(messages, options);
        } catch (error) {
            const again = error.passing || error.name === 'TypeError' || /terminated|ECONNRESET|socket/i.test(error.message);
            if (!again || attempt > 3) throw error;
            console.log(`  the model's endpoint: ${error.message.slice(0, 120)}; again in ${attempt * 15} s`);
            await new Promise((resolve) => setTimeout(resolve, attempt * 15_000));
        }
    }
}

/** DRAFT_API=hand: the reply is written by a person or an agent, not asked of an endpoint. A request goes to
 * DRAFT_HAND_DIR as <hash>.prompt.md; the reply is read from <hash>.answer.md beside it. Without the reply the request
 * stops with an error, and a second run, once the replies are there, takes them through the same checks. */
function byHand(messages) {
    const dir = process.env.DRAFT_HAND_DIR;
    if (!dir) throw new Error('DRAFT_API=hand needs DRAFT_HAND_DIR, the folder of the requests and their replies');
    const hash = createHash('sha256').update(JSON.stringify(messages)).digest('hex').slice(0, 16);
    const answer = path.join(dir, `${hash}.answer.md`);
    if (existsSync(answer)) return readFileSync(answer, 'utf8');
    mkdirSync(dir, { recursive: true });
    const said = messages.map((message) => `<!-- ${message.role} -->\n${message.content}`).join('\n\n');
    writeFileSync(path.join(dir, `${hash}.prompt.md`), said);
    throw new Error(`waiting for the reply by hand: ${answer}`);
}

/** An error worth asking again for. */
function passing(message) {
    return Object.assign(new Error(message), { passing: true });
}

/** The model's reply to the messages, as the endpoint streams it (DRAFT_API: `openai`, the default, or `anthropic`);
 * `think`: let a model that can think do it for this request. */
async function askOnce(messages, { think = false } = {}) {
    const anthropic = (process.env.DRAFT_API ?? 'openai') === 'anthropic';
    const fallback = anthropic ? 'https://api.anthropic.com' : 'https://openrouter.ai/api/v1';
    const base = (process.env.DRAFT_BASE_URL ?? fallback).replace(/\/$/, '');
    const key = process.env.DRAFT_API_KEY;
    const response = await fetch(anthropic ? `${base}/v1/messages` : `${base}/chat/completions`, {
        method: 'POST',
        headers: {
            'content-type': 'application/json',
            authorization: `Bearer ${key}`,
            ...(anthropic ? { 'x-api-key': key, 'anthropic-version': '2023-06-01' } : {}),
        },
        body: JSON.stringify({
            model: process.env.DRAFT_MODEL,
            messages,
            temperature: 0,
            max_tokens: Number(process.env.DRAFT_MAX_TOKENS ?? 32000),
            stream: true,
            // A model that thinks by default (GLM through Z.ai) spent a whole 64000-token reply thinking about a
            // commands pack: two packs to follow need little thinking. The least it takes is «low»: since 22.12 Z.ai
            // refuses thinking turned off (HTTP 400, code 1210). DRAFT_THINKING lets it think as much as it likes.
            ...(anthropic && !process.env.DRAFT_THINKING && !think ? { output_config: { effort: 'low' } } : {}),
        }),
    });
    if (!response.ok) {
        const said = `HTTP ${response.status}: ${(await response.text()).slice(0, 300)}`;
        throw response.status === 429 || response.status >= 500 ? passing(said) : new Error(said);
    }
    let text = '';
    let thought = 0;
    let end = null;
    for await (const event of events(response.body)) {
        if (event.error) throw passing(`the model: ${event.error.message ?? JSON.stringify(event.error)}`);
        if (anthropic) {
            // Thinking comes as blocks of its own: only the text is the pack.
            if (event.type === 'content_block_delta' && event.delta?.type === 'text_delta') text += event.delta.text;
            if (event.type === 'content_block_delta' && event.delta?.type === 'thinking_delta') {
                thought += event.delta.thinking?.length ?? 0;
            }
            if (event.type === 'message_delta' && event.delta?.stop_reason) end = event.delta.stop_reason;
        } else {
            const choice = event.choices?.[0];
            text += choice?.delta?.content ?? '';
            thought += (choice?.delta?.reasoning_content ?? choice?.delta?.reasoning ?? '').length;
            if (choice?.finish_reason) end = choice.finish_reason;
        }
    }
    // A cut reply is no pack, and asking again gets the same cut: the limit, or the thinking, is the thing to change.
    if (end === 'length' || end === 'max_tokens') {
        const limit = process.env.DRAFT_MAX_TOKENS ?? 32000;
        throw new Error(
            `the reply was cut at DRAFT_MAX_TOKENS (${limit}) after ${text.length} characters of the pack and ` +
                `${thought} of thinking, ending «${text.slice(-120)}»`,
        );
    }
    return text;
}
