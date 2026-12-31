// A speaker's page (docs/plans/hub-and-devices.md; boards `ASpk`, `BSpk`, `PhSpk`). First what is wrong now with its button
// (away, its voice past DuoWave, its key refused, the hub out of its reach). Then what it does for all devices when it is
// the hub, its own settings (who answers, the character, the word; the name, the memory, the version) and who helps it,
// rows that lead to «Разговор» and «ДиВи». In «Дополнительно»: what it can do, what happened, giving it back by voice, the
// way back to Yandex and out of the home. What a press in the fold answered stands right under it.
//
// A speaker that hears for a hub and a speaker that is the hub have the same rows; the routes differ: the room's mode and
// `?station=` of the placement routes for the first, the gateway's own mode and resources for the second. A speaker that
// waits for a yes has «Разрешить» and «Не пускать» and nothing else. Not shown, the code has nothing behind them (the note
// for later, section 3): «Громкость ответа», «Не беспокоить ночью», «Перезапустить DuoWave на колонке».

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, api, can, problemOf } from '../api';
import type { HomeDevice, MoveJob, PlacementHealth, PlacementView, Station, StationGatewayView } from '../api';
import { pairOf } from '../device-word';
import { deviceTitle, deviceWord, readHomeDevices, useHome } from '../home-devices';
import { tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { KAllDevices, KChat, KCloud, KEdit, KInfo, KMemory, KModel, type KIcon } from '../kit/icons';
import { More } from '../kit/more';
import { Button, DangerRow, Note, Row, Section, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { useHomeStationName } from '../station-name';
import { stationOfferOf, stationUpdateStep } from '../station-update';
import { giverOf } from '../home-updates';
import { offerOf, useHomeUpdates } from '../updates';
import { drawingOf } from '../stations';
import { ask } from '../ui/confirm';
import { VIA_SPEAKER } from '../via';
import { VersionRow } from './device-own';
import { DevDanger, DevPage, DevSection, DevState, DevStateButton, DevSub, DeviceMarks, troubleTitle, useSub } from './device-parts';
import { HelpedBy } from './device-work';
import { StationMemoryCard } from './memory';
import { OtherHubWindow } from './other-hub';
import { MoveProgress, RelinkSheet } from './placement';
import { RoomCharacterRow, RoomModeRow, RoomNote, useRoom } from './room-card';
import { RoutesScreen } from './routes';
import { Where } from './set/where';
import { BackToYandex, LookWindow, SetupSheet, StationModeRow, displayName, lookName, stationOf } from './stations';
import { WordWindow, useSpeakerWord } from './voice-home';

const tile = (Icon: KIcon) => (
    <Tile>
        <Icon size={16} />
    </Tile>
);

type Sub = 'where' | 'word' | 'away' | 'can' | 'mem' | 'happened' | 'name' | 'look' | 'relink';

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

/** «Память» or «ОЗУ» of a speaker: how much is taken as a bar, how much is free in words. */
function FreeRow({ icon, title, freeKb, totalKb, onClick }: { icon: ComponentChildren; title: string; freeKb?: number; totalKb?: number; onClick?: () => void }) {
    if (freeKb === undefined) return null;
    const mb = (kb: number) => tr.ui.sizeMb(Math.round(kb / 1024));
    const taken = totalKb ? Math.min(100, Math.max(0, 100 - (freeKb / totalKb) * 100)) : undefined;
    return (
        <Row
            icon={<Tile>{icon}</Tile>}
            title={title}
            onClick={onClick}
            end={
                <span class="k-free">
                    {taken !== undefined && (
                        <span class="k-free-bar" aria-hidden="true">
                            <span style={{ width: `${taken}%` }} />
                        </span>
                    )}
                    <span class="k-row-value">{totalKb ? tr.device.freeOf(mb(freeKb), mb(totalKb)) : tr.device.memFree(mb(freeKb))}</span>
                </span>
            }
        />
    );
}

/** What the version's row says: what is new for the speaker, or that it goes after the computer that updates it. */
function useVersionWords(id: string, station: StationGatewayView | null, word: 'mac' | 'computer'): { offered?: string; sub?: string } {
    const p = tr.device.page;
    const updates = useHomeUpdates();
    const row = updates?.devices.find((entry) => entry.id === id);
    const giver = row && updates && giverOf(row, updates);
    if (row) return offerOf(row) && offerOf(giver ?? undefined) ? { sub: pairOf(p.speakerFollows, word) } : { offered: offerOf(row) ?? undefined };
    const step = stationUpdateStep(station);
    if (step?.kind === 'computerFirst' || step?.kind === 'follows') return { sub: pairOf(p.speakerFollows, word) };
    return { offered: stationOfferOf(step) ?? undefined };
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

export function SpeakerPage({ device, sub }: { device: HomeDevice; sub?: string }) {
    const panel = usePanel();
    const t = tr.device;
    const p = t.page;
    const { view: devices, several } = useHome();
    const centre = device.roles.includes('centre');
    const homeName = useHomeStationName();
    const room = useRoom(device.device);
    const [open, setOpen] = useSub<Sub>((sub as Sub) ?? null);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    const station = stationOf(device, panel.stations, panel.current, centre);
    const drawing = drawingOf(station?.look, station?.deviceModel);
    const name = (centre ? homeName : undefined) ?? (station ? displayName(station, drawing) : deviceTitle(device));
    const placed = useSpeakerPlacement(device.device, centre);
    const live = placed.station?.live;
    const health: PlacementHealth | undefined = live?.health?.placement ?? placed.own?.health;
    const word = useSpeakerWord();
    const view = can('station.view');
    const manage = can('stations.manage');
    // Who updates this speaker, for the words of its version: the computer that has it in its list.
    const computer = devices?.devices.find((entry) => entry.kind === 'computer');
    const computerWord = computer && deviceWord(computer, false) === 'mac' ? 'mac' : 'computer';
    const versionWords = useVersionWords(device.id, centre ? null : placed.station, computerWord);
    const gone = (): void => panel.go('home', 'devices');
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
    // reboot), then forgets it; the page follows the steps and leads to «Дом» once it is gone. Without SSH (no address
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
                    gone();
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
        gone();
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
    const modeShown = centre ? undefined : (room.room?.mode ?? panel.health?.panelMode);
    const danger = (
        <DevDanger>
            {waits && manage && (
                <DangerRow disabled={busy !== null} onClick={() => setStatus('blocked')}>
                    {t.keepOut}
                </DangerRow>
            )}
            {!centre && manage && placed.station && !voiceAway && (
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
    const version = centre ? panel.health?.build?.version : placed.station?.version;
    const joined = !waits && station?.status !== 'blocked';
    return (
        <DevPage
            title={deviceTitle(device)}
            marks={joined && <DeviceMarks device={device} mine={false} several={several} />}
            lead={joined ? (centre && several ? p.speakerLeadHub : p.speakerLead) : undefined}
            menu={manage && station ? [{ label: t.rename, act: () => setOpen('name') }] : undefined}
            state={
                <>
                    {state}
                    {troubles}
                </>
            }
        >
            {/* A hub that came from a computer can go back to it: said in a home of this speaker alone too. */}
            {view && centre && (several || VIA_SPEAKER || placed.own?.managedBy === 'pc') && (
                <Section title={p.speakerDoes} where={<Where at="all" />} group>
                    <Row
                        icon={
                            <Tile>
                                <KAllDevices size={16} />
                            </Tile>
                        }
                        title={p.keeps}
                        sub={p.speakerKeeps}
                        to={manage ? p.otherHub : undefined}
                        onClick={manage ? () => setOpen('where') : undefined}
                    />
                </Section>
            )}
            {view && !waits && (
                <Section title={p.speakerOwn} where={<Where at={device} />} big>
                    <Section inner title={t.inRoom} group>
                        {centre ? <StationModeRow /> : <RoomModeRow room={room} home={panel.health?.panelMode} />}
                        {device.device && <RoomCharacterRow room={room} />}
                        <Row
                            icon={tile(KChat)}
                            title={p.word}
                            sub={p.wordSub}
                            value={tr.models.quoted(word)}
                            onClick={manage ? () => setOpen('word') : undefined}
                        />
                        {!centre && <Row icon={tile(KCloud)} title={t.whenHubAway} value={device.copy ? t.hubAwayCopy : t.hubAwayAlice} onClick={() => setOpen('away')} />}
                    </Section>
                    {modeShown !== 'own' && <p class="k-sub">{t.whoAnswersNote}</p>}
                    <RoomNote room={room} />
                    <Section inner title={p.speakerSelf} group>
                        {station && <Row icon={tile(KEdit)} title={t.nameLook} value={station.look ? lookName(station.look, drawing) : name} onClick={manage ? () => setOpen(station.look ? 'look' : 'name') : undefined} />}
                        <FreeRow icon={<KMemory size={16} />} title={t.memory} freeKb={health?.data?.freeKb} totalKb={health?.data?.totalKb} />
                        {/* What the apps of a hub take of the ОЗУ is behind its row. */}
                        <FreeRow icon={<KModel size={16} />} title={t.ram} freeKb={health?.memory?.availableKb} totalKb={health?.memory?.totalKb} onClick={centre ? () => setOpen('mem') : undefined} />
                        {version && <VersionRow version={version} {...versionWords} />}
                        {station?.firmware && <Row icon={tile(KInfo)} title={tr.setHome.firmwareRow} value={station.firmware} />}
                    </Section>
                </Section>
            )}
            {view && joined && <HelpedBy />}
            {waits ? (
                danger
            ) : (
                <More id="speaker" inside={centre ? p.foldSpeakerHub : p.foldSpeaker} open={!!sub}>
                    {view && (
                        <DevSection title={t.ownSpeaker}>
                            <Row title={t.canDo} onClick={() => setOpen('can')} />
                            {!centre && manage && placed.station && <Row title={t.whatHappened} value={t.whatHappenedValue} onClick={() => setOpen('happened')} />}
                        </DevSection>
                    )}
                    <VoicePhrases />
                    {danger}
                </More>
            )}
            {/* Under the fold: beside the row pressed while it is open, in sight when it is closed. */}
            {job && <MoveProgress job={job} />}
            {said && (said.ok ? <Done>{said.text}</Done> : <Note tone="danger">{said.text}</Note>)}
            {open === 'where' && <OtherHubWindow onClose={() => setOpen(null)} />}
            {open === 'name' && station && <SetupSheet station={station} start="name" onClose={() => setOpen(null)} onChanged={() => undefined} onLater={() => setOpen(null)} />}
            {open === 'look' && station && <LookWindow station={station} onClose={() => setOpen(null)} />}
            {open === 'word' && <WordWindow onClose={() => setOpen(null)} />}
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
                    <RoutesScreen health={panel.health} catalog={panel.catalog} title={t.canDo} bare onLeave={() => setOpen(null)} />
                </DevSub>
            )}
            {open === 'mem' && centre && (
                <DevSub title={t.ram} onClose={() => setOpen(null)}>
                    <StationMemoryCard />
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
        </DevPage>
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
                            {inspected.running ? p.running : inspected.disabled && inspected.fired ? p.disabledBySafety : p.notRunning} {inspected.local ? p.voiceGoesIn : p.voiceNotIn}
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
