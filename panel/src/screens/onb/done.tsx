// One onboarding → «Готово» (docs/plans/simpler-hub.md, stage 6f, H6, decision 38): DiVi smiles, and a short list says
// what is set: the talk key, the dictation key or off, thinking, the voice and what «Ещё можно» really connected (its
// cards' marks, useMoreDone). What still downloads, and a line to the catalog. The frame's button «Открыть стол»
// opens the desk. On a Mac where ScreenWave is not set up yet, an offer under the list opens its window of first steps
// (docs/plans/screenwave-look.md, decision 9).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type DownloadState, type PartNow, api } from '../../api';
import { tr } from '../../i18n';
import { KCube } from '../../kit/icons';
import { Kbd, Row, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { openCube } from '../../shell/cube';
import { dictationKeyLabel, useDictation } from '../../voice/dictation';
import { keyLabel, useTalkKeyChoice } from '../../voice/talk-key';
import { SCREEN_NAME, askTouchSetup, touchOffered, touchReady, useTouch } from '../../voice/touch';
import { ScreenOrb } from '../../kit/screen-orb';
import { LiveFace, useParts } from './hi';
import { useOnboarding } from './nav';
import { type MoreDone, useMoreDone } from './more';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hi.css';

/** The downloads going on, by the names of their models where known: «Parakeet v3 48%». */
function useDownloads(): string[] {
    const [going, setGoing] = useState<string[]>([]);
    useEffect(() => {
        let alive = true;
        const read = () =>
            api.models().then(
                (view) => {
                    if (!alive) return;
                    const name = (entry: DownloadState) =>
                        [...view.asr, ...view.tts].find((card) => card.id === entry.id || ('model' in card && card.model === entry.id))?.title ?? entry.id;
                    setGoing(
                        view.downloads
                            .filter((entry) => entry.state === 'downloading')
                            .map((entry) => (entry.total > 0 ? `${name(entry)} ${Math.round((entry.bytes / entry.total) * 100)}%` : name(entry))),
                    );
                },
                () => undefined,
            );
        void read();
        const timer = window.setInterval(() => void read(), 3000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, []);
    return going;
}

/** What «Ещё можно» really connected, in words: «агент, телефон». */
function moreWords(done: MoreDone[]): string[] {
    const words = tr.onbHub.done.picked;
    const of: Record<MoreDone, string> = { agent: words.agent, phone: words.phone, speaker: words.speaker, tools: words.tools, turbo: words.turbo, awake: words.awake, wake: words.wake };
    return done.map((what) => of[what]);
}

/** A part's name, and «готовится» with its percent while it gets ready. */
function partValue(part: PartNow | undefined): ComponentChildren {
    const t = tr.onbHub.done;
    if (!part || part.side === 'none' || !part.title) return <span class="k-sub">{t.notChosen}</span>;
    return (
        <>
            {part.title}
            {part.state === 'preparing' && <span class="k-sub">{part.progress !== undefined ? `${t.preparing} ${Math.round(part.progress)}%` : t.preparing}</span>}
        </>
    );
}

function Line({ name, children }: { name: string; children: ComponentChildren }) {
    return (
        <div class="oh6-row">
            <b>{name}</b>
            <span>{children}</span>
        </div>
    );
}

export function DoneStep() {
    const t = tr.onbHub.done;
    const onboarding = useOnboarding();
    const downloads = useDownloads();
    const parts = useParts();
    const talk = useTalkKeyChoice();
    const dictation = useDictation();
    const more = moreWords(useMoreDone());
    const panel = usePanel();
    useTouch();
    const offerScreen = touchOffered() && !touchReady();
    return (
        <div class="oh1 oh6">
            <section class="oh1-hello">
                <LiveFace pose="happy" />
                <h1 class="h1 oh1-title">{t.title}</h1>
                <p class="lead">{t.lead}</p>
            </section>
            <section class="oh1-side">
                <div class="oh1-card oh6-list" role="group" aria-label={t.listLabel}>
                    <Line name={t.talk}>
                        <Kbd>{keyLabel(talk)}</Kbd>
                    </Line>
                    {dictation?.app && (
                        <Line name={t.dictation}>
                            {dictation.settings.on ? <Kbd>{dictationKeyLabel(dictation.settings.key, dictation.os)}</Kbd> : <span class="k-sub">{t.dictationOff}</span>}
                        </Line>
                    )}
                    {parts && (
                        <>
                            <Line name={t.thinking}>{partValue(parts.thinking)}</Line>
                            <Line name={t.voice}>{partValue(parts.voice)}</Line>
                        </>
                    )}
                    <Line name={t.more}>{more.length > 0 ? more.join(', ') : <span class="k-sub">{t.moreNone}</span>}</Line>
                </div>
                {downloads.length > 0 && (
                    <p class="k-sub" role="status">
                        {t.downloading}: {downloads.join(', ')}
                    </p>
                )}
                {offerScreen && (
                    <div class="oh6-catalog">
                        <Row
                            icon={
                                <ScreenOrb size={28} />
                            }
                            title={SCREEN_NAME}
                            sub={tr.touch.cardOffSub}
                            onClick={() => {
                                askTouchSetup();
                                onboarding.leave();
                                panel.go('settings', 'touch');
                            }}
                        />
                    </div>
                )}
                <div class="oh6-catalog">
                    <Row
                        icon={
                            <Tile>
                                <KCube size={18} />
                            </Tile>
                        }
                        title={t.catalogOpen}
                        sub={t.catalog}
                        onClick={() => {
                            onboarding.leave();
                            openCube('catalog');
                        }}
                    />
                </div>
            </section>
        </div>
    );
}
