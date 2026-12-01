// The speaker's own short page (docs/plans/one-interface-devices.md, stage D8; board `PhSpeaker`): a speaker that hears
// for a hub, opened by its own address, shows whose home it is, its link with the hub, who answers and its version,
// «Открыть дом», and what can be done on the speaker itself: «Страховка» and «Отдать голос Яндексу». Every other
// setting of the speaker is in the home's window of the speaker. It appears once that speaker's DuoWave is updated.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import type { Health } from '../api';
import { tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { KSpeakerPill } from '../kit/areas/set-home';
import { Button, Note, Row, Section, State, Tile, Toggle } from '../kit/parts';
import { ask } from '../ui/confirm';
import { modeWord } from './room-card';

import '../kit/areas/devices.css';

/** Where this speaker sends its voice: the hub's address; null — it is not a speaker of another home. */
export type EarOf = { address: string; port: number; name?: string; since: string };

/** Whether this panel's gateway is a speaker that hears for a hub (`GET /api/v1/home/ear`); undefined — still read. */
export function useEarOf(health: Health | null): EarOf | null | undefined {
    const station = health?.placement?.role === 'station';
    const [earOf, setEarOf] = useState<EarOf | null | undefined>(station ? undefined : null);
    useEffect(() => {
        if (!station) {
            setEarOf(null);
            return;
        }
        let alive = true;
        api.homeEar().then(
            (answer) => alive && setEarOf(answer.earOf),
            () => alive && setEarOf(null),
        );
        return () => {
            alive = false;
        };
    }, [station]);
    return earOf;
}

export function SpeakerCard({ earOf, health }: { earOf: EarOf; health: Health | null }) {
    const t = tr.device;
    const [safety, setSafety] = useState<boolean>(health?.placement?.safety !== false);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    const [online, setOnline] = useState<boolean | null>(null);
    const name = health?.gateway?.name ?? tr.setHome.kindStation;
    const version = health?.build?.version;
    const mode = health?.panelMode;
    const home = `http://${earOf.address}:${earOf.port}/panel/`;
    const manage = can('stations.manage');
    // The link with the hub: its /health answers or not.
    useEffect(() => {
        let alive = true;
        const check = (): void => {
            fetch(`http://${earOf.address}:${earOf.port}/health`, { mode: 'no-cors' }).then(
                () => alive && setOnline(true),
                () => alive && setOnline(false),
            );
        };
        check();
        const timer = window.setInterval(check, 30_000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [earOf.address, earOf.port]);
    const run = async (what: string, job: () => Promise<unknown>, done?: string): Promise<void> => {
        setBusy(what);
        setSaid(null);
        try {
            await job();
            if (done) setSaid({ ok: true, text: done });
        } catch (e) {
            setSaid({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    const giveVoice = async (): Promise<void> => {
        const p = tr.placement;
        if (!(await ask({ title: p.giveTitle, text: `${p.giveVoiceGoes} ${p.giveStays} ${p.giveReturn}`, ok: p.giveYandex, danger: true }))) return;
        await run('voice', () => api.giveBack(), p.giveBackDone);
    };
    return (
        <div class="k-speaker-page">
            <header class="k-speaker-head">
                <Tile round>
                    <KSpeakerPill size={24} />
                </Tile>
                <h1 class="k-speaker-title">{name}</h1>
                <p class="k-sub">{t.speakerHears}</p>
            </header>
            <main class="k-speaker-main">
                <Section group>
                    <Row
                        title={t.speakerHub}
                        sub={earOf.name}
                        value={online === null ? undefined : <State tone={online ? 'ok' : 'warn'}>{online ? t.speakerOnLine : t.speakerOffLine}</State>}
                    />
                    {mode && <Row title={t.whoAnswers} value={modeWord(mode)} />}
                    {version && <Row title={t.speakerVersion} value={version} />}
                </Section>
                <div class="k-speaker-open">
                    <Button kind="dark" href={home}>
                        {t.openHome}
                    </Button>
                    <p class="k-sub">{t.openHomeNote}</p>
                </div>
                {manage && (
                    <Section title={t.onSpeaker} group>
                        <Row
                            title={t.safety}
                            sub={t.safetyShort}
                            end={
                                <Toggle
                                    checked={safety}
                                    label={t.safety}
                                    busy={busy === 'safety'}
                                    onChange={(on) => {
                                        setSafety(on);
                                        void run('safety', () => api.setSafety(on)).catch(() => setSafety(!on));
                                    }}
                                />
                            }
                        />
                        <Row
                            title={t.giveVoice}
                            end={
                                <Button size="sm" busy={busy === 'voice'} onClick={() => void giveVoice()}>
                                    {t.giveVoiceButton}
                                </Button>
                            }
                        />
                    </Section>
                )}
                {said && (said.ok ? <Done>{said.text}</Done> : <Note tone="danger">{said.text}</Note>)}
            </main>
            <footer class="k-speaker-foot">{t.duowaveOnSpeaker}</footer>
        </div>
    );
}
