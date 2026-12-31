// What the list of «Настройки» says beside a page (docs/plans/settings-simple.md): a dot when something on it does not work,
// and on a phone, where the list is a page of its own, one or two words of what is there now.

import { tr } from '../../i18n';
import { useAppVoice } from '../../voice/app-voice';
import { useOwnAgent } from '../agent-connect';
import { useHomeStatus } from '../home-status';
import { useVariants } from '../variants';
import type { SetPageId } from './pages';

type Words = Partial<Record<SetPageId, string>>;

export function useMenuWords(small: boolean): { value: Words; trouble: Words } {
    const voice = useAppVoice();
    const { view: home } = useHomeStatus();
    const { status: agent } = useOwnAgent();
    const { view: parts } = useVariants(small);
    // Only what is broken, not what a person chose to go without: the home's status calls the first `bad`.
    const bad = (id: 'brain' | 'voice' | 'characterVoice'): string | undefined => home?.rows.find((row) => row.id === id && row.state === 'bad')?.text;
    return {
        trouble: {
            // The microphone is this computer's: the dot stands on its row (device-rows.tsx).
            devices: voice?.port && voice.here && voice.access === 'denied' ? tr.setPages.talk.micDenied : undefined,
            thinking: bad('brain'),
            persona: bad('voice') ?? bad('characterVoice'),
            agent: agent?.phase === 'failed' ? tr.face.agentFailed : undefined,
        },
        value: {
            thinking: parts && parts.thinking.side !== 'none' ? parts.thinking.title : undefined,
            agent: agent?.supported ? (agent.phase === 'running' && agent.on ? tr.setPages.agentOn : tr.setPages.agentOff) : undefined,
        },
    };
}
