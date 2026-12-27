// The chat's column in data (docs/plans/landing-chat-tasks.md, §1, §2, §9; docs/architecture/cards.md, «The hub's
// frame»): which lines stand together under one answer, what the line under an answer says, how a phrase came in, what
// a work's row says under the character's name. No DOM and no words here: screens/chat.tsx turns these shapes into
// words of the panel's language, and panel-check reads them as they are.

import type { ChatCardView, ChatLineView, ChatSheetCard, ChatThought, RequestPhase, RequestStep } from '../api';

// ─── The line under an answer ───────────────────────────────────────────────────────────────

/** The dot of the meta: who thought it, in the colours of the voice strip. */
export type MetaDot = 'own' | 'out' | 'agent';

/** Where it was thought, as the meta says it: «дома», «облако», «своя машина», «Турбо», «хаб». */
export type MetaWhere = 'home' | 'cloud' | 'box' | 'turbo' | 'hub';

/**
 * Who thought an answer, as the meta draws it: `name` is shown as it is («Claude», «Таймер», «Codex»); `yandex`, `agent`
 * and `simple` are the panel's own words («Яндекс», «Агент», «Простой агент»).
 */
export type MetaWho = { t: 'name'; name: string } | { t: 'yandex' } | { t: 'agent' } | { t: 'simple' };

export interface MetaView {
    dot: MetaDot | null;
    who: MetaWho | null;
    where: MetaWhere | null;
}

const FAMILIES: Array<[RegExp, string]> = [
    [/^claude/i, 'Claude'],
    [/^(gpt|o\d|chatgpt)/i, 'ChatGPT'],
    [/^llama/i, 'Llama'],
    [/^qwen/i, 'Qwen'],
    [/^gemma/i, 'Gemma'],
    [/^gemini/i, 'Gemini'],
    [/^(mistral|mixtral|ministral)/i, 'Mistral'],
    [/^deepseek/i, 'DeepSeek'],
    [/^phi/i, 'Phi'],
    [/^grok/i, 'Grok'],
    [/^glm/i, 'GLM'],
    [/^kimi/i, 'Kimi'],
];

/**
 * A model by the name the panel gives it in «Модель» and on the scene (screens/dash-model.ts, `familyName`): its
 * family when known («claude-haiku-5-5» → «Claude», «qwen3:8b» → «Qwen»), else its id without a provider's path and a
 * tag («my-model:7b» → «my-model»).
 */
export function modelShown(id: string): string {
    const base = id.split('/').pop() ?? id;
    for (const [pattern, name] of FAMILIES) if (pattern.test(base)) return name;
    return base.split(':')[0] || id;
}

/** What the meta of an answer says (decision 3B): none for an old line, which shows its time alone. */
export function metaOf(thought: ChatThought | undefined): MetaView {
    if (!thought) return { dot: null, who: null, where: null };
    const name = thought.kind === 'model' ? modelShown(thought.name) : thought.name;
    switch (thought.by) {
        case 'own':
            return { dot: 'own', who: name ? { t: 'name', name } : null, where: 'home' };
        case 'cloud':
            return { dot: 'out', who: name ? { t: 'name', name } : null, where: 'cloud' };
        case 'yandex':
            return { dot: 'out', who: { t: 'yandex' }, where: null };
        case 'agent':
            switch (thought.place) {
                case 'box':
                    return { dot: 'agent', who: { t: 'agent' }, where: 'box' };
                case 'turbo':
                    return { dot: 'agent', who: { t: 'agent' }, where: 'turbo' };
                case 'simple':
                    return { dot: 'agent', who: { t: 'simple' }, where: 'hub' };
                default:
                    // An agent linked by address: its own name alone.
                    return { dot: 'agent', who: name ? { t: 'name', name } : { t: 'agent' }, where: null };
            }
        default:
            return { dot: null, who: null, where: null };
    }
}

/**
 * The lines whose meta names who thought them: only where that changed since the answer before (the owner's choice of
 * 16.12, «модель — только когда сменилась»). The first answer on the page names nobody; its mark and the «⋯» say it.
 * An agent is not named at all: the chat does not tell that one does the task (docs/plans/chat-flow.md), which one it is
 * stands on the task's page. The model's name after it is told only when it is another one than before it.
 */
export function namedAnswers(lines: readonly Pick<ChatLineView, 'id' | 'thought'>[]): Set<ChatLineView['id']> {
    const named = new Set<ChatLineView['id']>();
    let before: string | null = null;
    for (const line of lines) {
        if (!line.thought || line.thought.by === 'agent') continue;
        const who = metaOf(line.thought).who;
        const key = who ? (who.t === 'name' ? `name:${who.name}` : who.t) : '';
        if (before !== null && key && key !== before) named.add(line.id);
        before = key;
    }
    return named;
}

// ─── How a phrase came in ───────────────────────────────────────────────────────────────────

/** What a phrase was said to or typed on, and which of the two; `place`: the room of the speaker that heard it. */
export interface SaidMark {
    device: 'speaker' | 'computer' | 'phone' | 'telegram';
    aloud: boolean;
    place?: string;
}

/** The said mark at the end of a person's words; none for an old line that does not say where it came from. */
export function saidOf(line: Pick<ChatLineView, 'who' | 'via' | 'channel' | 'place'>): SaidMark | null {
    if (line.who !== 'person') return null;
    const aloud = line.via === 'voice';
    // Said or typed into a phone (docs/plans/phone-ear.md, stage 2): the phone's mark, not the microphone's.
    if (line.channel === 'telegram' || line.channel === 'phone') return { device: line.channel, aloud };
    // A speaker always hears: an old line of a speaker has no `via` and is still said aloud.
    if (line.channel === 'speaker') return { device: 'speaker', aloud: true, place: line.place || undefined };
    if (aloud || (line.channel === 'computer' && line.via === 'text')) return { device: 'computer', aloud };
    return null;
}

// ─── Lines that stand together ──────────────────────────────────────────────────────────────

type CardOf<K extends ChatCardView['kind']> = Extract<ChatCardView, { kind: K }>;

/** Whether a line is the character's answer: words, maybe with its work's card or with a run of the task it is in. */
export function isAnswer(line: ChatLineView): boolean {
    if (line.who !== 'character') return false;
    return !line.card || line.card.kind === 'work' || line.card.kind === 'run';
}

/**
 * An answer and what stands with it (§2, §4): its words in a bubble with at most one card inside (`inline`), the
 * correction right under it (the meta moves there), then the cards under it at the bubble's width (`under`: result
 * cards that do not fit inside, the computer's timer). A card with no answer above it stands alone, as its own group.
 */
export interface AnswerGroup {
    kind: 'answer';
    /** The answer's line; for a card with no answer above it, the card's own line. */
    line: ChatLineView;
    inline?: ChatLineView;
    correction?: ChatLineView;
    under: ChatLineView[];
    /** The line is a question that this sheet, right after it, says whole: the line itself says nothing, now or later. */
    sheet?: ChatLineView;
}

export type ColumnItem = AnswerGroup | { kind: 'line'; line: ChatLineView };

/** A question before an action is two lines of a chat: the work's, with the words for the voice, and right after it its sheet. */
function saidBySheet(group: AnswerGroup, line: ChatLineView): boolean {
    const [asks, sheet] = [group.line.card, line.card];
    return asks?.kind === 'work' && !!asks.asked && sheet?.kind === 'sheet' && sheet.work === asks.work;
}

/**
 * The lines of a page as the column draws them, in order. `fits` says whether a result card goes inside a bubble
 * (cards/line-card.tsx, `fitsInline`). The gateway writes an answer first, then its correction, then the cards its
 * request made, so a card joins the answer right above it.
 */
export function columnOf(lines: ChatLineView[], fits: (card: CardOf<'result'>) => boolean): ColumnItem[] {
    const items: ColumnItem[] = [];
    for (const line of lines) {
        const last = items[items.length - 1];
        const group = last?.kind === 'answer' && !last.sheet ? last : null;
        const kind = line.card?.kind;
        if (group && saidBySheet(group, line)) {
            group.sheet = line;
            continue;
        }
        if (line.who === 'character' && kind === 'correction') {
            if (group && !group.correction && group.under.length === 0 && group.line.card?.kind !== 'result') {
                group.correction = line;
                continue;
            }
            items.push({ kind: 'answer', line, under: [] });
            continue;
        }
        if (line.who === 'character' && (kind === 'result' || kind === 'timer')) {
            if (group) {
                const inside = kind === 'result' && !group.inline && group.line.card?.kind !== 'result' && !group.correction && group.under.length === 0 && fits(line.card as CardOf<'result'>);
                if (inside) group.inline = line;
                else group.under.push(line);
                continue;
            }
            // No answer above: the card stands alone, inside its own bubble when it fits.
            items.push(kind === 'result' && fits(line.card as CardOf<'result'>) ? { kind: 'answer', line, inline: line, under: [] } : { kind: 'answer', line, under: line.card ? [line] : [] });
            continue;
        }
        if (isAnswer(line)) {
            items.push({ kind: 'answer', line, under: [] });
            continue;
        }
        items.push({ kind: 'line', line });
    }
    return items;
}

/** Whether an answer followed a person's line: else the person's bubble shows its own time. */
export function answeredAfter(lines: ChatLineView[], at: number): boolean {
    const next = lines[at + 1];
    return !!next && next.who === 'character';
}

/**
 * The line a phrase still being answered stands above: the first one of those sent after it from here, whose answers
 * came sooner. None: it stands at the end. `sent`: in the order they were sent; `lineOf`: a phrase's own line, once the
 * hub wrote it.
 */
export function standsAbove<T>(item: T, sent: readonly T[], lineOf: (item: T) => number | undefined): number | undefined {
    for (const later of sent.slice(sent.indexOf(item) + 1)) {
        const line = lineOf(later);
        if (line !== undefined) return line;
    }
    return undefined;
}

/** The request whose steps an answer group opens: its answer's, or the card's own. */
export function requestOf(group: AnswerGroup): string | undefined {
    return group.line.request ?? group.inline?.request ?? group.under.find((line) => line.request)?.request;
}

// ─── Sheets ─────────────────────────────────────────────────────────────────────────────────

/**
 * The newest sheet of a question that still waits for its answer, as the hub says (`asks`): on a narrow window it is
 * pinned above the line. A file's sheet («план-переезда.md») asks nothing and stays in the talk (the hand check of
 * 11.12, finding 32).
 */
export function newestWaitingQuestion(lines: ChatLineView[]): ChatLineView | null {
    for (let at = lines.length - 1; at >= 0; at -= 1) {
        const card = lines[at].card;
        if (card?.kind === 'sheet' && card.asks && card.state === 'waiting' && !card.folded) return lines[at];
    }
    return null;
}

/** What the capsule after the answer says, as keys: the hub's first word and the agent's tail. */
export interface OutcomeView {
    tone: 'ok' | 'no' | 'fail' | 'quiet';
    /** The hub's words («Разрешено»); null for an expired sheet with no outcome: the panel says «Ответа не было». */
    text: string | null;
    tail?: string;
    /** Put off with «Не сейчас» (docs/plans/projects-board.md, §4): the panel says «Отложено». */
    later?: boolean;
}

export function outcomeOf(card: Pick<ChatSheetCard, 'state' | 'outcome'>): OutcomeView | null {
    const outcome = card.outcome;
    if (outcome) {
        const tone =
            outcome.word === 'failed'
                ? 'fail'
                : outcome.word === 'declined'
                  ? 'no'
                  : outcome.word === 'none' || outcome.word === 'later'
                    ? 'quiet'
                    : 'ok';
        const tail = outcome.word === 'failed' ? firstLine(outcome.error ?? '') || outcome.tail : outcome.tail;
        return { tone, text: outcome.text, tail: tail || undefined };
    }
    if (card.state === 'expired') return { tone: 'quiet', text: null };
    if (card.state === 'later') return { tone: 'quiet', text: null, later: true };
    if (card.state === 'no') return { tone: 'no', text: null };
    if (card.state === 'yes') return { tone: 'ok', text: null };
    return null;
}

export const firstLine = (text: string): string => text.split('\n').find((line) => line.trim())?.trim() ?? '';

// ─── Under the character's name ─────────────────────────────────────────────────────────────

/** The step in the top bar's chip: cut to 28 characters with «…» (§9). */
export function cutStep(text: string, most = 28): string {
    const words = text.replace(/\s+/g, ' ').trim().replace(/[.…]+$/u, '');
    if (!words) return '';
    if (words.length <= most) return `${words}…`;
    return `${words.slice(0, most - 1).trimEnd()}…`;
}

// ─── The steps of an answer ─────────────────────────────────────────────────────────────────

/** One line of «Шаги ответа»: the step's kind, who did it and where, how long. */
export interface StepLine {
    phase: RequestPhase;
    /** A model, a voice, a skill or a tool: as the journal names it. */
    what?: string;
    /** The app that made the step, for a tool. */
    app?: string;
    by?: RequestStep['by'];
    ms?: number;
}

/** The steps worth a line: the player is a mark, not a step. A model's id is shown by its family. */
export function stepLinesOf(steps: RequestStep[]): StepLine[] {
    return steps
        .filter((step) => step.phase !== 'play')
        .map((step) => ({
            phase: step.phase,
            what: step.what ? (step.phase === 'think' ? modelShown(step.what) : step.what) : undefined,
            app: step.app,
            by: step.by,
            ms: step.ms,
        }));
}
