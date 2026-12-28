// A speaker's window (docs/plans/one-interface-devices.md, stage D5; docs/plans/settings-simple.md). In sight: what is
// wrong now with its button (away, its voice past DuoWave, its key refused, the hub out of its reach), who answers, the
// character, hearing and the word. In «Дополнительно»: its name and look, the voice, what it does while the hub is away,
// what it can do, memory and update, what happened, giving it back by voice, «Опасное» last. What a press in the fold
// answered stands right under it. A speaker that hears for a hub and a speaker that is the hub have the same rows; the
// routes differ: the room's mode and `?station=` of the placement routes for the first, the gateway's own mode and
// resources for the second. A speaker that waits for a yes has «Разрешить» and «Не пускать» and no fold. Rows about
// Yandex stand only at a Yandex Station. Not shown, the code has nothing behind them (the note for later, section 3):
// «Громкость ответа», «Не беспокоить ночью», «Перезапустить DuoWave на колонке».

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, api, can, problemOf } from '../api';
import type { HomeDevice, HomeDevices, MoveJob, PlacementView, Station, StationGatewayView } from '../api';
import { readHomeDevices } from '../home-devices';
import { tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { More } from '../kit/more';
import { Button, DangerRow, Note, Row, Section, Segments, SkeletonRows, State, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { useHomeStationName } from '../station-name';
import { stationUpdateStep } from '../station-update';
import { drawingOf } from '../stations';
import { timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { DevDanger, DevSection, DevState, DevStateButton, DevSub, DevWindow, deviceName, roleChip, troubleTitle, useSub } from './device-parts';
import { StationMemoryCard } from './memory';
import { HomeVoiceChoice } from './models';
import { RoomCharacterRow, RoomModeRow, RoomNote, useRoom } from './room-card';
import { MoveProgress, RelinkSheet } from './placement';
import { RoutesScreen } from './routes';
import { Updates } from './house';
import { BackToYandex, LookWindow, SetupSheet, StationModeRow, displayName, lookName, stationOf } from './stations';
import { WordRow, WordWindow } from './voice-home';

type Sub = 'word' | 'voice' | 'away' | 'can' | 'mem' | 'happened' | 'name' | 'look' | 'wordList' | 'relink';

/** A speaker's placement at this hub (`GET /api/v1/placement?station=`): its version, memory, safety; null — none here. */
function useSpeakerPlacement(key: string | undefined, centre: boolean): { station: StationGatewayView | null; own: PlacementView | null; read: () => void } {
    const [view, setView] = useState<PlacementView | null>(null);
    const alive = useRef(true);
    const read = (): void => {
        api.placement(centre ? undefined : key).then(
            (fresh) => alive.current && setView(fresh),
            (e) => alive.current && e instanceof ApiError && setView(null),
        );
    };
    useEffect(() => {
        alive.current = true;
        if (!key && !centre) return;
        read();
        const timer = window.setInterval(read, 15_000);
        return () => {
            alive.current = false;
            window.clearInterval(timer);
        };
    }, [key, centre]);
    if (!view) return { station: null, own: null, read };
    if (centre) return { station: null, own: view.role === 'station' ? view : null, read };
    const station = view.station?.key === key ? view.station : (view.stations?.find((entry) => entry.key === key) ?? null);
    return { station: station?.record ? station : null, own: null, read };
}

/** «свободно 31 МБ из 87»: free and total of a speaker's storage or RAM, in kilobytes. */
function freeOf(freeKb?: number, totalKb?: number): string | undefined {
    if (freeKb === undefined) return undefined;
    const mb = (kb: number) => `${Math.round(kb / 1024)} МБ`;
    return totalKb ? tr.device.freeOf(mb(freeKb), mb(totalKb)) : tr.device.memFree(mb(freeKb));
}

/**
 * «Вернуть голосом»: the emergency words the gateway hears before anything else (gateway/uniproxy/rescue.rs), on view
 * at the speaker — for the day the panel does not open. Whole phrases only: the gateway takes nothing in between.
 */
function VoicePhrases() {
    const t = tr.device;
    return (
        <>
            <Section title={t.phrasesTitle} group>
                <Row title={t.phraseGiveBack} sub={t.phraseGiveBackSub} />
                <Row title={t.phraseYandexMode} sub={t.phraseYandexModeSub} />
            </Section>
            <p class="k-sub">{t.phrasesLead}</p>
        </>
    );
}

export function SpeakerWindow({ device, devices, centre, sub, onClose }: { device: HomeDevice; devices: HomeDevices; centre: boolean; sub?: string; onClose: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const homeName = useHomeStationName();
    const room = useRoom(device.device);
    const [open, setOpen] = useSub<Sub>((sub as Sub) ?? null);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    const station = stationOf(device, panel.stations, panel.current, centre);
    const drawing = drawingOf(station?.look, station?.deviceModel);
    const name = (centre ? homeName : undefined) ?? (station ? displayName(station, drawing) : deviceName(device, false));
    const placed = useSpeakerPlacement(device.device, centre);
    const live = placed.station?.live;
    const health = live?.health?.placement ?? placed.own?.health;
    const several = devices.devices.length > 1;
    const view = can('station.view');
    const manage = can('stations.manage');
    const yandex = device.kind === 'station';
    const hub = devices.devices.find((entry) => entry.id === devices.centre);
    const act = async (what: string, job: () => Promise<unknown>, done?: string): Promise<void> => {
        setBusy(what);
        setSaid(null);
        try {
            await job();
            if (done) setSaid({ ok: true, text: done });
            placed.read();
            await readHomeDevices();
        } catch (e) {
            setSaid({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    const setStatus = (status: Station['status']): void => {
        if (!station) return;
        void act(status, () => api.updateStation(station.device, { status }));
    };
    // «Убрать из дома»: whatever the speaker is here — an ear whose voice comes to this hub, a speaker with a gateway of
    // its own — the hub takes DuoWave off it over SSH (the move `away`: uninstall.sh, the voice back with Yandex, a
    // reboot), then forgets it; the window follows the steps and closes once it is gone. Without SSH (no address
    // known, or the move fails) it can only be kept out: its sockets cut, a new one refused, the speaker silent.
    const address = placed.station?.record?.address ?? station?.lastAddress ?? undefined;
    const [job, setJob] = useState<MoveJob | null>(null);
    useEffect(() => {
        if (!job || job.status !== 'running') return;
        const timer = window.setInterval(() => {
            api.moveJob(job.id)
                .then(async (next) => {
                    setJob(next);
                    if (next.status !== 'done') return;
                    await readHomeDevices();
                    onClose();
                })
                .catch(() => undefined);
        }, 1500);
        return () => window.clearInterval(timer);
    }, [job?.id, job?.status]);
    const keepOut = (): void => {
        if (station) void act('blocked', () => api.updateStation(station.device, { status: 'blocked' }));
    };
    const remove = async (): Promise<void> => {
        if (address) {
            if (!(await ask({ title: t.removeSpeakerTitle(name), text: t.removeSpeakerText, ok: t.removeSpeakerOk, danger: true }))) return;
            await act('remove', async () => setJob(await api.startMove({ to: 'away', address, station: device.device })));
            return;
        }
        if (!(await ask({ title: t.keepOutTitle(name), text: t.keepOutText, ok: t.keepOutOk, danger: true }))) return;
        keepOut();
    };
    // «Забыть без подключения»: a speaker given back already (the emergency words, a reset) is out of SSH's reach —
    // the home forgets it, nothing is tried on it (live 07.12: «Убрать» stopped at «unreachable» for good).
    const forget = async (): Promise<void> => {
        if (!(await ask({ title: t.forgetTitle(name), text: t.forgetText, ok: t.forgetOk, danger: true }))) return;
        if (address) {
            await act('forget', async () => setJob(await api.startMove({ to: 'forget', address, station: device.device })));
            return;
        }
        if (!station) return;
        await act('forget', () => api.forgetStation(station.device));
        onClose();
    };
    const removing = job?.status === 'running';
    // A speaker waiting for a yes has «Не пускать»; one kept out can still be taken off, when there is where to go.
    const removable = !centre && manage && (station ? station.status === 'approved' || (station.status === 'blocked' && !!address) : !!address);
    // Forgetting needs nothing of the speaker: a kept-out one without an address goes from the list too.
    const forgettable = !centre && manage && (station ? station.status !== 'pending' : !!address);
    // The state line: a speaker that asks to join, one kept out, one away.
    const state =
        station?.status === 'pending' ? (
            <DevState
                title={t.waitsTitle}
                text={t.waitsText}
                action={manage && <DevStateButton busy={busy === 'approved'} onClick={() => setStatus('approved')}>{t.allow}</DevStateButton>}
            />
        ) : station?.status === 'blocked' ? (
            <DevState
                tone="off"
                title={t.blockedTitle}
                text={t.blockedText}
                action={manage && <DevStateButton busy={busy === 'approved'} onClick={() => setStatus('approved')}>{t.letAgain}</DevStateButton>}
            />
        ) : device.state === 'offline' || device.state === 'asleep' ? (
            <DevState
                title={troubleTitle(device)}
                text={t.speakerOfflineText}
                action={!centre && manage && placed.station && <DevStateButton onClick={() => setOpen('happened')}>{t.checkNow}</DevStateButton>}
            />
        ) : null;
    const waits = station?.status === 'pending';
    // What is wrong with an answering speaker, in the hub's words (crates/duowave-pc/src/placement/watch.rs, `warnings`).
    // Its silence is the state line above; the safeguard that worked once is told in «Что случилось».
    const trouble = (kind: StationGatewayView['warnings'][number]['kind']): string | undefined => (waits ? undefined : placed.station?.warnings.find((warning) => warning.kind === kind)?.text);
    const [voiceAway, keyRefused, unreached] = [trouble('voiceAway'), trouble('keyRefused'), trouble('unreached')];
    const troubles = (
        <>
            {voiceAway && (
                <DevState
                    title={t.voicePast}
                    text={voiceAway}
                    action={
                        !centre &&
                        manage && (
                            <DevStateButton busy={busy === 'voice'} onClick={() => void act('voice', () => api.stationVoice('local', device.device), t.voiceBackDone)}>
                                {t.giveVoiceBack}
                            </DevStateButton>
                        )
                    }
                />
            )}
            {keyRefused && (
                <DevState
                    title={t.keyRefused}
                    text={keyRefused}
                    action={manage && placed.station?.record && <DevStateButton onClick={() => setOpen('relink')}>{tr.placement.relink}</DevStateButton>}
                />
            )}
            {unreached && <DevState title={t.hubUnreached} text={unreached} />}
        </>
    );
    const word = <WordValue />;
    const memValue = freeOf(health?.data?.freeKb);
    const modeShown = centre ? undefined : (room.room?.mode ?? panel.health?.panelMode);
    const danger = (
        <DevDanger>
            {waits && manage && (
                <DangerRow disabled={busy !== null} onClick={() => setStatus('blocked')}>
                    {t.keepOut}
                </DangerRow>
            )}
            {!centre && manage && yandex && placed.station && !voiceAway && (
                <Row
                    title={t.giveVoice}
                    sub={t.giveVoiceSub}
                    end={
                        <Button size="sm" busy={busy === 'voice'} onClick={() => void act('voice', () => api.stationVoice('yandex', device.device), t.giveVoiceDone)}>
                            {t.giveVoiceButton}
                        </Button>
                    }
                />
            )}
            {centre && can('station.mode') && panel.health?.panelMode !== 'relay' && <BackToYandex />}
            {removable && (
                <DangerRow disabled={busy !== null || removing} onClick={() => void remove()}>
                    {t.removeFromHome}
                </DangerRow>
            )}
            {forgettable && (
                <Row
                    title={t.forgetRow}
                    sub={t.forgetRowSub}
                    end={
                        <Button size="sm" busy={busy === 'forget'} disabled={busy !== null || removing} onClick={() => void forget()}>
                            {t.forgetOk}
                        </Button>
                    }
                />
            )}
            {job?.status === 'failed' && manage && station?.status === 'approved' && (
                <Row
                    title={t.keepOutOnly}
                    sub={t.keepOutOnlySub}
                    end={
                        <Button size="sm" busy={busy === 'blocked'} disabled={busy !== null} onClick={keepOut}>
                            {t.keepOutOk}
                        </Button>
                    }
                />
            )}
        </DevDanger>
    );
    return (
        <>
            <DevWindow
                device={device}
                name={name}
                mine={false}
                chip={several ? roleChip(device) : null}
                menu={manage && station ? [{ label: t.rename, act: () => setOpen('name') }] : undefined}
                state={
                    <>
                        {state}
                        {troubles}
                    </>
                }
                onClose={onClose}
            >
                {view && !waits && (
                    <>
                        <Section title={t.inRoom} group>
                            {centre ? <StationModeRow /> : <RoomModeRow room={room} home={panel.health?.panelMode} />}
                            {device.device && <RoomCharacterRow room={room} />}
                            <Row title={t.hearWord} value={word} onClick={() => setOpen('word')} />
                        </Section>
                        {modeShown !== 'own' && <p class="k-sub">{t.whoAnswersNote}</p>}
                        <RoomNote room={room} />
                    </>
                )}
                {waits ? (
                    danger
                ) : (
                    <More id="speaker" inside={t.foldSpeaker} open={!!sub}>
                        {view && (
                            <DevSection title={t.ownSpeaker}>
                                {station && <Row title={t.nameLook} value={station.look ? lookName(station.look, drawing) : name} onClick={() => setOpen(station.look ? 'look' : 'name')} />}
                                {can('models.manage') && <Row title={t.voice} onClick={() => setOpen('voice')} />}
                                {!centre && <Row title={t.whenHubAway} value={device.copy ? t.hubAwayCopy : t.hubAwayAlice} onClick={() => setOpen('away')} />}
                                {yandex && <Row title={t.canDo} onClick={() => setOpen('can')} />}
                                {(placed.station || centre) && <Row title={t.memUpdate} value={memValue} onClick={() => setOpen('mem')} />}
                                {!centre && manage && placed.station && <Row title={t.whatHappened} value={t.whatHappenedValue} onClick={() => setOpen('happened')} />}
                                {station?.firmware && <Row title={tr.setHome.firmwareRow} value={station.firmware} />}
                            </DevSection>
                        )}
                        {yandex && <VoicePhrases />}
                        {danger}
                    </More>
                )}
                {/* Under the fold: beside the row pressed while it is open, in sight when it is closed. */}
                {job && <MoveProgress job={job} />}
                {said && (said.ok ? <Done>{said.text}</Done> : <Note tone="danger">{said.text}</Note>)}
            </DevWindow>
            {open === 'name' && station && <SetupSheet station={station} start="name" onClose={() => setOpen(null)} onChanged={() => undefined} onLater={() => setOpen(null)} />}
            {open === 'look' && station && <LookWindow station={station} onClose={() => setOpen(null)} />}
            {open === 'word' && <HearWordWindow centre={centre} hubName={hub ? deviceName(hub, false) : ''} onClose={() => setOpen(null)} onWords={() => setOpen('wordList')} />}
            {open === 'wordList' && <WordWindow onClose={() => setOpen('word')} />}
            {open === 'voice' && (
                <DevSub title={t.voiceSection} about={t.voiceLead} onClose={() => setOpen(null)}>
                    <HomeVoiceChoice titled={false} />
                </DevSub>
            )}
            {open === 'away' && (
                <DevSub title={t.whenHubAway} about={t.hubAwayLead} onClose={() => setOpen(null)}>
                    <Note>{device.copy ? t.hubAwayCopyText : t.hubAwayNoCopyText}</Note>
                    {manage && placed.station && health && (
                        <Section group>
                            <Row
                                title={t.safety}
                                sub={t.safetySub}
                                end={
                                    <Toggle
                                        checked={health.safety !== false}
                                        label={t.safety}
                                        disabled={!live?.reachable}
                                        busy={busy === 'safety'}
                                        onChange={(on) => void act('safety', () => api.setSafety(on, device.device))}
                                    />
                                }
                            />
                        </Section>
                    )}
                </DevSub>
            )}
            {open === 'can' && (
                <DevSub title={t.canDo} onClose={() => setOpen(null)} wide>
                    <RoutesScreen health={panel.health} catalog={panel.catalog} title={t.canDo} bare />
                </DevSub>
            )}
            {open === 'mem' && (
                <DevSub title={t.memUpdate} onClose={() => setOpen(null)}>
                    {centre ? (
                        <>
                            <StationMemoryCard />
                            <Updates />
                        </>
                    ) : placed.station ? (
                        <SpeakerMemUpdate station={placed.station} busy={busy} act={act} />
                    ) : (
                        <SkeletonRows rows={3} label={t.reading} />
                    )}
                </DevSub>
            )}
            {open === 'relink' && placed.station?.record && (
                <RelinkSheet
                    station={placed.station.key}
                    address={placed.station.record.address}
                    onClose={() => setOpen(null)}
                    onLinked={() => {
                        setOpen(null);
                        placed.read();
                    }}
                />
            )}
            {open === 'happened' && placed.station && <HappenedWindow device={device} live={placed.station.live} onClose={() => setOpen(null)} />}
        </>
    );
}

/** «слово «Алиса»»: the word the speaker answers to now. */
function WordValue() {
    return <span class="k-dev-word">{tr.device.wordValue(tr.wizard.alice)}</span>;
}

/**
 * «Слух и слово» (board `DevSub`, the second column): the word, who recognises speech, where the voice goes. «Кто
 * распознаёт речь» is one switch for the whole home and works only in «Алиса + ваш ИИ» (the note for later, section 3,
 * item 7): the window shows the home's value and says so.
 */
function HearWordWindow({ centre, hubName, onClose, onWords }: { centre: boolean; hubName: string; onClose: () => void; onWords: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const health = panel.health;
    const [ear, setEar] = useState<boolean | undefined>(health?.yandexEar);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const may = can('station.mode');
    const gatewayMode = health?.panelMode === 'gateway';
    const pick = async (on: boolean): Promise<void> => {
        if (!may || busy || on === ear) return;
        setBusy(true);
        setProblem(null);
        setEar(on);
        try {
            setEar((await api.setYandexEar(on)).yandexEar);
        } catch (e) {
            setEar(!on);
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <DevSub title={t.hearWord} onClose={onClose}>
            <Section title={t.wordSection} group>
                <WordRow onOpen={onWords} />
            </Section>
            {ear !== undefined && (
                <Section title={t.recognises}>
                    <Segments<'home' | 'yandex'>
                        fill
                        label={t.recognises}
                        value={ear ? 'yandex' : 'home'}
                        onChange={(value) => void pick(value === 'yandex')}
                        items={[
                            { id: 'home', label: t.recogniseHome, disabled: !may || busy || !gatewayMode },
                            { id: 'yandex', label: t.recogniseYandex, disabled: !may || busy || !gatewayMode },
                        ]}
                    />
                    <p class="k-sub">{[t.recogniseNote, t.recogniseWholeHome, gatewayMode ? '' : t.recogniseOnlyGateway].filter(Boolean).join(' ')}</p>
                    {problem && <Note tone="danger">{problem}</Note>}
                </Section>
            )}
            {!centre && hubName && (
                <Section title={t.voiceGoes} group>
                    <Row title={t.voiceGoesHub} value={hubName} />
                </Section>
            )}
        </DevSub>
    );
}

/**
 * «Память и обновление» of a speaker that hears for the hub (board `DevSub`, the third column): its storage and RAM,
 * Wi-Fi, its version with «Проверить», «Обновлять автоматически», «Страховка».
 */
function SpeakerMemUpdate({ station, busy, act }: { station: StationGatewayView; busy: string | null; act: (what: string, job: () => Promise<unknown>, done?: string) => Promise<void> }) {
    const t = tr.device;
    const p = tr.placement;
    const live = station.live;
    const health = live.health?.placement;
    const record = station.record;
    const memory = health?.memory;
    const step = stationUpdateStep(station);
    const fresh = !step || step.kind === 'follows' || step.kind === 'stationAhead';
    const pressable = step?.kind === 'send' || step?.kind === 'computerFirst';
    const key = station.key;
    return (
        <>
            <Section title={t.stateSection} group>
                <Row title={t.speakerHub} value={live.reachable ? <State tone="ok">{p.online}</State> : <State tone="warn">{live.seenAt ? p.lastSeen(timeAgo(live.seenAt)) : p.offline}</State>} />
                {health?.data && <Row title={t.memory} value={freeOf(health.data.freeKb, health.data.totalKb)} />}
                {memory?.availableKb !== undefined && <Row title={t.ram} value={freeOf(memory.availableKb, memory.totalKb)} />}
            </Section>
            <Section title={t.updateSection} group>
                <Row
                    title={t.versionDuoWave}
                    sub={step?.kind === 'blocked' ? step.why : step && !fresh ? tr.device.versionNew(step.version) : undefined}
                    value={station.version ? `${station.version}${fresh ? ` · ${t.versionFresh}` : ''}` : undefined}
                    end={
                        can('system.update') && pressable ? (
                            <Button size="sm" busy={live.updating || busy === 'update'} onClick={() => void act('update', () => api.updateStationGateway(key))}>
                                {step?.kind === 'send' ? p.updateStation : p.updateBoth}
                            </Button>
                        ) : undefined
                    }
                />
                {can('system.update') && record?.managed && (
                    <Row
                        title={t.autoUpdate}
                        end={<Toggle checked={record.autoUpdate} label={t.autoUpdate} busy={busy === 'auto'} onChange={(on) => void act('auto', () => api.setStationAutoUpdate(on, key))} />}
                    />
                )}
                {can('stations.manage') && health && (
                    <Row
                        title={t.safety}
                        sub={t.safetySub}
                        end={
                            <Toggle
                                checked={health.safety !== false}
                                label={t.safety}
                                disabled={!live.reachable}
                                busy={busy === 'safety'}
                                onChange={(on) => void act('safety', () => api.setSafety(on, key))}
                            />
                        }
                    />
                )}
            </Section>
            {live.updateNote && <Note>{live.updateNote}</Note>}
            {live.updateError && <Note tone="danger">{p.updateFailed(live.updateError)}</Note>}
        </>
    );
}

/** «Что случилось»: the speaker tells about itself through its shell, even when DuoWave on it does not answer. */
function HappenedWindow({ device, live, onClose }: { device: HomeDevice; live: StationGatewayView['live']; onClose: () => void }) {
    const t = tr.device;
    const p = tr.placement;
    const [busy, setBusy] = useState<string | null>(null);
    const [answer, setAnswer] = useState<{ ok: boolean; text: string } | null>(null);
    const [inspected, setInspected] = useState<Inspected | null>(null);
    const inspect = async (): Promise<void> => {
        setBusy('inspect');
        setAnswer(null);
        try {
            setInspected(await api.inspectStation(device.device));
        } catch (e) {
            setAnswer({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    const retry = async (): Promise<void> => {
        setBusy('retry');
        setAnswer(null);
        try {
            await api.retryStation(device.device);
            setAnswer({ ok: true, text: p.retried });
        } catch (e) {
            setAnswer({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    useEffect(() => {
        void inspect();
    }, [device.device]);
    return (
        <DevSub
            title={t.whatHappened}
            about={t.happenedLead}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button busy={busy === 'inspect'} onClick={() => void inspect()}>
                        {t.checkNow}
                    </Button>
                    <Button kind="dark" busy={busy === 'retry'} onClick={() => void retry()}>
                        {t.retry}
                    </Button>
                </>
            }
        >
            {live.error && <Note tone="warn">{live.error}</Note>}
            {!inspected && busy === 'inspect' && <SkeletonRows rows={3} label={t.reading} />}
            {inspected && (
                <>
                    {!inspected.installed && <Note tone="warn">{p.notInstalled}</Note>}
                    {inspected.programMissing && <Note tone="warn">{p.programMissing}</Note>}
                    {inspected.installed && (
                        <p class="k-text">
                            {inspected.running ? p.running : inspected.disabled ? p.disabledBySafety : p.notRunning} {inspected.local ? p.voiceGoesIn : p.voiceNotIn}
                        </p>
                    )}
                    {inspected.fired && <Note tone="warn">{p.fired(inspected.fired)}</Note>}
                    {inspected.voiceChanges && (
                        <Section title={p.voiceChanges}>
                            <pre class="k-set-home-place-log">{inspected.voiceChanges}</pre>
                        </Section>
                    )}
                    {inspected.log && (
                        <Section title={p.logTitle}>
                            <pre class="k-set-home-place-log">{inspected.log}</pre>
                        </Section>
                    )}
                </>
            )}
            {answer && (answer.ok ? <Done>{answer.text}</Done> : <Note tone="danger">{answer.text}</Note>)}
        </DevSub>
    );
}

type Inspected = Awaited<ReturnType<typeof api.inspectStation>>;
