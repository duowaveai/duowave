// The live model of a call is over, or never came, and our own voice answers from now on (docs/plans/audio-providers.md,
// stage 4): the island and the call in the chat say it in the same words. So do they of a voice that was late for an
// answer: a call used to go by in silence then.

import type { LiveVoice } from '../api';
import { tr } from '../i18n';

/** What happened and why, in the service's case. Undefined: the ear's message tells of no such thing. */
export function liveOver({ problem, problemWhy }: Pick<LiveVoice, 'problem' | 'problemWhy'>): string | undefined {
    if (problem === 'voice') return problemWhy;
    const over = problem === 'live' ? tr.voice.pillLiveOver : problem === 'no_live' ? tr.voice.pillNoLiveOver : undefined;
    return over && [over, problemWhy].filter(Boolean).join(' ');
}
