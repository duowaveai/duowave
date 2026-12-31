// The models and the voices of one computer as the windows «Кто распознаёт речь» and «Голос ДиВи» show them
// (docs/plans/hub-and-devices.md, stage 5; boards `AHear`, `AVoice`): what works, what is on its way, which of them stand
// in sight and which behind «Ещё модели», «Ещё голоса». Plain logic, checked by panel-check.

import type { AsrCard, CloudPart, ModelsView, TtsCard, TtsPending } from '../api';

/** In sight without a press. What works, what is on its way and what was asked for stand there whatever their number. */
const IN_SIGHT = 3;

export interface Shown<T> {
    rows: T[];
    more: T[];
}

/** The first of them by their worth, in the order of the catalog: a row does not jump when it is chosen. */
function shown<T extends { id: string }>(all: T[], worth: (card: T) => number): Shown<T> {
    const ranked = all.map((card, at) => ({ card, at, worth: worth(card) })).sort((a, b) => a.worth - b.worth || a.at - b.at);
    const held = ranked.filter((entry) => entry.worth === 0).length;
    const near = new Set(ranked.slice(0, Math.max(IN_SIGHT, held)).map((entry) => entry.card.id));
    return { rows: all.filter((card) => near.has(card.id)), more: ranked.filter((entry) => !near.has(entry.card.id)).map((entry) => entry.card) };
}

/**
 * The hearing models of a computer. Yandex has a group of its own, and a model with no file for a computer runs only on a
 * server. `asked`: the one that waits for a sleeping computer, or that the home's language needs.
 */
export function hearingRows(view: ModelsView, asked?: string | null): Shown<AsrCard> {
    const all = view.asr.filter((card) => card.id !== 'yandex' && (card.active || (card.local?.runsHere ?? true)));
    return shown(all, (card) => (card.active || card.pending || card.id === asked ? 0 : card.local?.installed ? 1 : card.recommended ? 2 : 3));
}

/**
 * The voices of a computer. Alice's is the speaker's own. Of the characters' voices only the one of who answers now
 * (`character`) stands here: the rest come with their characters. A computer before 0.47 does not say which voices it
 * advises for the home's language: then the ready ones of its catalog.
 */
export function voiceRows(view: ModelsView, character?: string | null, asked?: string | null): Shown<TtsCard> {
    const waits = view.ttsPending?.modelId;
    const held = (card: TtsCard) => card.active || card.id === waits || card.id === asked;
    const all = view.tts.filter((card) => card.engine !== 'yandex' && (held(card) || (card.state !== 'unsupported' && (card.group !== 'character' || card.id === character))));
    const knows = all.some((card) => card.recommended !== undefined);
    const advised = (card: TtsCard) => (knows ? !!card.recommended : card.source === 'builtin');
    return shown(all, (card) => (held(card) ? 0 : card.id === character ? 1 : card.installed ? 2 : advised(card) ? 3 : card.source === 'builtin' ? 4 : 5));
}

/** A title of the catalog without what it adds of the model after a dash: «Silero v4 — пять голосов» is «Silero v4». */
export const plainTitle = (title: string): string => title.split(' — ')[0].trim();

/** What works, as people name it: a model by its title, a voice by its own name with its model's title. */
export interface Named {
    title: string;
    model?: string;
}

/**
 * A voice by its model's id and title and its own name in it. Silero's voices are people, so the name goes alone; those of
 * any other model with several only say what they are, and the model's title leads: «Pokka Mini, женский». The same as in
 * the hub's own texts (`of_several` of models_service.rs). `people`: the names a computer before 0.47 gives in Latin.
 */
export function voiceNamed(id: string, title: string, name?: string, people: Record<string, string> = {}): Named {
    const model = plainTitle(title);
    if (!name) return { title: model };
    if (id.startsWith('silero')) return { title: people[name] ?? name, model };
    return { title: `${model}, ${name.charAt(0).toLowerCase()}${name.slice(1)}` };
}

export interface Working extends Named {
    id: string;
}

/** What works for a part on a computer now. */
export function workingOf(view: ModelsView, part: CloudPart, people?: Record<string, string>): Working | null {
    if (part === 'hearing') {
        const card = view.asr.find((entry) => entry.active);
        return card ? { id: card.id, title: plainTitle(card.title) } : null;
    }
    const card = view.tts.find((entry) => entry.id === view.ttsActive.modelId && entry.engine !== 'yandex');
    if (!card) return null;
    const voice = card.voices.length > 1 ? card.voices.find((entry) => entry.id === view.ttsActive.voiceId)?.name : undefined;
    return { id: card.id, ...voiceNamed(card.id, card.title, voice, people) };
}

/** What is on its way for a part, and how far it is where that is known. */
export interface Coming {
    id: string;
    title: string;
    percent?: number;
    /** It is here already, and its server is loading it. */
    starts?: boolean;
    /** Asked for before it came: whoever speaks now goes on till then, and it can be called off. */
    waits?: boolean;
    /** Why its server did not come up the last time: it tries once more by itself. */
    why?: string;
}

export function comingOf(view: ModelsView, part: CloudPart): Coming | null {
    if (part === 'hearing') {
        const card = view.asr.find((entry) => entry.pending && !entry.active);
        const local = view.localAsr;
        if (!card || local?.phase === 'failed') return null;
        const percent = local?.phase === 'downloading' && local.total > 0 ? Math.floor((local.bytes / local.total) * 100) : undefined;
        return { id: card.id, title: plainTitle(card.title), percent, starts: local?.phase === 'loading' };
    }
    const waits = view.ttsPending;
    if (waits && !haltedOf(view)) {
        const card = view.tts.find((entry) => entry.id === waits.modelId);
        return { id: waits.modelId, title: plainTitle(waits.title ?? card?.title ?? waits.modelId), percent: waits.progress === undefined ? undefined : Math.round(waits.progress), waits: true };
    }
    const card = silentVoice(view);
    const server = view.ttsManaged;
    if (!card || !server) return null;
    const title = plainTitle(card.title);
    // The percent is the installation's: it stays at 100 while the server starts.
    if (server.phase === 'installing') return { id: card.id, title, percent: server.percent };
    if (server.phase === 'starting' || view.restarting === 'tts') return { id: card.id, title, starts: true, why: server.error ?? undefined };
    return null;
}

const chosenVoice = (view: ModelsView): TtsCard | undefined => view.tts.find((card) => card.active && card.engine !== 'yandex');

/** A voice of the common list (`ChoiceItem`: whose, then which) is the one chosen on its computer. */
export function isChosen(view: ModelsView, { id, group }: { id: string; group: string }): boolean {
    const card = chosenVoice(view);
    const voice = card?.voices.find((one) => id === `${group}:${one.id}`);
    return !!voice && (card?.voices.length === 1 || view.ttsActive.voiceId === voice.id);
}

/** The chosen voice answers on its computer: its server is up and has it. */
const answers = (view: ModelsView, card: TtsCard): boolean => view.ttsUp && card.loaded;

/** The voice of the catalog that is chosen, while the server DuoWave keeps for them does not speak with it. One's own voices have servers of their own. */
function silentVoice(view: ModelsView): TtsCard | undefined {
    const card = chosenVoice(view);
    return card && !card.own && !answers(view, card) ? card : undefined;
}

/** A voice that stopped on its way: it did not come down, or the memory is short for it. */
export const haltedOf = ({ ttsPending: waits }: ModelsView): TtsPending | undefined => (waits && (waits.state === 'failed' || waits.state === 'tight') ? waits : undefined);

/** The chosen voice whose server did not come up, and why, in the words of its computer. */
export function fallenOf(view: ModelsView): { id: string; why?: string } | null {
    const card = silentVoice(view);
    if (!card || view.ttsManaged?.phase !== 'failed' || view.restarting === 'tts') return null;
    return { id: card.id, why: view.ttsManaged.error ?? undefined };
}

/**
 * How the voice chosen on a computer stands in the list «Голос ДиВи». A press chooses it at once, and what follows takes a
 * while: its server gets a part it lacks and starts (`comes`) or does not (`fell`), then the home takes the voice from there
 * (`switches`). The mark comes with the last of it. `silent`: it does not answer, and nothing says why. `spare`: chosen
 * there, while the home has its voice from another one.
 */
export type Stands = 'speaks' | 'comes' | 'fell' | 'switches' | 'silent' | 'spare';

/** `does`: the home has its voice from this computer; `meant`: it will, as soon as it can; `other`: from somebody else now. */
export function standsOf(view: ModelsView, { does, meant, other }: { does: boolean; meant: boolean; other: boolean }): Stands {
    const card = chosenVoice(view);
    if (!card) return 'spare';
    if (comingOf(view, 'voice')?.id === card.id) return 'comes';
    if (fallenOf(view)) return 'fell';
    if (does) return 'speaks';
    if (!meant) return 'spare';
    if (!answers(view, card)) return 'silent';
    // The hub looks at its servers every 15 seconds: with nobody else to speak, the computer's own word is newer.
    return other ? 'switches' : 'speaks';
}

/** The first sentence of a card's description, without its full stop: a row says one thing. */
export function firstSentence(text: string): string {
    const end = text.search(/[.!?।۔](\s|$)/);
    return (end < 0 ? text : text.slice(0, end)).trim();
}
