// The internet's voices in the short list of «Голос» → «Сменить» (onb/hearing-voice.tsx): plain logic, checked by panel-check.

import type { CloudVoice, NamedVoice } from '../../api';

/** A service's voices for the short list: the one speaking now first, then the service's own order, four in all. */
export function cloudVoicesShown(all: NamedVoice[], current?: string): NamedVoice[] {
    const now = current ? (all.find((voice) => voice.id === current) ?? { id: current, title: current }) : undefined;
    const rest = all.filter((voice) => voice.id !== current);
    return (now ? [now, ...rest] : rest).slice(0, 4);
}

/**
 * DuoWave's voices for the short list (docs/plans/cloud-subscription.md, stage 5): those the plan holds, the one speaking
 * now first, then the ones of the home's language, four in all.
 */
export function duowaveVoicesShown(all: CloudVoice[], language: string, current?: string): CloudVoice[] {
    const rank = (voice: CloudVoice) => (voice.id === current ? 0 : voice.languages.length === 0 || voice.languages.some((code) => code.split('-')[0] === language) ? 1 : 2);
    return all
        .filter((voice) => voice.included || voice.id === current)
        .sort((a, b) => rank(a) - rank(b))
        .slice(0, 4);
}
