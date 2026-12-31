// «ДиВи» (docs/plans/settings-simple.md): who answers, its manner, its voice and its word, and the home's day with the quiet
// hours. The day stands first, then the character with its manner, voice and word in one card; when the hub is on the
// speaker, «Кто отвечает на колонке» comes after them (the owner, 28.12). The text, another word, the time zone and what is
// done by the clock are in the fold.
// Addresses: `#/settings/persona` the page, `/all` all characters, `/schedule` what is done by the clock, `/<id>` a
// character's card as a window (`own` is «Собрать своего»). A card opened from the page stands over the page and closing
// it returns there; a card opened from all characters, or by a link, stands over all characters.

import { useEffect } from 'preact/hooks';

import { can } from '../../api';
import { tr } from '../../i18n';
import { usePanel } from '../../shell/context';
import { WaitingCard } from '../../voice/pending-voice';
import { CharacterPage } from '../character';
import { ALL, CharactersTab } from '../characters';
import { inLiveCall, useLiveTalk } from '../live-talk';
import { SpeechRow } from '../speech-window';
import { StationModeRow } from '../stations';
import { DayPart, DayRows, SchedulePage, useDay } from './day';
import { SetPage } from './page';
import '../../kit/areas/set-char.css';

/** The card now open was opened from the page itself, not from all characters. */
let overPage = false;

export function CharacterSetPage() {
    const panel = usePanel();
    const item = panel.link.item ?? null;
    // Leaving the card or the page forgets where the card came from: a link opens it over all characters.
    useEffect(() => {
        if (!item || item === ALL) overPage = false;
    }, [item]);
    useEffect(
        () => () => {
            overPage = false;
        },
        [],
    );
    if (item === 'schedule') return <SchedulePage />;
    if (!item || (item !== ALL && overPage))
        return (
            <>
                <DiViPage
                    onCard={(id) => {
                        overPage = true;
                        panel.openItem('settings', 'persona', id);
                    }}
                />
                {item && <CharactersTab windowsOnly />}
            </>
        );
    const t = tr.setChar;
    return (
        <SetPage id="persona" title={t.allTitle} lead={t.allLead}>
            <CharactersTab back={ALL} />
        </SetPage>
    );
}

function DiViPage({ onCard }: { onCard: (id: string) => void }) {
    const panel = usePanel();
    const day = useDay();
    const live = useLiveTalk();
    const onSpeaker = panel.health?.placement?.role === 'station';
    // Without the right to the speaker and the character only the day is here: a guest's own quiet hours.
    if (!can('station.view'))
        return (
            <SetPage id="persona">
                <DayPart day={day} />
            </SetPage>
        );
    return (
        <SetPage id="persona">
            {/* A voice that waits for the owner: a problem stands first. */}
            <WaitingCard />
            <DayPart day={day} />
            <CharacterPage
                onAll={() => panel.openItem('settings', 'persona', ALL)}
                onCard={onCard}
                voice={<SpeechRow part="voice" inCall={inLiveCall(live)} />}
                after={onSpeaker && <StationModeRow page />}
                rest={<DayRows day={day} />}
            />
        </SetPage>
    );
}
