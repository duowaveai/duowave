// A work in the chat (the stage's hand check of 11.12, findings 8 and 15; docs/plans/chat-look.md, D1–D3;
// docs/architecture/cards.md, «A work's row»). A work has one look whatever it does, in two pieces. Its row (`head`)
// stands once, on the line where the work was handed, and says the work as it is now: the title, the hub's step and a
// round stop while it goes, its state as a word once it is not going, the hub's words for the work as chips. What a
// line of the work holds (`body`) is drawn as an answer, without a row: the agent's card, a thing of the workshop, the
// question with the hub's answers, the form of what it waits for, the words of its end that the line has not said. Nothing is
// chosen by a button's words or by a phrase: the look comes from the work's state, how it ended, what it holds, and
// the hub's taps (`stop`, `cancel`, `panel`).
//
// The module is pure (no DOM, no words of the panel): screens/chat.tsx draws it, panel-check runs it as it is.

import type { ChatCardView, ChatLineView, WorkEnd } from '../api';
import type { CardButton } from '../cards/answers-model';
import type { CardData } from '../cards/parts';

export type WorkCardView = Extract<ChatCardView, { kind: 'work' }>;

/** How a person ended a work, as the hub names it (`End` of crates/duowave-brain/src/talk/works.rs). */
export const ENDS: WorkEnd[] = ['desk', 'fitting', 'parked', 'declined', 'removed', 'handback'];

/**
 * What the head says after the title when it is not the hub's step:
 * - the card's state: `asking`, `going` and `queued` (with no step), `done`, `failed`, `stopped`;
 * - `unchanged`: done, and the folder it worked in is as it was: no tick, as only its words say whether that is the task;
 * - how a person ended it (`WorkEnd`): `handback` is «Ответить быстро», whose look is the question still answered;
 * - where its workshop thing is now: `thingGone` (deleted), `offDesk` (taken off the desk), `notOn` (put in, but the
 *   app is off: another app gives one of its tools, or it was turned off);
 * - on an earlier line, what the work was then: `handed`, `asked` (the line was its question to the person), `old` (a
 *   thing's former look), `done`, `failed`, `stopped`, and `gone` (no work any more).
 */
export type WorkSaid = 'asking' | 'going' | 'queued' | 'paused' | 'done' | 'unchanged' | 'unfinished' | 'failed' | 'stopped' | WorkEnd | 'thingGone' | 'offDesk' | 'notOn' | 'handed' | 'asked' | 'old' | 'gone';

/** The mark of a state: the kit's tones. None: a neutral state, its words alone. */
export type WorkTone = 'ok' | 'warn' | 'danger' | 'off' | 'run';

const TONES: Record<WorkSaid, WorkTone | null> = {
    asking: 'warn',
    going: 'run',
    queued: 'off',
    // Held by a person: it goes on by «Продолжить» (docs/plans/continuous-talk-b9-fixes.md, layer 1).
    paused: 'off',
    done: 'ok',
    unchanged: 'off',
    // Its run ended before the task did: never «готово».
    unfinished: 'warn',
    failed: 'danger',
    stopped: 'off',
    desk: 'ok',
    fitting: 'ok',
    parked: 'off',
    declined: 'off',
    removed: 'off',
    // «Ответить быстро» stops the agent, and the face answers the phrase itself: the question goes on being answered,
    // so nothing in its look says «stopped» (the owner's note, finding 15).
    handback: null,
    thingGone: 'off',
    offDesk: 'off',
    notOn: 'off',
    handed: 'off',
    // The work asked the person on that line (the hand check of 11.12, R3): the history shows it waited on them. Its
    // asking now is the whole card's, below.
    asked: 'off',
    old: 'off',
    gone: 'off',
};

/** The head, the same on every line of a work. */
export interface WorkHead {
    /** The work's title; empty when the work is gone. */
    title: string;
    /** The hub's step while the work goes or waits in the queue, else a state in the panel's words. */
    says: { step: string } | { state: WorkSaid };
    /** The state's mark, a going work's too, whose words are the hub's step. */
    tone: WorkTone | null;
    /** The work waits for the person. */
    waits: boolean;
    /** The share done, when the hub sends one (0…1). */
    progress: number | null;
    /** The verbs the hub sends for the work itself, in its order and words, but its stop. A question's answers are its body's. */
    verbs: CardButton[];
    /**
     * The round stop of a work that goes or waits for the person: the hub's own stop, as sent (`cancel` under a fresh
     * hand-over, so the hand-over is marked as taken back; `stop` after), or `'work'` when the hub sent none. None when
     * the work does neither. A waiting one is left by it too, not only by an answer (17.12, the owner).
     */
    stop: CardButton | 'work' | null;
}

/** What stands under the head: only what the work has. */
export interface WorkBody {
    /** Words of the work's end that the line has not said. */
    texts: string[];
    /** The agent's card. */
    shown: boolean;
    /** The workshop's thing, drawn alive. */
    draft: boolean;
    /** The question stands here with the hub's answers. One with a sheet of its own stands as that sheet. */
    question: boolean;
    /** The question's words, when the line has not said them. */
    ask: string | null;
    /** The question's other parts to draw: a total, the words of a question answered by voice. */
    parts: CardData | null;
    /** The fields of what the thing waits for: keys and required settings. */
    fields: number;
    /** The thing is not on the desk and can be put there: `again` after it was taken off, `first` when it was only tried or kept. */
    puts: 'again' | 'first' | null;
}

/** What the message's «⋯» holds for the work besides the work's page, its steps and its journal. */
export interface WorkMoreView {
    /** «Поставить на стол»: the agent's card, drawn by the kit, pinned as it is now; never beside a thing of its own. */
    pin: boolean;
    /** «Поправить»: the workshop's thing, by words in the line. */
    fix: boolean;
}

export interface WorkLook {
    head: WorkHead;
    /** None: nothing under the head. */
    body: WorkBody | null;
    more: WorkMoreView;
}

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);

/** Rows that are words alone (a result, a brief): read as text, not drawn as rows. */
export const plainRows = (rows: CardData['rows']): boolean =>
    Array.isArray(rows) && rows.length > 0 && rows.every((row) => isObject(row) && !row.value && !row.time && !row.delta && !row.mark && !row.tap);

const WORD = /[\p{L}\p{N}]+/gu;

/** A text's words: small letters, no marks. */
export const wordsOf = (text: string): string[] => text.toLocaleLowerCase().match(WORD) ?? [];

/**
 * Whether a text only repeats what is said already: every word of it is said, its last one maybe cut short (the hub
 * cuts a card's line at 200 characters, a chat line much later). A text with no words says nothing either.
 */
export function repeats(text: string, said: string[]): boolean {
    const words = wordsOf(text);
    const known = new Set(said.flatMap(wordsOf));
    return words.every((word, at) => known.has(word) || (at === words.length - 1 && [...known].some((one) => one.startsWith(word))));
}

/** What an earlier line of a work says: what the work was when the line was written (`then`). */
function thenOf(card: WorkCardView): WorkSaid {
    if (!card.title) return 'gone';
    // A line of the work's question, whatever the work's state was then (it asks while it goes): it asked.
    if (card.asked) return 'asked';
    switch (card.then) {
        case 'ready':
            return 'old';
        case 'working':
        case 'queued':
            return 'handed';
        case 'failed':
        case 'interrupted':
            return 'failed';
        case 'stopped':
            return 'stopped';
        case 'paused':
            return 'paused';
        case 'unfinished':
            return 'unfinished';
        default:
            return 'done';
    }
}

/** The card without the parts named. */
function without(parts: CardData, names: string[]): CardData {
    const rest: Record<string, unknown> = {};
    for (const [name, value] of Object.entries(parts)) if (!names.includes(name) && value !== undefined && value !== null) rest[name] = value;
    return rest as CardData;
}

/** The hub's taps that stop a going work. */
const STOPS = ['stop', 'cancel'];

const NOTHING: WorkBody = { texts: [], shown: false, draft: false, question: false, ask: null, parts: null, fields: 0, puts: null };

/**
 * The look of a work's line. `line`: the words the line says already, which a text of the work does not say again.
 * `drawable`: whether the kit draws anything of a card's parts (cards/parts.tsx).
 */
export function workLookOf(card: WorkCardView, line: string, drawable: (parts: CardData) => boolean): WorkLook {
    const item = card.card;
    const still: WorkMoreView = { pin: false, fix: false };
    const headOf = (state: WorkSaid, title: string): WorkHead => ({ title, says: { state }, tone: TONES[state], waits: false, progress: null, verbs: [], stop: null });
    if (card.folded || !item) return { head: headOf(thenOf(card), card.title), body: null, more: still };
    const title = item.title || card.title;
    const parts = (isObject(item.card) ? item.card : {}) as CardData;
    const state = item.state;
    const going = state === 'going' || state === 'queued';
    const asking = state === 'asking';
    // A held work says where it stands («На паузе · 1 из 3») and keeps its stop beside «Продолжить».
    const held = state === 'paused';
    const draft = !!card.draft && card.draft.stage !== 'working';
    // The thing as it is now, not as the work left it: deleted, or taken off the desk (07.12, variant А).
    if (card.placed === 'gone' && !going) return { head: headOf('thingGone', title), body: null, more: still };
    if (card.placed === 'off' && state === 'done') return { head: headOf('notOn', title), body: null, more: still };
    const end = going || asking ? undefined : ENDS.find((one) => one === item.end);
    if (card.placed === 'draft' && state === 'done') {
        // One tried or kept was never on the desk: its own end says where it is, and nothing is put «again».
        const never = end === 'fitting' || end === 'parked';
        return { head: headOf(never ? end : 'offDesk', title), body: { ...NOTHING, puts: never ? 'first' : 'again' }, more: { ...still, fix: draft } };
    }
    const stateSaid: WorkSaid = end ?? (state === 'done' && item.unchanged ? 'unchanged' : state);
    const step = (going || held) && typeof parts.cap === 'string' && parts.cap.trim() ? parts.cap.trim() : null;
    // A `panel` tap opens the work's page: in the chat «⋯» does that («Открыть работу», the owner's notes of 11.12).
    const verbs = (parts.buttons ?? []).filter((button) => isObject(button) && typeof button.text === 'string' && typeof button.tap === 'string' && button.tap !== 'panel');
    // The hub's stop of the work is the round one at the row's end (D3): «Отменить» and «Остановить» are one button.
    const stop = going || asking || held ? (verbs.find((button) => STOPS.includes(button.tap)) ?? 'work') : null;
    const head: WorkHead = {
        title,
        says: step ? { step } : { state: stateSaid },
        tone: TONES[stateSaid],
        waits: asking,
        progress: going && isObject(parts.progress) && typeof parts.progress.value === 'number' ? Math.min(1, Math.max(0, parts.progress.value)) : null,
        verbs: asking ? [] : verbs.filter((button) => !STOPS.includes(button.tap)),
        stop,
    };
    const said = [line, title];
    // The question stands here unless it stands as a sheet of its own: the `sheet` line draws its parts and answers.
    const question = asking && !card.sheet;
    const ask = question && typeof parts.cap === 'string' && parts.cap.trim() && !repeats(parts.cap, said) ? parts.cap.trim() : null;
    const rest = question ? without(parts, ['cap', 'buttons', 'choice', 'input', 'say', 'look']) : null;
    const restShown = !!rest && (drawable(rest) || (typeof rest.empty === 'string' && rest.empty.trim() !== ''));
    // A work's text rows are its brief while it goes (the person's own words, said just above) and its end once it
    // ended. Only an end of its own says more than the state does: a stopped work, whoever stopped it, has the words
    // of its state alone.
    const ended = state === 'done' || state === 'failed' || state === 'unfinished';
    const texts = ended && plainRows(parts.rows) ? parts.rows!.map((row) => row.text).filter((text): text is string => typeof text === 'string' && !repeats(text, said)) : [];
    const shown = item.shown;
    const body: WorkBody = {
        texts,
        shown: !!shown,
        draft,
        question,
        ask,
        parts: restShown ? rest : null,
        fields: card.draft?.fields?.length ?? 0,
        puts: null,
    };
    const holds = body.texts.length > 0 || body.shown || body.draft || body.question || body.fields > 0;
    // An agent's card drawn by the kit can be pinned as it is. A work that made a thing of the workshop puts the thing
    // on the desk, by the hub's answer: one «Поставить на стол», not a second one for the card about it.
    const pin = !card.draft && !!item.from?.system && !!shown && !shown.replied && !shown.view && !shown.text && isObject(shown.parts) && drawable(shown.parts as CardData);
    return { head, body: holds ? body : null, more: { pin, fix: draft } };
}

/** Where a work stands in a page of the talk (D2): the line its row is on, and its card as it is now. */
export interface WorkPlace {
    /** The id of the work's first line here: where it was handed, or the earliest one loaded. */
    first: ChatLineView['id'];
    /** The latest line that carries the work's card: what the row says. None when no line here carries it. */
    live: WorkCardView | null;
}

/** The works of a page of the talk, each with the line its row stands on and its card as it is now. */
export function workPlacesOf(lines: Pick<ChatLineView, 'id' | 'card'>[]): Map<string, WorkPlace> {
    const places = new Map<string, WorkPlace>();
    for (const line of lines) {
        const card = line.card;
        if (card?.kind !== 'work') continue;
        const place = places.get(card.work) ?? { first: line.id, live: null };
        if (!card.folded && card.card) place.live = card;
        places.set(card.work, place);
    }
    return places;
}
