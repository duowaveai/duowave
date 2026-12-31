// The models of a computer of the home, read and changed through its hub (docs/plans/hub-and-devices.md, stages 4 and 5).
// `useModels` (models.tsx) works with one shape of a gateway. For a computer that is not here the hub's calls stand under
// the same names; what the hub has no call for (a download alone, a restart, deleting, a voice of one's own to record) is
// not offered by the lists.

import { api, computerSpeech, talkSpeech } from '../api';
import type { ComputerView, LocalAsr, ModelsView, TtsCard } from '../api';
import { toOwn } from '../via';
import { comingOf } from './speech-rows';

/**
 * Whose models: the hub's own computer, this computer at its own gateway past the pass, or another computer of the home by
 * its id in the hub's list.
 */
export type ModelsAt = 'hub' | 'own' | { far: string };

/** How often a far computer is asked while a list shows it: often while something comes down, else now and then. */
export const FAR_EVERY = 5_000;
export const FAR_MOVES = 1_500;

const IDLE: LocalAsr = { model: null, phase: 'idle', bytes: 0, total: 0, serving: null, backend: null, device: null, error: null, gpuFailed: false, paused: false, installed: [] };

/** Its lists in the shape this panel draws. Of a computer that sleeps the hub kept only the lists and what is chosen. */
export function farModels(asked: ComputerView): ModelsView | null {
    const told = asked.computer?.models;
    if (!told) return null;
    return {
        voice: 'own',
        speaking: 'own',
        mode: 'gateway',
        asrLoaded: null,
        ttsUp: true,
        downloads: [],
        restarting: null,
        ...told,
        localAsr: told.localAsr ? { ...IDLE, ...told.localAsr } : undefined,
        // Its servers are its own: nothing here restarts them or records a voice there.
        canRestart: false,
        ownVoiceServer: true,
    };
}

/** Whether something of it moves: a model or a voice comes down or gets ready. */
export function farMoves(view: ModelsView | null): boolean {
    if (!view) return false;
    const local = view.localAsr?.phase;
    return local === 'downloading' || local === 'loading' || (!!view.ttsPending && view.ttsPending.state !== 'failed') || view.downloads.some((entry) => entry.state === 'downloading') || view.asr.some((card) => card.pending) || !!comingOf(view, 'voice');
}

/**
 * Reads it for a list. `whole`: with every voice of the open registry, asked once, since they are many and nothing of them
 * moves; from then on only the rest is asked.
 */
export function farReader(id: string, whole: boolean): (told: (asked: ComputerView) => void) => Promise<ModelsView | null> {
    let registry: TtsCard[] | null = null;
    return async (told) => {
        const asked = await api.computer(id, { whole: whole && !registry });
        told(asked);
        const fresh = farModels(asked);
        if (!fresh || !whole) return fresh;
        if (!registry) {
            if (asked.state === 'up') registry = fresh.tts.filter((card) => card.source === 'registry' && !card.installed);
            return fresh;
        }
        const known = new Set(fresh.tts.map((card) => card.id));
        return { ...fresh, tts: [...fresh.tts, ...registry.filter((card) => !known.has(card.id))] };
    };
}

/** «Послушать»: a phrase in a voice of a computer's catalog, said by the computer it is on. */
export function phraseAt(at: ModelsAt, text: string, voice: { modelId: string; voiceId?: string }): Promise<Blob> {
    if (typeof at === 'object') return computerSpeech(at.far, text, voice);
    const say = () => talkSpeech(text, undefined, voice);
    return at === 'own' ? toOwn(say) : say();
}

/** The hub's calls for the computer `id` under the names of a gateway's own. `take`: the work goes to it with the choice. */
export function farApi(id: string, take: boolean): typeof api {
    return {
        ...api,
        activateAsr: async (model) => {
            await api.setComputerHearing(id, model, take);
            return { needsRestart: false };
        },
        activateTts: async (modelId, voiceId, anyway = false, install = false) => {
            const { pending } = await api.setComputerVoice(id, { modelId, voiceId, install, anyway, take });
            return { pending };
        },
        cancelTtsPending: async () => {
            await api.callOffComputer(id, 'voice');
            return { stopped: true };
        },
        sampleAudio: (own) => computerSpeech(id, '', { modelId: `own:${own}` }),
    };
}
