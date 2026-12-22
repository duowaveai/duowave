// «Разговор и слух» (docs/plans/simpler-hub.md, decision 16; formerly «Голос и слух», board `SetVoice`): how to talk
// to DiVi, «Микрофон и клавиша», listening without the key, the sounds and «Слух». The voice moved to «Персонаж и
// голос». `#/settings/talk/hearing` (the summary's row «Слух») scrolls to the hearing.

import { useEffect, useRef } from 'preact/hooks';

import { can } from '../../api';
import { usePanel } from '../../shell/context';
import { HearingParts } from '../voice-home';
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
    if (!can('station.view')) return <SetPage id="talk">{null}</SetPage>;
    return (
        <SetPage id="talk">
            <HearingParts anchor={hearing} />
        </SetPage>
    );
}
