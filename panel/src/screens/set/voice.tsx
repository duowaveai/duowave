// «Голос и слух» (docs/plans/one-interface.md, stage 6; board `SetVoice`): one page for the voice. «Микрофон и
// клавиша», «Слух», «Голос» in the board's order, a voice that waits for the owner on top. Every former screen of the
// voice and the hearing stays behind its rows as a window. `#/settings/voice/hearing` (the former «Слух», the overview's
// row) scrolls to the hearing.

import { useEffect, useRef } from 'preact/hooks';

import { can } from '../../api';
import { usePanel } from '../../shell/context';
import { WaitingCard } from '../../voice/pending-voice';
import { HearingParts, VoiceParts } from '../voice-home';
import { SetPage } from './page';

export function VoiceHearingPage() {
    const panel = usePanel();
    const hearing = useRef<HTMLDivElement>(null);
    const item = panel.link.item;
    useEffect(() => {
        if (item !== 'hearing') return;
        // After the page lays out: the rows of the hearing come with the data.
        const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
        const timer = window.setTimeout(() => hearing.current?.scrollIntoView({ block: 'start', behavior: still ? 'auto' : 'smooth' }), 120);
        return () => window.clearTimeout(timer);
    }, [item]);
    if (!can('station.view')) return <SetPage id="voice">{null}</SetPage>;
    return (
        <SetPage id="voice">
            <WaitingCard />
            <HearingParts anchor={hearing} />
            <VoiceParts waiting={false} />
        </SetPage>
    );
}
