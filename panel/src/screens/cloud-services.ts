// The services outside the home that hear and speak for it, as the hub describes them (`services` of
// `/api/v1/speech/cloud`, crates/duowave-speech/src/services/cards.rs): which to show first, whose key was pasted.
// Plain logic, checked by panel-check. A new service comes from the hub, its name stands nowhere in the panel.

import type { api, CloudAsk, CloudPart, CloudServiceView, CloudSpeechView, NamedVoice } from '../api';

/** A hub before 0.47 (a speaker's, its window opened in a newer computer's panel) names no services: it takes these two. */
function olderHub(view: CloudSpeechView): CloudServiceView[] {
    const given = view.defaults;
    if (!given) return [];
    const keySet = (id: string) => [view.hearing, view.voice].some((part) => part.service === id && part.keySet);
    return [
        {
            id: 'openai',
            title: 'OpenAI',
            keyPage: 'https://platform.openai.com/api-keys',
            keyBegins: ['sk-'],
            keySet: keySet('openai'),
            keyShared: true,
            hearing: { models: [given.openaiHearingModel] },
            voice: { models: [given.openaiVoiceModel], voice: given.openaiVoice },
        },
        {
            id: 'groq',
            title: 'Groq',
            keyPage: 'https://console.groq.com/keys',
            keyBegins: ['gsk_'],
            keySet: keySet('groq'),
            keyShared: true,
            hearing: { models: [given.groqHearingModel] },
        },
    ];
}

/** The services that can take this part. */
export const servicesOf = (view: CloudSpeechView, part: CloudAsk): CloudServiceView[] => (view.services ?? olderHub(view)).filter((service) => service[part]);

/** A service with the models it hears and speaks by: a step of a phrase names the model alone. */
export interface KnownService {
    title: string;
    brand: string;
    models: string[];
}

export function knownServices(view: CloudSpeechView): KnownService[] {
    return (view.services ?? olderHub(view)).map((service) => {
        const parts = (['hearing', 'voice', 'live'] as const).flatMap((part) => [...(service[part]?.models ?? []), ...(view[part]?.service === service.id && view[part]?.model ? [view[part].model] : [])]);
        return { title: service.title, brand: service.id, models: [...new Set(parts)] };
    });
}

/** The service that hears and answers in a call while «Живой разговор» is on and can work; none otherwise. */
export function inCalls(view: CloudSpeechView): KnownService | undefined {
    const { live } = view;
    return live?.ready && !live.problem ? knownServices(view).find((service) => service.brand === live.service) : undefined;
}

/** Fewer than this at hand look like the only ones there are. */
const AT_HAND = 3;

/**
 * The services at hand and the rest behind one press: the one chosen and those whose key is here come first, the others
 * follow in the hub's own order. One left over is not worth a press.
 */
export function servicesShown(view: CloudSpeechView, part: CloudPart): { first: CloudServiceView[]; more: CloudServiceView[] } {
    const all = servicesOf(view, part);
    const near = (service: CloudServiceView) => service.keySet || service.id === view[part].service;
    const ordered = [...all.filter(near), ...all.filter((service) => !near(service))];
    const count = Math.max(AT_HAND, all.filter(near).length);
    return ordered.length <= count + 1 ? { first: ordered, more: [] } : { first: ordered.slice(0, count), more: ordered.slice(count) };
}

/** Whose key it is, by its beginning: the longest one that fits (`sk-or-…` is not `sk-…`). null: it does not tell. */
export function serviceByKey(services: CloudServiceView[], raw: string): CloudServiceView | null {
    const key = raw.trim();
    const fits = (service: CloudServiceView) => Math.max(0, ...(service.keyBegins ?? []).filter((begins) => key.startsWith(begins)).map((begins) => begins.length));
    return services.filter(fits).sort((a, b) => fits(b) - fits(a))[0] ?? null;
}

/**
 * A service connected by the key pasted for it, else by the one it has. The hub asks the service first and says no in an
 * error: the key is kept nowhere then, and the choice before it stays. A hub before 0.47 keeps both at once: it is asked
 * after, and the choice before it is put back from here. What is wrong, in words; null: it is connected.
 */
export async function connectService(gateway: Pick<typeof api, 'setCloudSpeech' | 'checkCloudSpeech'>, before: CloudSpeechView, part: CloudAsk, service: CloudServiceView, key: string): Promise<string | null> {
    await gateway.setCloudSpeech({ part, service: service.id, key: key.trim() || undefined, check: true });
    if (before.services) return null;
    const { problem } = await gateway.checkCloudSpeech(part);
    const was = before[part];
    if (problem && was && !was.fromEnv) await gateway.setCloudSpeech({ part, service: was.service, model: was.model, voice: was.voice, url: was.url }).catch(() => undefined);
    return problem ?? null;
}

/** «marin» → «Marin»: a voice's name as people read it. */
export const voiceTitle = (name: string): string => name.charAt(0).toUpperCase() + name.slice(1);

/** The voice the cloud speaks with, as people name it; empty while nothing names it. */
export function cloudVoice(view: CloudSpeechView): string {
    const { service, voice, voiceTitle: title } = view.voice;
    if (service === 'duowave') return view.duowave?.voices.find((one) => one.id === (voice ?? view.duowave?.defaultVoice))?.title ?? '';
    return voiceTitle(title ?? voice ?? servicesOf(view, 'voice').find((one) => one.id === service)?.voice?.voice ?? '');
}

/** The voices an older hub names itself, in place of its list. */
export const olderVoices = (view: CloudSpeechView): NamedVoice[] => (view.services ? [] : (view.defaults?.openaiVoices ?? []).map((id) => ({ id, title: id })));
