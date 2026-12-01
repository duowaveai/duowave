// «Настройки» → «Устройства» (docs/plans/one-interface-devices.md, stage D2; boards `SetDevices`, `SetAdd`): the home's
// devices in one list with what each does and its state, the requests to join on top, the speakers found in the home
// network with «Добавить в дом», «Добавить устройство», «Какое устройство главное» and «Что уходит из дома». A device
// opens as a window over the list (device-window.tsx); `#/settings/devices/<id>` opens the list with that window, its
// old `?view=` the nearest sub-window; `#/settings/devices/add?kind=<computer|station|phone>` is «Добавить
// устройство». The words «хаб» and «Турбо» show only with a second device.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, can, ownCall, problemOf, sessionStore } from '../api';
import type { HomeDevice, HomeDevices, Station } from '../api';
import { useHelpers } from '../helpers';
import { answerJoin, useHomeJoins } from '../home-join';
import { centreOf, deviceStateWords, deviceTitle, readHomeDevices, useHomeDevices, useOwnHealth, useThisDevice } from '../home-devices';
import { formatList, tr } from '../i18n';
import { Back } from '../kit/frame';
import { KComputer, KExternal, KGlobe, KPhone, KPlus } from '../kit/icons';
import { KHomeIcon, KOwnDevice, KSpeakerPill } from '../kit/areas/set-home';
import { Button, Chip, Field, Input, Note, PageHead, Row, Section, SkeletonRows, State, Tile } from '../kit/parts';
import { forgetPlace, forgetPlaceSoon, rememberPlaceForRestart } from '../return-to';
import { useLinkedItem, usePanel } from '../shell/context';
import { clock } from '../time';
import { useWindowOnly } from '../ui/first-password';
import { Sheet } from '../ui/sheet';
import {  VIA } from '../via';
import { AddSpeakerWindow, FoundRows } from './add-speaker';
import { PhoneLine } from './connect';
import { DeviceIcon, deviceName, deviceTone, helperOfDevice, roleChip } from './device-parts';
import { THIS, openDevice, subOfView, useOpenedDevice } from './device-window';
import { AddHelperSheet } from './helpers';
import { PlacementSheet } from './placement';
import { drawingOf } from '../stations';
import { MakeHubRow, displayName } from './stations';

/** The item of the address that opens «Добавить устройство» (device ids carry a colon: `turbo:…`, `station:…`). */
export const ADD = 'add';

/** A speaker's name in the list as its window says it: by its model while it keeps the factory name (`displayName`). */
function speakerTitle(station: Station): string {
    const name = displayName(station, drawingOf(station.look, station.deviceModel));
    return name === tr.stations.speaker ? name : tr.devices.stationNamed(name);
}
type AddKind = 'computer' | 'station' | 'phone';

export { deviceName, helperOfDevice };

// ─── Words of a device ───────────────────────────────────────────

const capital = (text: string): string => (text ? text[0].toLocaleUpperCase() + text.slice(1) : text);

/** What the centre does itself now, by the gateway's «Где сейчас»: hears, thinks, speaks. */
function centreVerbs(view: ReturnType<typeof useHelpers>['view']): string[] {
    if (!view) return [];
    const t = tr.setHome;
    const words = { hearing: t.verbHears, model: t.verbThinks, voice: t.verbSpeaks } as const;
    return (['hearing', 'model', 'voice'] as const)
        .filter((ability) => {
            const row = view.now.find((entry) => entry.ability === ability);
            if (!row) return false;
            if (row.by === 'here') return true;
            return row.by === 'helper' && !!view.helpers.find((helper) => helper.id === row.helper)?.builtin;
        })
        .map((ability) => words[ability]);
}

/** The second line of a device's row: what it does for the home. */
function doesLine(device: HomeDevice, view: ReturnType<typeof useHelpers>['view'], several: boolean): string {
    const t = tr.setHome;
    const centre = device.roles.includes('centre');
    if (device.kind === 'station') return centre && several ? t.doesHubStation : t.doesEar;
    if (centre) {
        const verbs = centreVerbs(view);
        if (verbs.length === 3) return capital(formatList(verbs));
        return verbs.length ? t.doesLeadAnd(formatList(verbs)) : t.doesLead;
    }
    const helper = helperOfDevice(device, view);
    const nouns = { hearing: t.nounHearing, voice: t.nounVoice, model: t.nounModel, works: t.nounWorks, apps: t.nounApps, messages: t.nounMessages } as const;
    const taken = (['hearing', 'voice', 'model', 'works', 'apps', 'messages'] as const).filter((id) =>
        helper?.abilities.some((ability) => ability.id === id && ability.ready && helper.enabled && !helper.without.includes(id)),
    );
    return taken.length ? t.doesTakes(formatList(taken.map((id) => nouns[id]))) : t.doesNothing;
}

// ─── The page ────────────────────────────────────────────────────

/**
 * «Устройства»: the list, with a device's window over it when the address names one, or «Добавить устройство».
 * `head` — the page's head above the list.
 */
export function DevicesPage({ head }: { head?: ComponentChildren } = {}) {
    const linked = useLinkedItem('settings', 'devices');
    const panel = usePanel();
    const { view, older, error } = useHomeDevices();
    const shown = useOpenedDevice();
    const item = linked.item && linked.item !== ADD ? linked.item : null;
    // The address names a device: its window over the list; closed — the address of the list again.
    useEffect(() => {
        if (!item || shown?.id === item) return;
        openDevice(item, { sub: subOfView(panel.link.query.view), onClose: () => linked.close() });
    }, [item]);
    if (linked.item === ADD) return <AddDevicePage view={view} onBack={linked.close} />;
    if (older || !view)
        return (
            <>
                {head}
                {older ? <Note>{tr.devices.older}</Note> : error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={2} icon label={tr.devices.reading} />}
                {/* Through the pass: this computer's own window stays one press away whatever the home answers. */}
                {VIA && <ThisComputerRow />}
            </>
        );
    return <DeviceList view={view} head={head} onOpen={(entry) => linked.open(entry.id)} onAdd={() => linked.open(ADD)} />;
}

/** «Этот компьютер» when the home gives no list (an older hub, one away or still read): its own window. */
function ThisComputerRow() {
    const t = tr.setHome;
    return (
        <Section group>
            <Row
                icon={
                    <Tile>
                        <KComputer size={16} />
                    </Tile>
                }
                title={t.thisComputerTurbo}
                onClick={() => openDevice(THIS)}
            />
        </Section>
    );
}

/** Who may add which device: speakers, computers, a phone (anyone who may change the settings). */
function addable(): { station: boolean; computer: boolean; phone: boolean } {
    return { station: can('stations.manage'), computer: can('connectors.manage'), phone: can('settings.edit') };
}

function DeviceList({ view, head, onOpen, onAdd }: { view: HomeDevices; head?: ComponentChildren; onOpen: (device: HomeDevice) => void; onAdd: () => void }) {
    const panel = usePanel();
    const t = tr.setHome;
    const own = useOwnHealth();
    const mine = useThisDevice(view, own ?? panel.health);
    const helpers = useHelpers().view;
    const several = view.devices.length > 1;
    const centre = centreOf(view);
    const may = addable();
    const [main, setMain] = useState(false);
    const [adding, setAdding] = useState<string | null>(null);
    const waiting = useWaitingSpeakers(view);
    return (
        <>
            {head}
            {can('connectors.manage') && <JoinRows />}
            <Section title={t.inHome} group>
                {view.devices.map((device) => {
                    const chip = several ? roleChip(device) : null;
                    return (
                        <Row
                            key={device.id}
                            icon={
                                <Tile>
                                    <DeviceIcon device={device} mine={mine?.id === device.id} size={16} />
                                </Tile>
                            }
                            title={deviceName(device, mine?.id === device.id)}
                            sub={doesLine(device, helpers, several)}
                            end={
                                <span class="k-dev-marks">
                                    {chip && <Chip>{chip}</Chip>}
                                    <State tone={deviceTone(device)}>
                                        <span class="k-set-home-narrow-hide">{deviceStateWords(device)}</span>
                                    </State>
                                </span>
                            }
                            onClick={() => onOpen(device)}
                        />
                    );
                })}
                {waiting.map((station) => (
                    <Row
                        key={station.device}
                        icon={
                            <Tile>
                                <KSpeakerPill size={16} />
                            </Tile>
                        }
                        title={speakerTitle(station)}
                        sub={station.status === 'pending' ? t.stationPending : t.stationBlocked}
                        end={<State tone={station.status === 'pending' ? 'warn' : 'off'}>{station.status === 'pending' ? tr.device.waitsTitle : tr.device.blockedTitle}</State>}
                        onClick={() => openDevice(`station:${station.device}`)}
                    />
                ))}
            </Section>
            {may.station && <FoundRows view={view} onAdd={(key) => setAdding(key)} />}
            {(may.station || may.computer || may.phone) && (
                <div>
                    <Button kind="dark" icon={<KPlus size={16} />} onClick={onAdd}>
                        {t.addDevice}
                    </Button>
                </div>
            )}
            {((several && centre) || can('connectors.view')) && (
                <Section title={t.homeSection} group>
                    {several && centre && (
                        <Row
                            icon={
                                <Tile>
                                    <KHomeIcon size={16} />
                                </Tile>
                            }
                            title={t.mainDevice}
                            sub={t.mainDeviceSub}
                            value={deviceName(centre, mine?.id === centre.id)}
                            onClick={() => setMain(true)}
                        />
                    )}
                    {can('connectors.view') && (
                        <Row
                            icon={
                                <Tile>
                                    <KGlobe size={16} />
                                </Tile>
                            }
                            title={tr.devices.awayTitle}
                            sub={several ? tr.devices.awaySub : t.awaySubAlone}
                            onClick={() => panel.go('settings', 'privacy', 'away')}
                        />
                    )}
                </Section>
            )}
            {main && <MainWindow view={view} mine={mine} onClose={() => setMain(false)} />}
            {adding !== null && <AddSpeakerWindow first={adding || undefined} onClose={() => setAdding(null)} />}
        </>
    );
}

/** Speakers that asked the hub and are not in the home's list: waiting for a yes or kept out. */
function useWaitingSpeakers(view: HomeDevices): Station[] {
    const panel = usePanel();
    const inHome = new Set(view.devices.map((device) => device.device).filter(Boolean));
    return (panel.stations ?? []).filter((station) => station.status !== 'approved' && !inHome.has(station.device));
}

/**
 * «Просится в дом» (board `SetDevices`): each open request to join by a code, its code big, «Разрешить» and «Это не я».
 * The same request stands over every place as a card for an admin (home-join.tsx).
 */
function JoinRows() {
    const t = tr.devices;
    const requests = useHomeJoins();
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    if (requests.length === 0) return null;
    const answer = async (id: string, allow: boolean): Promise<void> => {
        setBusy(id);
        setError(null);
        try {
            await answerJoin(id, allow);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    return (
        <Section title={tr.device.asksTitle}>
            <div class="k-group">
                {requests.map((request) => (
                    <div key={request.id} class="k-row is-top k-dev-ask">
                        <Tile>{request.kind === 'ear' ? <KSpeakerPill size={16} /> : <KOwnDevice size={16} />}</Tile>
                        <span class="k-row-main">
                            <span class="k-row-t">{request.name}</span>
                            <span class="k-row-s">
                                {request.kind === 'ear' ? tr.device.asksEar : tr.device.asksTurbo} {request.code && <span class="k-mono k-dev-code">{request.code.replace(/(\d{3})(\d{3})/, '$1 $2')}</span>}
                            </span>
                            <span class="k-row-s">{t.joinFrom(request.source, clock(request.expiresAt))}</span>
                        </span>
                        <span class="k-row-end k-dev-ask-end">
                            <Button kind="dark" size="sm" busy={busy === request.id} disabled={busy !== null} onClick={() => void answer(request.id, true)}>
                                {t.joinAllow}
                            </Button>
                            <Button size="sm" disabled={busy !== null} onClick={() => void answer(request.id, false)}>
                                {t.joinDeny}
                            </Button>
                        </span>
                    </div>
                ))}
            </div>
            {error && <Note tone="danger">{error}</Note>}
        </Section>
    );
}

/**
 * «Какое устройство главное» (the plan's answer 2: «Сделать хабом» stands here alone): the home's devices with the hub
 * marked. A speaker with a copy of the home becomes the hub by «Сделать хабом»; the hub moves between a speaker and
 * the computer in «Где работает хаб».
 */
function MainWindow({ view, mine, onClose }: { view: HomeDevices; mine: HomeDevice | undefined; onClose: () => void }) {
    const t = tr.device;
    const panel = usePanel();
    const [placing, setPlacing] = useState(false);
    const placement = panel.health?.placement;
    const movable = can('station.view') && (placement?.role === 'station' || (placement?.stations ?? []).length > 0 || !!placement?.station);
    return (
        <>
            <Sheet title={t.mainTitle} about={t.mainLead} onClose={onClose}>
                <Section group>
                    {view.devices.map((device) => {
                        const hub = device.roles.includes('centre');
                        return hub || device.kind !== 'station' || !device.device ? (
                            <Row
                                key={device.id}
                                icon={
                                    <Tile>
                                        <DeviceIcon device={device} mine={mine?.id === device.id} size={16} />
                                    </Tile>
                                }
                                title={deviceName(device, mine?.id === device.id)}
                                value={hub ? <Chip>{t.mainHere}</Chip> : undefined}
                            />
                        ) : (
                            <MakeHubRow key={device.id} device={device} />
                        );
                    })}
                    {movable && <Row title={tr.setHome.placementRow} sub={tr.setHome.placementSub} onClick={() => setPlacing(true)} />}
                </Section>
                <p class="k-sub">{t.mainNoCopy}</p>
            </Sheet>
            {placing && <PlacementSheet onClose={() => setPlacing(false)} />}
        </>
    );
}

// ─── «Добавить устройство» (board `SetAdd`) ───────────────────────

/**
 * «Добавить устройство»: what is connected — a second computer, a speaker, a phone (a DuoWave device of our own is in
 * the plans) — and its steps. The password comes first, as before (docs/plans/onboarding-computer.md, parts B and K):
 * with it a phone and another device sign in, and the gateway starts listening to the home network; here DuoWave asks
 * about the local network too. A second computer asks to join by a six-digit code; one with a connection key is added
 * by address and key.
 */
function AddDevicePage({ view, onBack }: { view?: HomeDevices; onBack: () => void }) {
    const panel = usePanel();
    const t = tr.setHome;
    const may = addable();
    const { windowOnly, reread } = useWindowOnly();
    const asked = panel.link.query.kind as AddKind | undefined;
    const kinds: AddKind[] = [...(may.computer ? (['computer'] as const) : []), ...(may.station ? (['station'] as const) : []), ...(may.phone ? (['phone'] as const) : [])];
    const kind: AddKind | undefined = asked && kinds.includes(asked) ? asked : kinds[0];
    useEffect(() => {
        if (windowOnly === false) void api.askPermission('localNetwork').catch(() => undefined);
    }, [windowOnly]);
    const pick = (next: AddKind): void => panel.openItem('settings', 'devices', ADD, { kind: next }, true);
    const cards: Array<{ id: AddKind; title: string; sub: string; icon: ComponentChildren }> = [
        { id: 'computer', title: t.kindComputer, sub: t.kindComputerSub, icon: <KComputer size={18} /> },
        { id: 'station', title: t.kindStation, sub: t.kindStationSub, icon: <KSpeakerPill size={18} /> },
        { id: 'phone', title: t.kindPhone, sub: t.kindPhoneSub, icon: <KPhone size={18} /> },
    ];
    return (
        <div class="k-page">
            <div>
                <Back label={tr.devices.pageTitle} onClick={onBack} />
            </div>
            <PageHead title={t.addDevice} lead={t.addLead} />
            <div class="k-set-home-kinds" role="group" aria-label={t.kindsLabel}>
                {cards
                    .filter((card) => kinds.includes(card.id))
                    .map((card) => (
                        <button key={card.id} type="button" class="k-set-home-kind" aria-pressed={kind === card.id} onClick={() => pick(card.id)}>
                            <Tile>{card.icon}</Tile>
                            <span class="k-set-home-kind-t">{card.title}</span>
                            <span class="k-set-home-kind-s">{card.sub}</span>
                        </button>
                    ))}
                <button type="button" class="k-set-home-kind" disabled aria-pressed={false}>
                    <span class="k-set-home-kind-top">
                        <Tile>
                            <KOwnDevice size={18} />
                        </Tile>
                        <Chip>{t.kindPlanned}</Chip>
                    </span>
                    <span class="k-set-home-kind-t">{t.kindOwn}</span>
                    <span class="k-set-home-kind-s">{t.kindOwnSub}</span>
                </button>
            </div>
            {kind === 'computer' && <ComputerSteps view={view} windowOnly={windowOnly} onPassword={reread} />}
            {kind === 'station' && <StationSteps view={view} windowOnly={windowOnly} onPassword={reread} />}
            {kind === 'phone' && <PhoneSteps windowOnly={windowOnly} onPassword={reread} />}
            <div class="k-set-home-actions">
                <Button kind="dark" onClick={onBack}>
                    {t.done}
                </Button>
                <Button onClick={onBack}>{t.cancel}</Button>
            </div>
        </div>
    );
}

/** One step of a list: its mark (a number, a tick when done, dark when it is the step now), words and what to press. */
function Step({ mark, state, title, sub, top, children, end }: { mark: number; state: 'done' | 'now' | 'next'; title: ComponentChildren; sub?: ComponentChildren; top?: boolean; children?: ComponentChildren; end?: ComponentChildren }) {
    return (
        <li class={`k-set-home-step${top ? ' is-top' : ''}`}>
            <span class={`k-set-home-step-mark${state === 'done' ? ' is-done' : state === 'now' ? ' is-now' : ''}`} aria-hidden="true">
                {state === 'done' ? (
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M5 12.5l4.5 4.5L19 7.5" />
                    </svg>
                ) : (
                    mark
                )}
            </span>
            <div class="k-set-home-step-main">
                <div class="k-set-home-step-head">
                    <span class="k-set-home-step-t">{title}</span>
                    {sub && <span class="k-set-home-step-s">{sub}</span>}
                </div>
                {children}
            </div>
            {state === 'done' && !end ? <span class="k-set-home-step-done">{tr.setHome.stepDone}</span> : end}
        </li>
    );
}

function Steps({ title, children }: { title: string; children: ComponentChildren }) {
    return (
        <section class="k-set-home-steps" aria-label={title}>
            <h2 class="k-set-home-steps-title">{title}</h2>
            <ol class="k-set-home-steps-list">{children}</ol>
        </section>
    );
}

/** The first password, step one of every kind: done once a password is set. */
function PasswordStep({ windowOnly, onDone, mark = 1 }: { windowOnly: boolean | null; onDone: () => void; mark?: number }) {
    const t = tr.setHome;
    if (windowOnly === null) return <Step mark={mark} state="next" title={t.stepPassword} sub={t.stepPasswordSub} />;
    return (
        <Step mark={mark} state={windowOnly ? 'now' : 'done'} title={t.stepPassword} sub={t.stepPasswordSub} top={windowOnly}>
            {windowOnly && <PasswordForm onDone={onDone} />}
        </Step>
    );
}

/**
 * The form of the first password: two fields and «Задать пароль». With the password the gateway restarts for the home
 * network and the app's window opens the panel again: it comes back here.
 */
function PasswordForm({ onDone }: { onDone: () => void }) {
    const t = tr.auth;
    const [password, setPassword] = useState('');
    const [repeat, setRepeat] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const submit = async (): Promise<void> => {
        setProblem(null);
        if (password.length < 8) return setProblem(t.passwordShort);
        if (password !== repeat) return setProblem(t.passwordsDiffer);
        setBusy(true);
        rememberPlaceForRestart();
        try {
            const { token } = await api.setFirstPassword(password);
            const session = sessionStore.get();
            if (session) sessionStore.set({ ...session, token });
            forgetPlaceSoon();
            onDone();
        } catch (error) {
            forgetPlace();
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <form
            class="k-set-home-step-form"
            onSubmit={(event) => {
                event.preventDefault();
                void submit();
            }}
        >
            <Field label={t.firstPasswordNew}>
                {(id) => <Input id={id} type="password" autocomplete="new-password" value={password} disabled={busy} onInput={(event) => setPassword((event.currentTarget as HTMLInputElement).value)} />}
            </Field>
            <Field label={t.firstPasswordRepeat} note={t.firstPasswordNote} error={problem}>
                {(id) => <Input id={id} type="password" autocomplete="new-password" value={repeat} disabled={busy} onInput={(event) => setRepeat((event.currentTarget as HTMLInputElement).value)} />}
            </Field>
            <div>
                <Button kind="dark" type="submit" busy={busy}>
                    {busy ? t.firstPasswordSaving : t.firstPasswordSave}
                </Button>
            </div>
        </form>
    );
}

/** The site where DuoWave for a computer is downloaded. */
const INSTALL_URL = 'https://duowave.app/';

/**
 * A second computer: the password, DuoWave on it, the code it asks to join with («Есть колонка или дом DuoWave» on that
 * computer; the code shows here and is typed there, or the person lets it in here), then what it takes on — on its own
 * page. One that shows a connection key is added by address and key.
 */
function ComputerSteps({ view, windowOnly, onPassword }: { view?: HomeDevices; windowOnly: boolean | null; onPassword: () => void }) {
    const t = tr.setHome;
    const panel = usePanel();
    const helpers = useHelpers().view;
    const requests = useHomeJoins().filter((request) => request.kind === 'turbo');
    const [adding, setAdding] = useState(false);
    const [joined, setJoined] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const request = requests[0];
    const password = windowOnly === false;
    const answer = async (id: string, allow: boolean): Promise<void> => {
        setBusy(id);
        setError(null);
        try {
            await answerJoin(id, allow);
            if (allow) setJoined(request?.name ?? null);
            void readHomeDevices();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const turbo = joined ? view?.devices.find((device) => device.roles.includes('turbo') && device.name === joined) : undefined;
    return (
        <>
            <Steps title={t.stepsComputer}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step
                    mark={2}
                    state={password && !request && !joined ? 'now' : password ? 'done' : 'next'}
                    title={t.stepInstall}
                    end={
                        <Button href={INSTALL_URL} target="_blank" icon={<KExternal size={16} />}>
                            {t.stepInstallButton}
                        </Button>
                    }
                />
                <Step
                    mark={3}
                    state={joined ? 'done' : request ? 'now' : 'next'}
                    title={t.stepCode}
                    sub={request ? t.stepCodeFrom(request.name) : joined ? undefined : t.stepCodeWait}
                    top={!!request}
                    end={
                        request ? (
                            <div class="k-set-home-actions">
                                <Button kind="dark" busy={busy === request.id} disabled={busy !== null} onClick={() => void answer(request.id, true)}>
                                    {tr.devices.joinAllow}
                                </Button>
                                <Button kind="ghost" disabled={busy !== null} onClick={() => void answer(request.id, false)}>
                                    {tr.devices.joinDeny}
                                </Button>
                            </div>
                        ) : undefined
                    }
                >
                    {request?.code && (
                        <>
                            <div class="k-set-home-code" role="img" aria-label={`${tr.devices.joinCodeLabel}: ${request.code.split('').join(' ')}`}>
                                {request.code
                                    .replace(/\D/g, '')
                                    .split('')
                                    .map((digit, at) => (
                                        <span key={at} aria-hidden="true">
                                            {digit}
                                        </span>
                                    ))}
                            </div>
                            <span class="k-set-home-step-s">{t.stepCodeUntil(clock(request.expiresAt))}</span>
                        </>
                    )}
                    {error && <Note tone="danger">{error}</Note>}
                </Step>
                <Step
                    mark={4}
                    state={joined ? 'now' : 'next'}
                    title={t.stepChoose}
                    sub={t.stepChooseSub}
                    end={
                        turbo ? (
                            <Button onClick={() => panel.openItem('settings', 'devices', turbo.id)}>{deviceTitle(turbo)}</Button>
                        ) : undefined
                    }
                />
            </Steps>
            {can('connectors.manage') && helpers && (
                <Section group>
                    <Row icon={<Tile><KPlus size={16} /></Tile>} title={t.byKey} sub={t.byKeySub} onClick={() => setAdding(true)} />
                </Section>
            )}
            {adding && helpers && <AddHelperSheet listed={helpers.helpers} onClose={() => setAdding(false)} onDone={() => setAdding(false)} />}
        </>
    );
}

/**
 * A speaker: the password, then the connect wizard (it finds the speaker in the home network and says what it will
 * do). Below — speakers this computer found that are not in the home yet, and speakers with DuoWave and a hub of their
 * own, which join as the hub's ear with one press.
 */
function StationSteps({ view, windowOnly, onPassword }: { view?: HomeDevices; windowOnly: boolean | null; onPassword: () => void }) {
    const t = tr.setHome;
    const password = windowOnly === false;
    // The tile «Колонка» opens one flow in a window (docs/plans/one-interface-devices.md, stage D6).
    const [adding, setAdding] = useState(false);
    return (
        <>
            <Steps title={t.stepsStation}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step
                    mark={2}
                    state={password ? 'now' : 'next'}
                    title={t.stepFind}
                    sub={t.stepFindSub}
                    end={
                        <Button kind={password ? 'dark' : 'plain'} disabled={!password} onClick={() => setAdding(true)}>
                            {t.stepFindButton}
                        </Button>
                    }
                />
            </Steps>
            {password && view && <OtherStations view={view} />}
            {adding && <AddSpeakerWindow onClose={() => setAdding(false)} />}
        </>
    );
}

/** A phone: the password, then the address of this panel in the home network. */
function PhoneSteps({ windowOnly, onPassword }: { windowOnly: boolean | null; onPassword: () => void }) {
    const t = tr.setHome;
    return (
        <>
            <Steps title={t.stepsPhone}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step mark={2} state={windowOnly === false ? 'now' : 'next'} title={t.stepPhone} sub={t.stepPhoneSub} />
            </Steps>
            {windowOnly === false && <PhoneLine />}
        </>
    );
}

/** Speakers the computer found that are not in the home: in the home are those it knows already (the hub and ears). */
/**
 * «Ещё одна колонка» (docs/plans/home-and-devices.md, stage 6): speakers this computer knows that run DuoWave with a hub
 * of their own, into the home as the hub's ear with one press (`/api/v1/home/join-ear` at the computer, past the
 * pass), then only their room.
 */
function OtherStations({ view }: { view: HomeDevices }) {
    const panel = usePanel();
    const own = useOwnHealth();
    const [busy, setBusy] = useState<string | null>(null);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const inHome = new Set(view.devices.map((device) => device.device).filter(Boolean));
    const centreDevice = view.devices.find((device) => device.id === view.centre)?.device;
    // The hub speaker is not «not in the home yet», under whatever key the computer remembers it: the speaker's window
    // (`?via=`) is opened on its key, it has the hub's device, or the same address (the Windows test 21.11: the hub
    // offered to connect itself to the home).
    const listed = own?.placement?.stations ?? [];
    const centreHere = listed.find((station) => station.key === VIA || (!!centreDevice && station.device === centreDevice));
    const others = listed.filter(
        (station) =>
            station.placement !== 'pc' &&
            station !== centreHere &&
            station.address !== centreHere?.address &&
            !(station.device && (station.device === centreDevice || inHome.has(station.device))),
    );
    if (!can('stations.manage') || others.length === 0) return null;
    const join = async (key: string, device?: string): Promise<void> => {
        setBusy(key);
        setNote(null);
        try {
            await ownCall('POST', '/api/v1/home/join-ear', { station: key });
            setNote({ ok: true, text: tr.devices.joined });
            await readHomeDevices();
            const joined = device ? view.devices.find((entry) => entry.device === device) : undefined;
            if (joined) panel.openItem('settings', 'devices', joined.id);
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    return (
        <Section title={tr.devices.otherStationsTitle}>
            <p class="k-sub">{tr.devices.otherStationsLead}</p>
            <div class="k-group">
                {others.map((station) => (
                    <Row
                        key={station.key}
                        icon={<Tile><KSpeakerPill size={16} /></Tile>}
                        title={station.name ? tr.devices.stationNamed(station.name) : station.address}
                        end={
                            <Button size="sm" busy={busy === station.key} disabled={busy !== null || !station.reachable} onClick={() => void join(station.key, station.device)}>
                                {tr.devices.joinHome}
                            </Button>
                        }
                    />
                ))}
            </div>
            {note &&
                (note.ok ? (
                    <p class="k-sub" role="status">
                        {note.text}
                    </p>
                ) : (
                    <Note tone="danger">{note.text}</Note>
                ))}
        </Section>
    );
}
