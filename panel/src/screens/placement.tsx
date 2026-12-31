import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { HomeDevice, HomeServerStatus, MoveJob, MoveTo, PlacementHealth, PlacementView, Station, StationGatewayView, api, can, ownApi, problemOf } from '../api';
import { AvailabilityView, FeatureRow, GROUP_TITLES, PLACEMENT_TITLES, Placement, useAvailability } from '../availability';
import { pairOf } from '../device-word';
import { deviceTitle, deviceWord, useHome } from '../home-devices';
import { type BackPlace, backPlace, backStops, goesOn, moverOf, restartsNow, voiceWent } from '../hub-back';
import { type MoveAsk, type OwnSide, backAgain, backSeen, followBack, useBackRun, useOwnSide } from '../hub-back-run';
import { locale, tr } from '../i18n';
import { KCheck, KClose, KComputer, KDown, KExternal, KSpeaker } from '../kit/icons';
import { Button, Chip, ChoiceCard, DangerRow, Field, Input, Note, Row, RowGroup, Section, SkeletonRows, State, StatusDot, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { helperOf } from '../shell/role';
import { stationUpdateStep } from '../station-update';
import { timeAgo } from '../time';
import { Host, Who, solve } from '../truth';
import { ask } from '../ui/confirm';
import { RelinkFields } from '../ui/relink-fields';
import { Sheet, WinSection } from '../ui/sheet';
import { useHomeUpdates } from '../updates';
import { VIA_SPEAKER } from '../via';
import { Command, STATION_INSTALL_COMMAND, problemText } from './connect';
import { DashData, ourBrain, scenarioOf } from './dash-model';
import { NodeIcon, PlacementMap } from './placement-map';
import '../kit/areas/set-home-place.css';

/**
 * «Где работает хаб» (docs/plans/station-placement.md): на компьютере, на колонке или на колонке с компьютером как
 * домашним сервером. Пульт компьютера показывает хаб на колонке, каким его видит компьютер, и переносит хаб; пульт
 * колонки — себя, свой домашний сервер и путь назад к Яндексу без компьютера. Что где доступно — список шлюза.
 *
 * One interface (stage 8): a device's page opens it as a window (`PlacementSheet`, «Связь и доступ» → «Где работает
 * хаб»); a Turbo's own page and the former settings show it as a section (`PlacementCard`). Both are one inner part
 * with its polls, its jobs and the windows that open from it, laid out with the kit: sections of framed rows.
 *
 * The way back of the hub from a speaker is in the speaker's panel (docs/plans/station-update-low-memory.md, «Found on
 * the way»): the window of the computer that moved it is that panel, and the computer is asked past the pass.
 */

const LEVEL_MARK: Record<FeatureRow['pc']['level'], string> = { yes: '✓', partial: '◐', no: '—' };

function mb(kb?: number): string {
    return kb === undefined ? '—' : tr.placement.mb(Math.round(kb / 1024));
}

/** Parts of one sentence: joined, the first letter big, a full stop at the end. Nothing known — nothing said. */
function sentence(parts: string[]): string {
    const text = parts.join(', ');
    return text ? `${text.charAt(0).toUpperCase()}${text.slice(1)}.` : '';
}

/** «Хаб занимает 10 МБ ОЗУ, свободно 61 МБ ОЗУ, в памяти свободно 40 МБ.» — только то, что известно. */
function resources(memory?: { rssKb?: number; availableKb?: number }, data?: { freeKb: number }): string {
    const parts = [];
    if (memory?.rssKb !== undefined) parts.push(tr.placement.holdsMemory(mb(memory.rssKb)));
    if (memory?.availableKb !== undefined) parts.push(tr.placement.freeMemory(mb(memory.availableKb)));
    if (data) parts.push(tr.placement.freeData(mb(data.freeKb)));
    return sentence(parts);
}

function clock(at?: string): string {
    if (!at) return '';
    const date = new Date(at);
    const time = date.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
    return date.toDateString() === new Date().toDateString() ? time : `${date.toLocaleDateString(locale())} ${time}`;
}

/** What an action says when it is done (a quiet line) or when it failed (the gateway's words in a red note). */
function Said({ message }: { message: { ok: boolean; text: string } | null }) {
    if (!message) return null;
    return message.ok ? (
        <p class="k-sub" role="status">
            {message.text}
        </p>
    ) : (
        <Note tone="danger">{message.text}</Note>
    );
}

/** A warning and the buttons that fix it, under its words. */
function Warning({ text, children }: { text: ComponentChildren; children?: ComponentChildren }) {
    return (
        <Note tone="warn">
            <div class="k-set-home-place-note">
                <p>{text}</p>
                {children}
            </div>
        </Note>
    );
}

/**
 * «Где работает хаб» as a window of a device's page: the head says where the hub runs now. `to`: the speaker whose
 * «Сделать хабом» was pressed, and the choice of the place opens at once.
 */
export function PlacementSheet({ to, onClose }: { to?: string; onClose: () => void }) {
    return <PlacementBody to={to} onClose={onClose} />;
}

/** «Где работает хаб» as a section of a page: a Turbo's own page (helper-pc.tsx) and the former settings (places.tsx). */
export function PlacementCard() {
    return <PlacementBody />;
}

/**
 * The one inner part of both: the view and its poll, the move and its poll, the actions with their message, and the
 * windows that open from here (they take the place of the window with «Назад», ui/sheet.tsx). With `onClose` it is a
 * window, without it a section of a page.
 */
function PlacementBody({ to, onClose }: { to?: string; onClose?: () => void }) {
    const t = tr.placement;
    const [view, setView] = useState<PlacementView | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [choosing, setChoosing] = useState(!!to && can('stations.manage'));
    const [inspected, setInspected] = useState<Inspected | null>(null);
    const [job, setJob] = useState<MoveJob | null>(null);
    const [linking, setLinking] = useState(false);
    const [relinking, setRelinking] = useState(false);
    const [unlinking, setUnlinking] = useState(false);
    const [givingBack, setGivingBack] = useState(false);
    // The way back of a hub that is on this speaker.
    const own = useOwnSide();
    const back = useBackPlace(view, own);
    const [backOpen, setBackOpen] = useState<BackOpen | null>(null);
    // While the hub goes back its speaker restarts: the window tells of that alone, nothing else is pressed.
    const moving = goesOn(useBackRun());
    const alive = useRef(true);
    // A move started here is brought into view: the window may be scrolled down to «Сменить, где работает хаб».
    const progress = useRef<HTMLDivElement>(null);
    const follow = useRef(false);

    const read = () =>
        api
            .placement()
            .then((answer) => {
                if (!alive.current) return;
                setView(answer);
                setFailed(null);
                if (!answer.job) return;
                setJob(answer.job);
                // Opened by «Сделать хабом» while the move goes on: its progress, not the choice again.
                if (to) setChoosing(false);
            })
            .catch((e) => {
                if (alive.current) setFailed(problemOf(e));
            });

    useEffect(() => {
        alive.current = true;
        void read();
        const timer = window.setInterval(() => void read(), 15_000);
        return () => {
            alive.current = false;
            window.clearInterval(timer);
        };
    }, []);

    // Пока идёт переход — его шаги чаще.
    useEffect(() => {
        if (!job || job.status !== 'running') return;
        const timer = window.setInterval(() => {
            api.moveJob(job.id)
                .then((next) => {
                    setJob(next);
                    if (next.status !== 'running') void read();
                })
                .catch(() => undefined);
        }, 1500);
        return () => window.clearInterval(timer);
    }, [job?.id, job?.status]);

    useEffect(() => {
        if (!follow.current || !job) return;
        follow.current = false;
        progress.current?.scrollIntoView({ block: 'nearest' });
    }, [job?.id]);

    const act = async (name: string, work: () => Promise<unknown>, done?: string) => {
        setBusy(name);
        setMessage(null);
        try {
            await work();
            if (done) setMessage({ ok: true, text: done });
            await read();
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };

    const mayManage = can('stations.manage');
    const where: Placement | null = view ? (view.role === 'pc' ? (view.station?.record?.placement ?? 'pc') : view.placement) : null;
    const pill = where && <Chip>{PLACEMENT_TITLES[where]}</Chip>;

    const backHead = <BackHead own={own} place={back.place} onOpen={setBackOpen} />;
    const backRow = back.place && <BackRow {...back} place={back.place} onChoose={() => setBackOpen('choose')} />;
    const body = view ? (
        <div class="k-set-home-place-body">
            {backHead}
            {job && (
                <div ref={progress}>
                    <MoveProgress
                        job={job}
                        onReplace={
                            mayManage
                                ? () =>
                                      void act('replace', async () => {
                                          setJob(await api.startMove({ to: job.to, address: job.address, replaceHome: true }));
                                      })
                                : undefined
                        }
                    />
                </div>
            )}
            {moving ? null : view.role === 'station' ? (
                <StationSide view={view} busy={busy} act={act} mayManage={mayManage} backRow={backRow} onGiveBack={() => setGivingBack(true)} onLeave={onClose} />
            ) : (
                <ComputerSide
                    view={view}
                    busy={busy}
                    act={act}
                    mayManage={mayManage}
                    onChoose={() => setChoosing(true)}
                    onInspect={() =>
                        void act('inspect', async () => {
                            setInspected(await api.inspectStation());
                        })
                    }
                    onLink={() => setLinking(true)}
                    onRelink={() => setRelinking(true)}
                    onUnlink={() => setUnlinking(true)}
                />
            )}
            <Said message={message} />
        </div>
    ) : (
        <div class="k-set-home-place-body">
            {backHead}
            {!moving && backRow && <RowGroup>{backRow}</RowGroup>}
            {moving ? null : failed ? <Note tone="danger">{failed}</Note> : <SkeletonRows rows={3} label={tr.ui.loading} />}
        </div>
    );

    // The windows stand next to this one, not inside it: each takes its place with «Назад» and leads back to it.
    const backWindows = <BackWindows own={own} open={backOpen} onOpen={setBackOpen} />;
    const windows = view && (
        <>
            {linking && (
                <LinkSheet
                    onClose={() => setLinking(false)}
                    onLinked={() => {
                        setLinking(false);
                        void read();
                    }}
                />
            )}
            {relinking && view.station?.record && (
                <RelinkSheet
                    station={view.station.key}
                    address={view.station.record.address}
                    onClose={() => setRelinking(false)}
                    onLinked={() => {
                        setRelinking(false);
                        void read();
                    }}
                />
            )}
            {/* A hub on a speaker goes first back to its computer: this window says so itself. */}
            {choosing && view.role === 'pc' && (
                <PlacementChooser
                    view={view}
                    device={to}
                    onClose={() => {
                        setChoosing(false);
                        if (to) onClose?.();
                    }}
                    onStarted={(started) => {
                        follow.current = true;
                        setJob(started);
                        setChoosing(false);
                    }}
                />
            )}
            {inspected && <InspectSheet inspected={inspected} onClose={() => setInspected(null)} />}
            {givingBack && (
                <GiveBackSheet
                    onClose={() => setGivingBack(false)}
                    onConfirm={async () => {
                        await act('giveBack', () => api.giveBack(), t.giveBackDone);
                        setGivingBack(false);
                    }}
                />
            )}
            {unlinking && view.station?.record && (
                <UnlinkSheet
                    onClose={() => setUnlinking(false)}
                    onConfirm={async () => {
                        const address = view.station!.record!.address;
                        await act('yandex', async () => {
                            follow.current = true;
                            setJob(await api.startMove({ to: 'yandex', address }));
                        });
                        setUnlinking(false);
                    }}
                />
            )}
        </>
    );

    // Opened by «Сделать хабом» the choice stands alone: «Назад» leads to that button, not to a window nobody asked for.
    if (onClose && to && choosing && view?.role === 'pc') return <>{windows}</>;
    if (onClose)
        return (
            <>
                <Sheet
                    title={t.gatewayHead}
                    meta={pill}
                    icon={where && (where === 'pc' ? <KComputer size={20} /> : <KSpeaker size={20} />)}
                    onClose={onClose}
                >
                    {body}
                </Sheet>
                {windows}
                {backWindows}
            </>
        );
    if (!view) return null;
    return (
        <>
            <Section title={t.gatewayHead} aside={pill}>
                {body}
            </Section>
            {windows}
            {backWindows}
        </>
    );
}

type Act = (name: string, work: () => Promise<unknown>, done?: string) => Promise<void>;

/** «Что случилось»: колонка о своём хабе — по её оболочке, даже когда сломана сама программа. */
type Inspected = Awaited<ReturnType<typeof api.inspectStation>>;

/**
 * «Разрешить в брандмауэре»: колонка не достучалась до этого компьютера, а он — Windows (тест 21.11: брандмауэр
 * закрыл компьютер, «Турбо нет» видела только колонка). Одно разрешение для частной сети; Windows спросит права.
 */
function AllowFirewall({ act, busy }: { act: Act; busy: string | null }) {
    const [windows, setWindows] = useState(false);
    useEffect(() => {
        let alive = true;
        api.windowsNetwork()
            .then((view) => alive && setWindows(view.windows))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    if (!windows) return null;
    return (
        <div class="k-chips">
            <Button busy={busy === 'firewall'} onClick={() => void act('firewall', () => api.allowWindowsFirewall(), tr.placement.allowFirewallDone)}>
                {tr.placement.allowFirewall}
            </Button>
        </div>
    );
}

/** «Хаб на колонке»: whether it answers this computer, and what it holds or when it did last. */
function HubOnSpeaker({ live }: { live: StationGatewayView['live'] }) {
    const t = tr.placement;
    const health = live.health?.placement;
    return (
        <Row
            title={t.stationTitle}
            value={
                live.reachable ? (
                    <State tone="ok">{t.online}</State>
                ) : live.seenAt ? (
                    <State tone="warn">{t.offline}</State>
                ) : (
                    <State tone="off">{t.silentYet}</State>
                )
            }
            sub={(live.reachable ? resources(health?.memory, health?.data) : live.seenAt ? t.lastSeen(timeAgo(live.seenAt)) : '') || undefined}
        />
    );
}

/** Пульт компьютера: хаб на колонке, каким его видит компьютер. */
function ComputerSide({
    view,
    busy,
    act,
    mayManage,
    onChoose,
    onInspect,
    onLink,
    onRelink,
    onUnlink,
}: {
    view: PlacementView;
    busy: string | null;
    act: Act;
    mayManage: boolean;
    onChoose: () => void;
    onInspect: () => void;
    onLink: () => void;
    onRelink: () => void;
    onUnlink: () => void;
}) {
    const t = tr.placement;
    const station = view.station;
    const record = station?.record;
    const onStation = record && record.placement !== 'pc';
    if (!onStation) {
        return (
            <>
                <RowGroup>
                    <Row title={t.hereTitle} sub={t.hereSub} />
                    {mayManage && <Row title={t.change} sub={t.changeFromPc} onClick={onChoose} />}
                    {mayManage && <Row title={t.alreadyOnStation} sub={t.alreadyOnStationSub} onClick={onLink} />}
                </RowGroup>
                {station?.payload.source === 'none' && <Note tone="warn">{station.payload.note}</Note>}
            </>
        );
    }
    const live = station.live;
    const health = live.health?.placement;
    const step = stationUpdateStep(station);
    const homeServer = health?.homeServer;
    const helping = record.placement === 'stationServer';
    // Что сделает «Обновить колонку»: компьютер ставит ей только свою версию, выпуск новее него — сначала на него
    // (owner 20.11). «Последняя версия» — только когда нового нет нигде.
    const pressable = step?.kind === 'send' || step?.kind === 'computerFirst';
    const stepText =
        step?.kind === 'send'
            ? t.newerGateway(step.version)
            : step?.kind === 'computerFirst'
              ? t.newerRelease(step.version)
              : step?.kind === 'blocked'
                ? step.why
                : step?.kind === 'stationAhead'
                  ? t.stationAhead(step.station, step.computer)
                  : step?.kind === 'follows'
                    ? t.followsComputer(step.version)
                    : live.reachable
                      ? t.latestGateway
                      : undefined;
    const trial = health?.update?.trial;
    const trialFailed = !trial ? health?.update?.trialFailed : null;
    return (
        <>
            {!station.compatible && <Note tone="warn">{t.apiMismatch}</Note>}
            {station.warnings.map((warning) => (
                <Warning key={warning.kind} text={warning.text}>
                    {mayManage && warning.kind === 'silent' && (
                        <div class="k-chips">
                            <Button busy={busy === 'inspect'} onClick={onInspect}>
                                {t.check}
                            </Button>
                            <Button busy={busy === 'retry'} onClick={() => void act('retry', () => api.retryStation(), t.retried)}>
                                {t.retry}
                            </Button>
                        </div>
                    )}
                    {mayManage && warning.kind === 'keyRefused' && (
                        <div class="k-chips">
                            <Button kind="dark" onClick={onRelink}>
                                {t.relink}
                            </Button>
                        </div>
                    )}
                    {mayManage && warning.kind === 'unreached' && <AllowFirewall act={act} busy={busy} />}
                    {mayManage && warning.kind === 'voiceAway' && (
                        <div class="k-chips">
                            <Button busy={busy === 'voice'} onClick={() => void act('voice', () => api.stationVoice('local'), t.voiceBackDone)}>
                                {t.giveVoiceBack}
                            </Button>
                        </div>
                    )}
                </Warning>
            ))}
            <RowGroup>
                <HubOnSpeaker live={live} />
                <Row
                    title={t.pcHelps}
                    sub={!helping ? t.helperOff : homeServer?.state === 'down' ? t.helperDown : t.helperOn}
                    end={
                        <Toggle
                            checked={helping}
                            label={t.pcHelps}
                            disabled={!mayManage || !live.reachable}
                            busy={busy === 'helper'}
                            onChange={(on) => void act('helper', () => api.setStationHelper(on), on ? t.helperSwitchOn : t.helperSwitchOff)}
                        />
                    }
                />
                <Row
                    title={t.stationPanel}
                    sub={<span class="k-mono">{`${record.address}:${record.port}`}</span>}
                    end={
                        <Button href={`http://${record.address}:${record.port}/panel`} target="_blank" icon={<KExternal size={16} />}>
                            {t.open}
                        </Button>
                    }
                />
            </RowGroup>
            <SettingsLine view={view} />
            <WinSection title={t.updatesSection}>
                <RowGroup>
                    <div class="k-set-home-place-stack">
                        <Row title={t.duowaveOnStation} value={station.version} sub={stepText} />
                        {pressable && can('system.update') && (
                            <div class="k-set-home-place-actions">
                                <Button busy={live.updating || busy === 'update'} onClick={() => void act('update', () => api.updateStationGateway(station.key))}>
                                    {live.updating ? t.updating : step.kind === 'send' ? t.updateStation : t.updateBoth}
                                </Button>
                            </div>
                        )}
                    </div>
                    {can('system.update') && record.managed && (
                        <Row
                            title={t.autoUpdate}
                            sub={t.autoUpdateAbout}
                            end={
                                <Toggle
                                    checked={record.autoUpdate}
                                    label={t.autoUpdate}
                                    busy={busy === 'auto'}
                                    onChange={(on) => void act('auto', () => api.setStationAutoUpdate(on))}
                                />
                            }
                        />
                    )}
                    {mayManage && health && (
                        <Row
                            title={t.safety}
                            sub={t.safetyAbout}
                            end={
                                <Toggle
                                    checked={health.safety !== false}
                                    label={t.safety}
                                    disabled={!live.reachable}
                                    busy={busy === 'safety'}
                                    onChange={(on) => void act('safety', () => api.setSafety(on))}
                                />
                            }
                        />
                    )}
                </RowGroup>
                {live.updateNote && <Note>{live.updateNote}</Note>}
                {live.updateError && <Note tone="danger">{t.updateFailed(live.updateError)}</Note>}
                {trial && (
                    <Note>
                        {t.trialOnStation(trial.version, clock(trial.until))}
                        {trial.appsPaused && ` ${t.trialAppsPaused}`}
                    </Note>
                )}
                {trialFailed && (
                    <Note tone="warn">{trialFailed.why === 'rebooted' ? t.trialRebooted(trialFailed.version) : t.trialCrashed(trialFailed.version)}</Note>
                )}
            </WinSection>
            {mayManage && (
                <RowGroup>
                    <Row title={t.change} sub={t.changeFromStation} onClick={onChoose} />
                    <DangerRow disabled={busy === 'yandex'} onClick={onUnlink}>
                        {t.unlink}
                    </DangerRow>
                </RowGroup>
            )}
        </>
    );
}

/**
 * Настройки колонки и их копии (docs/plans/desk.md, этап 4): настройки хранятся на колонке, помощник правит их там, в
 * её окнах, а здесь держит копии.
 */
function SettingsLine({ view }: { view: PlacementView }) {
    const t = tr.placement;
    const station = view.station!;
    const live = station.live;
    // The home's copy (docs/plans/home-and-devices.md, stage 3): this computer takes it at each change of the centre.
    const copied = station.copiedAt;
    return (
        <WinSection title={t.settingsSection}>
            <RowGroup>
                <Row
                    title={t.copyThisPc}
                    sub={station.copyStale ? (copied ? t.copyStale(clock(copied)) : t.copyNone) : t.copyFresh}
                    value={station.copyStale ? <State tone="warn">{copied ? t.copyOld : t.copyNo}</State> : copied ? timeAgo(copied) : undefined}
                />
            </RowGroup>
            {live.syncError && <Note tone="danger">{live.syncError}</Note>}
        </WinSection>
    );
}

/** Пульт колонки: хаб на ней, её домашний сервер, путь назад к Яндексу без компьютера. */
function StationSide({
    view,
    busy,
    act,
    mayManage,
    backRow,
    onGiveBack,
    onLeave,
}: {
    view: PlacementView;
    busy: string | null;
    act: Act;
    mayManage: boolean;
    /** «Сменить, где работает хаб»: under where it works now. */
    backRow: ComponentChildren;
    onGiveBack: () => void;
    /** The window closes before the panel goes to another place. */
    onLeave?: () => void;
}) {
    const t = tr.placement;
    const health = view.health;
    const voiceHere = health.voice?.local !== false;
    const managed =
        view.managedBy === 'pc' ? t.managedPc : view.managedBy === 'yam' ? t.managedYam : view.managedBy === 'yse' ? t.managedYse : t.managedFeed;
    return (
        <>
            {view.state.safetyLast && (
                <Note tone="warn">
                    {t.safetyFired(clock(view.state.safetyLast.at))}
                    {view.state.safetyLast.what === 'previous-version' ? t.safetyPrevious : t.safetyAddress}
                </Note>
            )}
            {/* Хаб со списком помощников (docs/plans/home-and-helpers.md, блок 1): одна строка — всё о них в «Устройствах»;
                колонка 0.11 — прежний переключатель «Компьютер помогает колонке». */}
            <RowGroup>
                <Row title={t.runsOnStation} sub={resources(health.memory, health.data) || undefined} />
                {backRow}
                {health.helpers && <HelpersLine health={health} onLeave={onLeave} />}
            </RowGroup>
            {!health.helpers && <StationHelper mayManage={can('connectors.manage')} onChanged={() => void act('helperRead', async () => undefined)} />}
            <WinSection title={t.settingsSection}>
                <RowGroup>
                    <Row title={t.copyOnPc} sub={t.keptHere} value={health.settingsCopiedAt ? timeAgo(health.settingsCopiedAt) : t.notCopied} />
                </RowGroup>
            </WinSection>
            <WinSection title={t.updatesSection}>
                <RowGroup>
                    <Row title={t.managedTitle} sub={managed} />
                    {mayManage && (
                        <Row
                            title={t.safety}
                            sub={t.safetyAbout}
                            end={
                                <Toggle
                                    checked={view.state.safety}
                                    label={t.safety}
                                    busy={busy === 'safety'}
                                    onChange={(on) => void act('safety', () => api.setSafety(on))}
                                />
                            }
                        />
                    )}
                </RowGroup>
            </WinSection>
            {mayManage && (
                <WinSection title={t.voiceSection}>
                    {voiceHere ? (
                        <RowGroup>
                            <DangerRow disabled={busy === 'giveBack'} onClick={onGiveBack}>
                                {t.giveVoice}
                            </DangerRow>
                        </RowGroup>
                    ) : (
                        <Warning text={t.voiceNotHere}>
                            <div class="k-chips">
                                <Button busy={busy === 'pointLocal'} onClick={() => void act('pointLocal', () => api.pointLocal(), t.voiceBackDone)}>
                                    {t.giveVoiceBack}
                                </Button>
                            </div>
                        </Warning>
                    )}
                </WinSection>
            )}
        </>
    );
}

const STEP_MARK: Record<MoveJob['steps'][number]['state'], (number: number) => ComponentChildren> = {
    done: () => <KCheck size={14} />,
    failed: () => <KClose size={14} />,
    running: () => <span class="k-spinner" />,
    skipped: () => '–',
    pending: (number) => number,
};

/** The steps of a move, as the steps of the board `SetAdd`: a round mark with the number, a tick when done, a spinner
 *  while it runs. Shown here and in screens/home-ears.tsx (a speaker becoming an ear). */
export function MoveProgress({ job, onReplace, children }: { job: MoveJob; onReplace?: () => void; children?: ComponentChildren }) {
    const t = tr.placement;
    const title = t.moveTitles[job.to];
    // Этап 0 плана home-setup-flow: дом колонки затирается только явно — кнопкой с предупреждением.
    const replace = async () => {
        if (!onReplace) return;
        const sure = await ask({ title: t.replaceHomeAsk, text: t.replaceHomeWarn, ok: t.replaceHomeSure, cancel: t.replaceHomeCancel, danger: true });
        if (sure) onReplace();
    };
    const replaceable = job.status === 'failed' && job.code === 'homeOnStation' && !!onReplace;
    // On the way back it tells what the computer does at the end («перезапустится на них»): a failed one does not.
    const note = job.to === 'pc' && job.status === 'failed' ? null : job.note;
    return (
        <section class="k-set-home-place-move" role="status" aria-label={title}>
            <div class="k-set-home-place-move-head">
                <h3 class="k-set-home-place-move-title">{title}</h3>
                {job.status === 'done' ? (
                    <State tone="ok">{t.moveDone}</State>
                ) : job.status === 'failed' ? (
                    <State tone="danger">{t.moveFailed}</State>
                ) : (
                    <State tone="run">{t.moveRunning}</State>
                )}
            </div>
            <ol class="k-set-home-place-steps">
                {job.steps.map((step, at) => (
                    <li key={step.id} class={`is-${step.state}`}>
                        <span class="k-set-home-place-step-mark" aria-hidden="true">
                            {(STEP_MARK[step.state] ?? STEP_MARK.pending)(at + 1)}
                        </span>
                        <span class="k-set-home-place-step-t">{step.id === 'check' && (job.to === 'away' || job.to === 'pc') ? t.stepReach : t.stepTitles[step.id]}</span>
                        <span class={`k-set-home-place-step-state${step.state === 'pending' ? ' k-hide' : ''}`}>{t.stepStates[step.state]}</span>
                    </li>
                ))}
            </ol>
            {(note || job.error || replaceable || children) && (
                <div class="k-set-home-place-move-foot">
                    {note && <p class="k-sub">{note}</p>}
                    {job.error && <Note tone="danger">{problemText(job.error)}</Note>}
                    {replaceable && (
                        <div class="k-chips">
                            <Button onClick={() => void replace()}>{t.replaceHome}</Button>
                        </div>
                    )}
                    {children}
                </div>
            )}
        </section>
    );
}

// ─── The way back from a speaker ─────────────────────────────

/** A window of the way back: the choice of a place, «Связать заново», what the speaker told about itself. */
type BackOpen = 'choose' | 'relink' | { inspected: Inspected };

/** Where the hub of this speaker is taken back from, and the computer that moved it. Null: not read yet, or none did. */
function useBackPlace(view: PlacementView | null, own: OwnSide): { place: BackPlace | null; mover?: HomeDevice } {
    const { view: home, mine } = useHome();
    const updates = useHomeUpdates();
    const mover = moverOf(home, updates?.devices.find((row) => row.hub)?.giver);
    if (view?.role === 'pc') return { place: null };
    const named = !!mover && mover.id === mine?.id;
    const place = !VIA_SPEAKER ? 'elsewhere' : own.view ? backPlace(own.view, own.rights, named) : own.place;
    // DuoWave that came by one command or from another program was moved by no computer.
    return place === 'elsewhere' && view?.managedBy !== 'pc' ? { place: null } : { place, mover };
}

/** «Сменить, где работает хаб» in a speaker's panel: a press at the computer that moved it, elsewhere where that is. */
function BackRow({ place, mover, onChoose }: { place: BackPlace; mover?: HomeDevice; onChoose: () => void }) {
    const t = tr.placement;
    if (place === 'here') return <Row title={t.change} sub={t.changeFromStation} onClick={onChoose} />;
    if (place === 'noRight') return <Row title={t.change} sub={t.backByOwner} />;
    return <Row title={t.change} sub={mover ? pairOf(t.backAt, deviceWord(mover, false))(deviceTitle(mover)) : t.backAtMover} />;
}

/**
 * Over the way back: the move that goes on or has failed, else what stops it before it is started. A speaker that does
 * not answer is looked into and started again over SSH, one that refuses the key is linked anew.
 */
function BackHead({ own, place, onOpen }: { own: OwnSide; place: BackPlace | null; onOpen: (open: BackOpen) => void }) {
    const t = tr.placement;
    const run = useBackRun();
    const [busy, setBusy] = useState<string | null>(null);
    const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
    /** The voice that went to the computer in a failed move is on its way back to the speaker's hub. */
    const [voiceBack, setVoiceBack] = useState(false);
    const progress = useRef<HTMLDivElement>(null);
    useEffect(() => backSeen, []);
    useEffect(() => {
        setVoiceBack(false);
        progress.current?.scrollIntoView({ block: 'nearest' });
    }, [run?.job.id]);
    const act: Act = async (name, work, done) => {
        setBusy(name);
        setMessage(null);
        try {
            await work();
            if (done) setMessage({ ok: true, text: done });
            own.read();
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    const stop = !run && place === 'here' ? backStops(own.view) : null;
    const station = VIA_SPEAKER ?? undefined;
    const halved = run?.state === 'failed' && voiceWent(run) && !voiceBack;
    const giveVoiceBack = () =>
        act(
            'voice',
            async () => {
                await ownApi.stationVoice('local', station);
                setVoiceBack(true);
            },
            t.voiceBackDone,
        );
    return (
        <>
            {run && (
                <div ref={progress}>
                    <MoveProgress job={run.job}>
                        {run.state === 'failed' ? (
                            place !== 'noRight' && (
                                <>
                                    <p class="k-sub">{halved ? t.backHalved : t.backStayed}</p>
                                    <div class="k-chips">
                                        <Button kind="dark" busy={busy === 'again'} onClick={() => void act('again', backAgain)}>
                                            {t.retry}
                                        </Button>
                                        {halved && (
                                            <Button busy={busy === 'voice'} onClick={() => void giveVoiceBack()}>
                                                {t.giveVoiceBack}
                                            </Button>
                                        )}
                                    </div>
                                </>
                            )
                        ) : run.state === 'back' ? (
                            <p class="k-sub">{t.backOpens}</p>
                        ) : (
                            (run.state === 'quiet' || run.job.status === 'done') && <p class="k-sub">{restartsNow(run) ? t.backRestarts : t.backQuiet}</p>
                        )}
                    </MoveProgress>
                </div>
            )}
            {stop === 'silent' && (
                <Warning text={t.backSilent}>
                    <div class="k-chips">
                        <Button busy={busy === 'inspect'} onClick={() => void act('inspect', async () => onOpen({ inspected: await ownApi.inspectStation(station) }))}>
                            {t.check}
                        </Button>
                        <Button busy={busy === 'retry'} onClick={() => void act('retry', () => ownApi.retryStation(station), t.retried)}>
                            {t.retry}
                        </Button>
                    </div>
                </Warning>
            )}
            {stop === 'key' && (
                <Warning text={t.backKey}>
                    <div class="k-chips">
                        <Button kind="dark" onClick={() => onOpen('relink')}>
                            {t.relink}
                        </Button>
                    </div>
                </Warning>
            )}
            <Said message={message} />
        </>
    );
}

/** The windows of the way back, beside the one they were opened from. */
function BackWindows({ own, open, onOpen }: { own: OwnSide; open: BackOpen | null; onOpen: (open: BackOpen | null) => void }) {
    const station = own.view?.station;
    const close = () => onOpen(null);
    if (!open || !own.view || !station?.record) return null;
    if (open === 'relink')
        return (
            <RelinkSheet
                station={station.key}
                address={station.record.address}
                onClose={close}
                onLinked={() => {
                    close();
                    own.read();
                }}
            />
        );
    if (open !== 'choose') return <InspectSheet inspected={open.inspected} onClose={close} />;
    return (
        <PlacementChooser
            view={own.view}
            own={{ station: station.key, rights: own.rights }}
            onClose={close}
            onStarted={(job, asked) => {
                followBack(job, asked);
                close();
            }}
        />
    );
}

/**
 * «Где работает хаб» where the speaker's own panel tells nothing: its hub is away, or it refused this computer. What the
 * computer knows itself, and the way back.
 */
export function HubBackSheet({ onClose }: { onClose: () => void }) {
    const t = tr.placement;
    const own = useOwnSide();
    const moving = goesOn(useBackRun());
    const [open, setOpen] = useState<BackOpen | null>(null);
    const station = own.view?.station;
    return (
        <>
            <Sheet
                title={t.gatewayHead}
                meta={station?.record && <Chip>{PLACEMENT_TITLES[station.record.placement]}</Chip>}
                icon={<KSpeaker size={20} />}
                onClose={onClose}
            >
                <div class="k-set-home-place-body">
                    <BackHead own={own} place={own.place} onOpen={setOpen} />
                    {moving ? null : station ? (
                        <RowGroup>
                            <HubOnSpeaker live={station.live} />
                            {own.place && own.place !== 'elsewhere' && <BackRow place={own.place} onChoose={() => setOpen('choose')} />}
                        </RowGroup>
                    ) : own.error ? (
                        <Note tone="danger">{own.error}</Note>
                    ) : (
                        <SkeletonRows rows={2} label={tr.ui.loading} />
                    )}
                </div>
            </Sheet>
            <BackWindows own={own} open={open} onOpen={setOpen} />
        </>
    );
}

/** Таблица «Что доступно» для одного размещения: что есть, что частично, чего нет — и почему. */
function FeatureList({ rows, placement }: { rows: FeatureRow[]; placement: Placement }) {
    const t = tr.placement;
    const groups = [...new Set(rows.map((row) => row.group))];
    return (
        <>
            {groups.map((group) => (
                <WinSection key={group} title={GROUP_TITLES[group] ?? group}>
                    <ul class="k-group k-set-home-place-list">
                        {rows
                            .filter((row) => row.group === group)
                            .map((row) => {
                                const cell = row[placement];
                                return (
                                    <li key={row.id} class={cell.level === 'no' ? 'is-off' : undefined}>
                                        <span
                                            class={`k-set-home-place-mark is-${cell.level}`}
                                            role="img"
                                            aria-label={cell.level === 'yes' ? t.levelYes : cell.level === 'partial' ? t.levelPartial : t.levelNo}
                                        >
                                            {LEVEL_MARK[cell.level]}
                                        </span>
                                        <span class="k-set-home-place-line">
                                            {row.title}
                                            {cell.note !== 'да' && cell.note !== 'нет' && <span class="k-sub">{cell.note}</span>}
                                        </span>
                                    </li>
                                );
                            })}
                    </ul>
                </WinSection>
            ))}
        </>
    );
}

type MarkKind = 'plus' | 'minus' | 'info';

/** Short lines with a mark: «+» what gets better, «−» what goes away, «·» what stays as it is. */
function MarkList({ items }: { items: Array<[MarkKind, string]> }) {
    return (
        <ul class="k-group k-set-home-place-list">
            {items.map(([kind, text], index) => (
                <li key={index}>
                    <span class={`k-set-home-place-mark is-${kind}`} aria-hidden="true">
                        {kind === 'plus' ? '+' : kind === 'minus' ? '−' : '·'}
                    </span>
                    <span class="k-set-home-place-line">{text}</span>
                </li>
            ))}
        </ul>
    );
}

/** Что будет при каждом размещении — коротко, по четыре строки: выбор другого места не двигает окно. */
const WHAT_KINDS: Record<Placement, MarkKind[]> = {
    pc: ['plus', 'minus', 'info', 'info'],
    station: ['plus', 'minus', 'minus', 'info'],
    stationServer: ['plus', 'plus', 'minus', 'info'],
};
/** The same for a hub that comes back from the speaker: what comes with it and what stays there. */
const BACK_KINDS: MarkKind[] = ['plus', 'info', 'info', 'minus'];

const segTitle = (placement: Placement): string =>
    ({ pc: tr.placement.segPc, station: tr.placement.segStation, stationServer: tr.placement.segStationServer })[placement];

function SegIcon({ placement }: { placement: Placement }) {
    return (
        <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
            {placement === 'stationServer' ? (
                <>
                    <g transform="translate(-3.5 3) scale(0.75)">
                        <NodeIcon host="station" />
                    </g>
                    <g transform="translate(9.5 3) scale(0.65)">
                        <NodeIcon host="pc" />
                    </g>
                </>
            ) : (
                <NodeIcon host={placement === 'pc' ? 'pc' : 'station'} />
            )}
        </svg>
    );
}

/** «Слышит · Думает · Говорит» in the chooser: who does it, and a dot that says whether it stays home or goes out. */
function WhoRow({ label, who }: { label: string; who: Who }) {
    const tone = who.tone === 'own' ? ' is-own' : who.tone === 'off' ? '' : ' is-out';
    return (
        <Row
            compact
            title={label}
            value={
                <span class="k-set-home-place-who" title={who.sub}>
                    <span class={`k-set-home-place-dot${tone}`} aria-hidden="true" />
                    {who.value}
                </span>
            }
        />
    );
}

/** A part that opens by a press: «Или одной командой на колонке», «Что будет доступно». */
function More({ title, children }: { title: string; children: ComponentChildren }) {
    return (
        <details class="k-set-home-place-more">
            <summary>
                <span>{title}</span>
                <KDown size={16} />
            </summary>
            <div class="k-set-home-place-more-body">{children}</div>
        </details>
    );
}

/**
 * «Сменить, где работает хаб»: три варианта, схема, что будет, связь без адресов (решения 2, 6, 7). With `own` it is
 * opened from the speaker's panel: this computer is asked past the pass, with the rights of the person at it.
 */
function PlacementChooser({
    view,
    device,
    own,
    onClose,
    onStarted,
}: {
    view: PlacementView;
    /** The speaker the hub is to move to, when it is named already. */
    device?: string;
    own?: { station: string; rights: string[] };
    onClose: () => void;
    onStarted: (job: MoveJob, asked: MoveAsk) => void;
}) {
    const t = tr.placement;
    const calls = own ? ownApi : api;
    const may = (right: string): boolean => (own ? own.rights.includes(right) : can(right));
    const told = useAvailability();
    const [computers, setComputers] = useState<AvailabilityView | null>(null);
    const availability = own ? computers : told;
    const record = view.station?.record;
    const current: Placement = record?.placement ?? 'pc';
    const [picked, setPicked] = useState<Placement>(current === 'pc' ? 'stationServer' : own ? 'pc' : current);
    const [stations, setStations] = useState<Station[] | null>(null);
    const [address, setAddress] = useState(record?.address ?? '');
    const [gateway, setGateway] = useState('');
    const [editing, setEditing] = useState<{ station: boolean; pc: boolean }>({ station: false, pc: false });
    // Настройки колонки хранятся на ней (docs/plans/desk.md, этап 4): перенос на колонку их туда и кладёт.
    const home = 'station' as const;
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [data, setData] = useState<DashData>({ mode: 'gateway', availability });

    useEffect(() => {
        if (own) void calls.availability().then(setComputers, () => undefined);
        void Promise.all([
            calls.mode().catch(() => null),
            calls.health().catch(() => null),
            may('connectors.view') ? calls.connectors().catch(() => null) : null,
            may('station.view') ? calls.models().catch(() => null) : null,
            may('connectors.view') ? calls.brain().catch(() => null) : null,
        ]).then(([mode, health, connectors, models, brain]) =>
            setData({
                mode: mode?.mode ?? health?.panelMode ?? 'gateway',
                routes: health?.skills?.routes,
                brain: brain?.status ?? health?.brain,
                brainView: brain,
                models,
                connectors: connectors?.connectors ?? null,
                availability,
                yandexEar: mode?.yandexEar ?? health?.yandexEar,
            }),
        );
        void calls
            .stations()
            .then((list) => {
                setStations(list);
                if (!address) {
                    const ready = list.filter((entry) => entry.status === 'approved' && entry.lastAddress);
                    const known = ready.find((entry) => entry.device === device) ?? (device ? undefined : ready[0]);
                    if (known?.lastAddress) setAddress(known.lastAddress);
                }
            })
            .catch(() => setStations([]));
    }, []);

    const to: MoveTo = picked;
    const same = picked === current;
    const onStation = picked !== 'pc';
    // Сборки для колонки здесь нет и взять её неоткуда: перенести на колонку нечего.
    const noBuild = onStation && view.station?.payload.source === 'none';
    const full = { ...data, availability };
    // Окно объясняет, как может работать, а не только как сейчас: облако в схеме считается подключённым даже без
    // ключей. Настоящее состояние — рядом припиской, когда облачного распознавания или голоса на самом деле нет.
    const real = scenarioOf(full, picked);
    const solved = solve({ ...real, cloudEar: true, cloudVoice: true });
    const cloudAssumed = !real.cloudEar || !real.cloudVoice;
    // Имя выбранной модели — на карточку «Модели и агенты»; никакой не выбрано — список примеров.
    const chosen = ourBrain(data.brain);
    const brainName = chosen.usable && chosen.tone === 'cloud' ? chosen.name : undefined;
    const station = stations?.find((entry) => entry.lastAddress === address.trim());
    const pcAddress = gateway.trim() || bestHome(view.homeAddresses ?? [], address.trim());
    const settingsAt: Host = onStation ? 'station' : 'pc';
    // Хаб уже на колонке: «На колонке» ↔ «Колонка + компьютер» — переключатель, без переноса.
    const helperOnly = current !== 'pc' && onStation && picked !== current;
    // From the speaker to this computer: the speaker gives the settings, so without it nothing can start.
    const back = current !== 'pc' && !onStation;
    const stop = back ? backStops(view) : null;
    const willBe = (back ? BACK_KINDS : WHAT_KINDS[picked]).map((kind, index): [MarkKind, string] => [kind, (back ? t.whatBack : t.what[picked])[index]]);

    const start = async () => {
        setBusy(true);
        setError(null);
        try {
            if (helperOnly) {
                await calls.setStationHelper(picked === 'stationServer', own?.station);
                onClose();
                return;
            }
            const asked: MoveAsk = {
                to,
                station: own?.station,
                address: address.trim(),
                gateway: gateway.trim() || undefined,
                settingsHome: onStation ? home : undefined,
            };
            onStarted(await calls.startMove(asked), asked);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const label = busy
        ? t.starting
        : same
          ? t.already
          : helperOnly
            ? picked === 'stationServer'
                ? t.helperTurnOn
                : t.helperTurnOff
            : picked === 'pc'
              ? t.moveToPc
              : picked === 'station'
                ? t.moveToStation
                : t.moveToStationServer;
    const stationAddress = address.trim();
    return (
        <Sheet
            title={t.chooserTitle}
            about={helperOnly ? t.chooserAboutHelper : back ? t.backAbout : t.chooserAboutMove}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} disabled={same || noBuild || !stationAddress || !!stop} onClick={() => void start()}>
                        {label}
                    </Button>
                </>
            }
        >
            {/* The window starts at the choice, not at the switch below that is on (ui/sheet.tsx focuses `aria-checked`). */}
            <div class="k-set-home-place-choices" role="group" aria-label={t.chooserTitle} tabIndex={-1} data-autofocus>
                {(['pc', 'station', 'stationServer'] as const).map((id) => (
                    <ChoiceCard key={id} selected={picked === id} onClick={() => setPicked(id)} title={segTitle(id)} sub={id === current ? t.now : undefined}>
                        <SegIcon placement={id} />
                    </ChoiceCard>
                ))}
            </div>
            {stop && <Note tone="warn">{stop === 'key' ? t.backKey : t.backSilent}</Note>}

            <PlacementMap solved={solved} placement={picked} settingsAt={settingsAt} brainName={brainName} />
            {cloudAssumed && <Note>{t.cloudAssumed}</Note>}

            <RowGroup>
                {/* В «На компьютере» помощь компьютера не нужна — хаб и есть компьютер: строка та же, без переключателя. */}
                <Row
                    title={t.pcHelps}
                    sub={onStation ? (picked === 'stationServer' ? t.helperOnDeferred : t.helperOff) : t.helperNotNeeded}
                    end={
                        onStation ? (
                            <Toggle checked={picked === 'stationServer'} label={t.pcHelps} onChange={(on) => setPicked(on ? 'stationServer' : 'station')} />
                        ) : undefined
                    }
                />
                <Row title={t.settings} sub={onStation ? t.settingsOnStationMini : t.settingsOnPcMini} />
            </RowGroup>

            <WinSection title={t.whoSection} group>
                <WhoRow label={tr.placementMap.hears} who={solved.ear} />
                <WhoRow label={tr.placementMap.thinks} who={solved.brain} />
                <WhoRow label={tr.placementMap.speaks} who={solved.voice} />
            </WinSection>
            {solved.notes.length > 0 && <Note tone="warn">{solved.notes.join(' ')}</Note>}

            <WinSection title={t.whatWillBe}>
                <MarkList items={willBe} />
            </WinSection>

            {!helperOnly && (
                <WinSection title={t.link}>
                    <RowGroup>
                        <div class="k-set-home-place-stack">
                            <Row
                                icon={<StatusDot tone={stationAddress ? 'ok' : 'warn'} />}
                                title={station ? t.stationNamed(station.name) : stationAddress ? t.stationPlain : t.stationNotFound}
                                sub={stationAddress ? (station ? t.foundInStations : <span class="k-mono">{stationAddress}</span>) : t.connectInStations}
                                end={<Button onClick={() => setEditing({ ...editing, station: !editing.station })}>{editing.station ? t.done : t.edit}</Button>}
                            />
                            {(editing.station || !stationAddress) && (
                                <div class="k-set-home-place-field">
                                    <Field label={t.stationAddress} note={stations && !stations.length ? t.noStationsYet : undefined}>
                                        {(id) => (
                                            <Input
                                                id={id}
                                                value={address}
                                                placeholder="192.0.2.23"
                                                inputMode="url"
                                                autocomplete="off"
                                                spellcheck={false}
                                                onInput={(event) => setAddress(event.currentTarget.value)}
                                            />
                                        )}
                                    </Field>
                                </div>
                            )}
                        </div>
                        <div class="k-set-home-place-stack">
                            <Row
                                icon={<StatusDot tone={pcAddress ? 'ok' : 'warn'} />}
                                title={t.pcThis}
                                sub={pcAddress ? t.pcVisible : t.pcNotFound}
                                end={<Button onClick={() => setEditing({ ...editing, pc: !editing.pc })}>{editing.pc ? t.done : t.edit}</Button>}
                            />
                            {(editing.pc || !pcAddress) && (
                                <div class="k-set-home-place-field">
                                    <Field label={t.pcAddress} note={view.homeAddresses?.length ? t.pcOnNetwork(view.homeAddresses.join(', ')) : undefined}>
                                        {(id) => (
                                            <Input
                                                id={id}
                                                value={gateway}
                                                placeholder={pcAddress || '192.0.2.10:3000'}
                                                inputMode="url"
                                                autocomplete="off"
                                                spellcheck={false}
                                                onInput={(event) => setGateway(event.currentTarget.value)}
                                            />
                                        )}
                                    </Field>
                                </div>
                            )}
                        </div>
                        {/* On the way back the key is taken from the speaker for good: nothing to say of it. */}
                        {!back && <Row icon={<StatusDot tone="ok" />} title={t.homeKey} sub={onStation ? t.homeKeyStation : t.homeKeyPc} />}
                    </RowGroup>
                </WinSection>
            )}

            {!helperOnly && (onStation ? <Note tone="warn">{t.keysOnStation}</Note> : <Note>{back ? t.keysBack : t.keysOnPc}</Note>)}
            {/* Ещё один путь на колонку: без этого компьютера, одной строкой в её собственной консоли. */}
            {picked === 'station' && current === 'pc' && (
                <More title={t.stationCommandTitle}>
                    <p class="k-sub">{t.stationCommandAbout}</p>
                    <Command text={STATION_INSTALL_COMMAND} label={t.stationCommandTitle} />
                </More>
            )}
            {availability && (
                <More title={t.availabilityDetails}>
                    <FeatureList rows={availability.table} placement={picked} />
                    {view.station?.payload && onStation && <p class="k-sub">{view.station.payload.note}</p>}
                </More>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/** Адрес ПК в сети колонки — как выберет шлюз (watch.rs, pick_home): те же первые три числа, иначе первый. */
function bestHome(addresses: string[], station: string): string {
    const net = (address: string) => address.split(':')[0].split('.').slice(0, 3).join('.');
    return addresses.find((address) => station && net(address) === net(station)) ?? addresses[0] ?? '';
}

/**
 * «Вернуть колонку Яндексу» с ПК: хаб уходит с колонки совсем, вернуть — только новым переносом. Своё окно: что
 * будет, как вернуться, «Понимаю» и отсчёт 5 секунд на красной кнопке (решение 13).
 */
function UnlinkSheet({ onClose, onConfirm }: { onClose: () => void; onConfirm: () => Promise<void> }) {
    const t = tr.placement;
    const [left, setLeft] = useState(5);
    const [sure, setSure] = useState(false);
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        const timer = window.setInterval(() => setLeft((value) => (value > 0 ? value - 1 : 0)), 1000);
        return () => window.clearInterval(timer);
    }, []);
    return (
        <Sheet
            title={t.unlinkTitle}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button onClick={onClose}>{t.cancel}</Button>
                    <Button
                        kind="danger"
                        busy={busy}
                        disabled={left > 0 || !sure}
                        onClick={() => {
                            setBusy(true);
                            void onConfirm().finally(() => setBusy(false));
                        }}
                    >
                        {busy ? t.restarting : `${t.giveBackYandex}${left > 0 ? ` · ${left}` : ''}`}
                    </Button>
                </>
            }
        >
            <MarkList
                items={[
                    ['minus', t.unlinkGone],
                    ['minus', t.unlinkReboot],
                    ['info', t.unlinkKept],
                    ['plus', t.unlinkReturn],
                ]}
            />
            <RowGroup>
                <Row title={t.unlinkUnderstand} end={<Toggle checked={sure} label={t.unlinkUnderstand} onChange={setSure} />} />
            </RowGroup>
        </Sheet>
    );
}

/** «Отдать голос Яндексу» на колонке: хаб остаётся, вернуть — здесь же. Обычное подтверждение (решение 14). */
function GiveBackSheet({ onClose, onConfirm }: { onClose: () => void; onConfirm: () => Promise<void> }) {
    const t = tr.placement;
    const [busy, setBusy] = useState(false);
    return (
        <Sheet
            title={t.giveTitle}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button onClick={onClose}>{t.cancel}</Button>
                    <Button
                        kind="dark"
                        busy={busy}
                        onClick={() => {
                            setBusy(true);
                            void onConfirm().finally(() => setBusy(false));
                        }}
                    >
                        {busy ? t.restarting : t.giveYandex}
                    </Button>
                </>
            }
        >
            <MarkList
                items={[
                    ['minus', t.giveVoiceGoes],
                    ['info', t.giveStays],
                    ['plus', t.giveReturn],
                ]}
            />
        </Sheet>
    );
}

/** Турбо одной строкой: кто помогает и на связи ли; строка ведёт в «Устройства» (прежде «Дом» в «Настройках»). */
function HelpersLine({ health, onLeave }: { health: PlacementHealth; onLeave?: () => void }) {
    const panel = usePanel();
    const helper = helperOf(health);
    // Every helper switched off (`none` with a name) is not «помощников нет»: they are listed, only off. Every one on
    // kept out by the regulator is not «не на связи»: nothing is broken.
    const sub = !helper
        ? tr.helpers.noneShort
        : helper.state === 'none'
          ? helper.name
              ? tr.helpers.statusOff(helper.name)
              : tr.helpers.noneShort
          : helper.state === 'kept'
            ? tr.helpers.statusKept(helper.name ?? '')
            : helper.state === 'up'
              ? tr.helpers.statusHelping(helper.name ?? '')
              : tr.helpers.statusAway(helper.name ?? '');
    return (
        <Row
            title={tr.placement.homeDevices}
            sub={sub}
            onClick={() => {
                onLeave?.();
                panel.go('home', 'devices');
            }}
        />
    );
}

/**
 * «Компьютер помогает колонке» в пульте колонки 0.11: один переключатель — адрес и ключ привёз перенос (решение 7).
 * Адрес — только под «Изменить», когда ПК не спит, а связи нет: обычно ПК сам сообщает свой новый адрес (решение 9).
 */
function StationHelper({ mayManage, onChanged }: { mayManage: boolean; onChanged: () => void }) {
    const t = tr.placement;
    const [status, setStatus] = useState<HomeServerStatus | null>(null);
    const [editing, setEditing] = useState(false);
    const [url, setUrl] = useState('');
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
    useEffect(() => {
        void api
            .homeServer()
            .then((answer) => {
                setStatus(answer);
                setUrl(answer.url ?? '');
            })
            .catch(() => setStatus(null));
    }, []);
    if (!status) return null;
    const enabled = status.enabled ?? status.configured;
    const run = async (body: { url?: string; key?: string; enabled?: boolean }) => {
        setBusy(true);
        setMessage(null);
        try {
            const next = await api.linkHomeServer(body);
            setStatus(next);
            setUrl(next.url ?? '');
            setKey('');
            if (body.url || body.key) setEditing(false);
            const on = next.enabled ?? next.configured;
            setMessage(
                !on
                    ? { ok: true, text: t.helperNoComputer }
                    : next.state === 'up'
                      ? { ok: true, text: t.helperUp }
                      : { ok: false, text: next.error ?? t.helperUnreachable },
            );
            onChanged();
        } catch (e) {
            setMessage({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const sub = !status.configured
        ? t.subUnknown
        : !enabled
          ? t.subDisabled
          : status.state === 'up'
            ? t.subUp
            : t.subDown(status.since ? clock(status.since) : '');
    const away = enabled && status.state !== 'up';
    return (
        <WinSection title={t.helpSection}>
            <RowGroup>
                <Row
                    title={t.pcHelps}
                    sub={sub}
                    end={
                        <Toggle
                            checked={enabled}
                            label={t.pcHelps}
                            disabled={!mayManage || !status.configured}
                            busy={busy}
                            onChange={(on) => void run({ enabled: on })}
                        />
                    }
                />
            </RowGroup>
            {away && <Note tone="warn">{t.awayNote}</Note>}
            {mayManage && status.configured && (away || editing) && (
                <div class="k-chips">
                    {status.url && (
                        <Button href={`${status.url}/panel`} target="_blank" icon={<KExternal size={16} />}>
                            {t.pcPanel}
                        </Button>
                    )}
                    <Button onClick={() => setEditing(!editing)}>{editing ? t.hide : t.editAddress}</Button>
                </div>
            )}
            {mayManage && editing && (
                <div class="k-set-home-place-form">
                    <Field label={t.pcAddressLabel}>
                        {(id) => (
                            <Input
                                id={id}
                                value={url}
                                placeholder="http://192.0.2.10:3000"
                                inputMode="url"
                                autocomplete="off"
                                spellcheck={false}
                                onInput={(event) => setUrl(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                    <Field label={t.pcKey} note={status.key.set ? `${t.keySet(status.key.hint ?? '')} ${t.pcKeyHint}` : t.pcKeyHint}>
                        {(id) => (
                            <Input
                                id={id}
                                type="password"
                                mono
                                value={key}
                                placeholder={status.key.set ? tr.ui.secretNewValue : tr.ui.pasteHere}
                                autocomplete="off"
                                spellcheck={false}
                                onInput={(event) => setKey(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                    <div class="k-chips">
                        <Button kind="dark" busy={busy} onClick={() => void run({ url: url.trim(), key: key.trim() || undefined })}>
                            {t.save}
                        </Button>
                    </div>
                </div>
            )}
            <Said message={message} />
        </WinSection>
    );
}

/**
 * «Связать заново» (issue #11): колонка, которую компьютер уже знает, не принимает его ключ пары — её переустановили или
 * сбросили. Компьютер входит в её пульт по паролю администратора и берёт новый ключ; адрес и запись о колонке уже есть.
 */
export function RelinkSheet({ station, address, onClose, onLinked }: { station: string; address: string; onClose: () => void; onLinked: () => void }) {
    const t = tr.placement;
    const [password, setPassword] = useState('');
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const relink = async () => {
        setBusy(true);
        setError(null);
        try {
            await api.relinkStation(station, password, name.trim());
            onLinked();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={t.relinkTitle}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} disabled={password.length === 0} onClick={() => void relink()}>
                        {busy ? t.linking : t.relink}
                    </Button>
                </>
            }
        >
            <p class="k-lead">{t.relinkAbout(address)}</p>
            <RelinkFields name={name} password={password} onName={setName} onPassword={setPassword} />
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/**
 * «Хаб уже на колонке»: компьютер становится её помощником. По паролю пульта колонки — ключ пары она отдаёт сама
 * (docs/plans/desk.md, этап 4); ключ пары руками — запасной путь для хаба, поставленного вручную со своим PEER_KEY
 * (пакет YAM, `duowave station install`). Открывается и из первого запуска (first-run.tsx).
 */
export function LinkSheet({ onClose, onLinked, initialAddress }: { onClose: () => void; onLinked: () => void; initialAddress?: string }) {
    const t = tr.placement;
    const [address, setAddress] = useState(initialAddress ?? '');
    const [port, setPort] = useState('8790');
    const [byKey, setByKey] = useState(false);
    const [password, setPassword] = useState('');
    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const link = async () => {
        setBusy(true);
        setError(null);
        try {
            if (byKey) await api.linkStation(address.trim(), Number(port) || 8790, key.trim());
            else await api.pairStation(address.trim(), Number(port) || 8790, password, name.trim());
            onLinked();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const ready = address.trim() && (byKey ? key.trim().length >= 16 : password.length > 0);
    return (
        <Sheet
            title={t.linkTitle}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} disabled={!ready} onClick={() => void link()}>
                        {busy ? t.linking : t.becomeHelper}
                    </Button>
                </>
            }
        >
            <p class="k-lead">{t.linkAbout}</p>
            <Field label={t.stationAddress}>
                {(id) => (
                    <Input
                        id={id}
                        value={address}
                        placeholder="192.0.2.23"
                        inputMode="url"
                        autocomplete="off"
                        spellcheck={false}
                        data-autofocus={!initialAddress || undefined}
                        onInput={(event) => setAddress(event.currentTarget.value)}
                    />
                )}
            </Field>
            {byKey ? (
                <>
                    <Field label={t.gatewayPort}>
                        {(id) => (
                            <Input
                                id={id}
                                value={port}
                                placeholder="8790"
                                inputMode="numeric"
                                autocomplete="off"
                                spellcheck={false}
                                onInput={(event) => setPort(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                    <Field label={t.pairKey} note={t.pairKeyHint}>
                        {(id) => (
                            <Input
                                id={id}
                                type="password"
                                mono
                                value={key}
                                placeholder={tr.ui.pasteHere}
                                autocomplete="off"
                                spellcheck={false}
                                onInput={(event) => setKey(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                </>
            ) : (
                <>
                    <Field label={t.nameInPanel} note={t.nameHint}>
                        {(id) => (
                            <Input id={id} value={name} autocomplete="off" spellcheck={false} onInput={(event) => setName(event.currentTarget.value)} />
                        )}
                    </Field>
                    <Field label={t.panelPassword} note={t.panelPasswordHint}>
                        {(id) => (
                            <Input
                                id={id}
                                type="password"
                                value={password}
                                autocomplete="off"
                                data-autofocus={initialAddress ? true : undefined}
                                onInput={(event) => setPassword(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                </>
            )}
            <div class="k-chips">
                <Button onClick={() => setByKey(!byKey)}>
                    {byKey ? t.linkByPassword : t.linkByKey}
                </Button>
            </div>
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

function InspectSheet({ inspected, onClose }: { inspected: Inspected; onClose: () => void }) {
    const t = tr.placement;
    return (
        <Sheet title={t.inspectTitle} about={t.inspectAbout} onClose={onClose}>
            {!inspected.installed && <Note tone="warn">{t.notInstalled}</Note>}
            {inspected.programMissing && <Note tone="warn">{t.programMissing}</Note>}
            {inspected.installed && (
                <p class="k-text">
                    {inspected.running ? t.running : inspected.disabled && inspected.fired ? t.disabledBySafety : t.notRunning}{' '}
                    {inspected.local ? t.voiceGoesIn : t.voiceNotIn}
                </p>
            )}
            {inspected.fired && <Note tone="warn">{t.fired(inspected.fired)}</Note>}
            {inspected.voiceChanges && (
                <WinSection title={t.voiceChanges}>
                    <pre class="k-set-home-place-log">{inspected.voiceChanges}</pre>
                </WinSection>
            )}
            {inspected.log && (
                <WinSection title={t.logTitle}>
                    <pre class="k-set-home-place-log">{inspected.log}</pre>
                </WinSection>
            )}
        </Sheet>
    );
}
