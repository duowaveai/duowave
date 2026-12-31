// The devices of the home on «Дом» (docs/plans/hub-and-devices.md; board `AHome`): each with its marks, what it does for
// the others, its version and its dot; the requests to join on top, the speakers found in the home network with «Добавить в
// дом» — these two also around the scheme of the home (home-scheme.tsx). A press opens the device's page of the settings
// (set/device.tsx). And «Добавить устройство», a page of its own (`#/settings/devices/add?kind=<computer|station|phone|server>`).
// The words «хаб» and «Турбо» show only with a second device.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, can, ownCall, problemOf } from '../api';
import type { Health, HelpersView, HomeDevice, HomeDevices, Station } from '../api';
import { useHelpers } from '../helpers';
import { answerJoin, useHomeJoins } from '../home-join';
import { deviceStateWords, deviceTitle, readHomeDevices, useHome, useOwnHealth } from '../home-devices';
import { THIS, listedDevices } from '../home-model';
import { tr } from '../i18n';
import { KComputer, KExternal, KGlobe, KPlus } from '../kit/icons';
import { KindArt, KOwnDevice, KSpeakerPill } from '../kit/areas/set-home';
import { Button, Chip, Note, PageHead, Row, Section, SkeletonRows, State, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { clock } from '../time';
import { FirstPassword, useWindowOnly } from '../ui/first-password';
import { askAtOnce } from '../ui/permissions';
import { Step, Steps } from '../ui/steps';
import { VIA } from '../via';
import { sentence } from '../voice/talk-key';
import { AddSpeakerWindow, FoundRows } from './add-speaker';
import { DialSheet } from './dial';
import { PhoneLine } from './connect';
import { NetworkAccess } from './onb/net-access';
import { DeviceChips, DeviceIcon, deviceTone, helperOfDevice, openDevice } from './device-parts';
import { doesLine } from './device-work';
import { AddHelperSheet } from './helpers';
import { drawingOf } from '../stations';
import { displayName } from './stations';

/** The item of the address that opens «Добавить устройство» (device ids carry a colon: `turbo:…`, `station:…`). */
export const ADD = 'add';

/** A speaker's name in the list as its window says it: by its model while it keeps the factory name (`displayName`). */
export function speakerTitle(station: Station): string {
    const name = displayName(station, drawingOf(station.look, station.deviceModel));
    return name === tr.stations.speaker ? name : tr.devices.stationNamed(name);
}
type AddKind = 'computer' | 'server' | 'station' | 'phone';

// ─── The list on «Дом» ───────────────────────────────────────────

/** The devices with what stands around them. `error`: why the list was not read, `older`: the hub gives none. */
export function DevicesPage() {
    const panel = usePanel();
    const { view, older, error } = useHome();
    if (older || !view)
        return (
            <>
                {older ? <Note>{tr.devices.older}</Note> : error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={2} icon label={tr.devices.reading} />}
                {/* Through the pass: this computer's own page stays one press away whatever the home answers. */}
                {VIA && (
                    <Section group>
                        <Row
                            icon={
                                <Tile>
                                    <KComputer size={16} />
                                </Tile>
                            }
                            title={tr.setHome.thisComputerTurbo}
                            onClick={() => openDevice(panel, THIS)}
                        />
                    </Section>
                )}
            </>
        );
    return (
        <>
            <JoinRows />
            <DevicesList view={view} waiting />
            <SpeakersNear view={view} />
        </>
    );
}

/** The list itself. `waiting`: with the speakers that wait for a yes; `inner`: under the heading of «Устройства и связи». */
export function DevicesList({ view, waiting, inner }: { view: HomeDevices; waiting?: boolean; inner?: boolean }) {
    const panel = usePanel();
    const { mine, several } = useHome();
    const helpers = useHelpers().view;
    const may = addable();
    return (
        <Section title={tr.hub.devices} inner={inner} group>
            {listedDevices(view, mine?.id).map((device) => (
                <DeviceRow key={device.id} device={device} mine={device.id === mine?.id} several={several} does={device.kind === 'phone' ? tr.where.lines.farPhone : doesLine(device, helpers, several)} version={versionOf(device, helpers, panel.health)} />
            ))}
            {waiting && <WaitingSpeakers view={view} />}
            {/* Adding one is the list's last row, like the rows above (owner 19.12). */}
            {(may.station || may.computer || may.phone) && (
                <Row
                    icon={
                        <Tile>
                            <KPlus size={16} />
                        </Tile>
                    }
                    title={tr.setHome.addDevice}
                    sub={tr.setHome.addDeviceRowSub}
                    onClick={() => openDevice(panel, ADD)}
                />
            )}
        </Section>
    );
}

/** Speakers that asked the hub and wait for a yes, or are kept out: a row each. */
export function WaitingSpeakers({ view }: { view: HomeDevices }) {
    const panel = usePanel();
    return (
        <>
            {useWaitingSpeakers(view).map((station) => (
                <Row
                    key={station.device}
                    icon={
                        <Tile>
                            <KSpeakerPill size={16} />
                        </Tile>
                    }
                    title={speakerTitle(station)}
                    sub={station.status === 'pending' ? tr.setHome.stationPending : tr.setHome.stationBlocked}
                    end={<State tone={station.status === 'pending' ? 'warn' : 'off'}>{station.status === 'pending' ? tr.device.waitsTitle : tr.device.blockedTitle}</State>}
                    onClick={() => openDevice(panel, `station:${station.device}`)}
                />
            ))}
        </>
    );
}

/** The speakers found in the home network, with «Добавить в дом». */
export function SpeakersNear({ view }: { view: HomeDevices }) {
    const [adding, setAdding] = useState<string | null>(null);
    return (
        <>
            {addable().station && <FoundRows view={view} onAdd={(key) => setAdding(key)} />}
            {adding !== null && <AddSpeakerWindow first={adding || undefined} onClose={() => setAdding(null)} />}
        </>
    );
}

/** A device in the list: its marks beside its name, what it does under it, its version and its dot at the end. */
function DeviceRow({ device, mine, several, does, version }: { device: HomeDevice; mine: boolean; several: boolean; does?: string; version?: string }) {
    const panel = usePanel();
    const words = deviceStateWords(device);
    // A phone in a pocket is off the line most of the day: that is no trouble, so it has no dot.
    const tone = device.kind === 'phone' ? undefined : deviceTone(device);
    return (
        <Row
            icon={
                <Tile>
                    <DeviceIcon device={device} mine={mine} size={16} />
                </Tile>
            }
            title={
                <span class="k-dev-name">
                    {deviceTitle(device)}
                    {several && <DeviceChips device={device} mine={mine} />}
                </span>
            }
            sub={!tone || tone === 'ok' ? does : [`${sentence(words)}.`, does].filter(Boolean).join(' ')}
            value={
                <span class="k-dev-end">
                    {version && <span class="k-dev-version">{version}</span>}
                    {tone && <span class={`k-dot is-${tone}`} role="img" aria-label={words} title={words} />}
                </span>
            }
            onClick={() => openDevice(panel, device.id)}
        />
    );
}

/** The version of DuoWave on a device, where the hub knows it. */
export function versionOf(device: HomeDevice, view: HelpersView | null | undefined, health: Health | null): string | undefined {
    if (device.roles.includes('centre')) return health?.build?.version;
    return helperOfDevice(device, view)?.version ?? undefined;
}

/** Who may add which device: speakers, computers, a phone (anyone who may change the settings). */
export function addable(): { station: boolean; computer: boolean; phone: boolean } {
    return { station: can('stations.manage'), computer: can('connectors.manage'), phone: can('settings.edit') };
}

/** Speakers that asked the hub and are not in the home's list: waiting for a yes or kept out. */
export function useWaitingSpeakers(view: HomeDevices | undefined): Station[] {
    const panel = usePanel();
    const inHome = new Set((view?.devices ?? []).map((device) => device.device).filter(Boolean));
    return (panel.stations ?? []).filter((station) => station.status !== 'approved' && !inHome.has(station.device));
}

/**
 * «Просится в дом» (board `SetDevices`): each open request to join by a code, its code big, «Разрешить» and «Это не я».
 * The same request stands over every place as a card for an admin (home-join.tsx).
 */
export function JoinRows() {
    const t = tr.devices;
    const requests = useHomeJoins();
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    if (requests.length === 0 || !can('connectors.manage')) return null;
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

// ─── «Добавить устройство» (board `SetAdd`) ───────────────────────

/**
 * «Добавить устройство»: what is connected — a second computer, a speaker, a phone (a DuoWave device of our own is in
 * the plans) — and its steps. The password comes first, as before (docs/plans/onboarding-computer.md, parts B and K):
 * with it a phone and another device sign in, and the gateway starts listening to the home network; here DuoWave asks
 * about the local network too. A second computer asks to join by a six-digit code; one with a connection key is added
 * by address and key.
 */
export function AddDevicePage({ view }: { view?: HomeDevices }) {
    const panel = usePanel();
    const t = tr.setHome;
    const own = tr.onbHub.more;
    const may = addable();
    const { windowOnly, reread } = useWindowOnly();
    const asked = panel.link.query.kind as AddKind | undefined;
    const kinds: AddKind[] = [...(may.computer ? (['computer'] as const) : []), ...(may.phone ? (['phone'] as const) : []), ...(may.computer ? (['server'] as const) : []), ...(may.station ? (['station'] as const) : [])];
    const kind: AddKind | undefined = asked && kinds.includes(asked) ? asked : kinds[0];
    useEffect(() => {
        if (windowOnly === false) void askAtOnce('localNetwork');
    }, [windowOnly]);
    const pick = (next: AddKind): void => panel.openItem('settings', 'devices', ADD, { kind: next }, true);
    // What most people have comes first (owner 22.12): a computer, a phone, then a server and a speaker.
    const cards: Array<{ id: AddKind; title: string; sub: string }> = [
        { id: 'computer', title: t.kindComputer, sub: t.kindComputerSub },
        { id: 'phone', title: t.kindPhone, sub: t.kindPhoneSub },
        { id: 'server', title: t.kindServer, sub: t.kindServerSub },
        { id: 'station', title: t.kindStation, sub: t.kindStationSub },
    ];
    // Variant Б (owner 19.12): the kind as a card with its picture (the owner kept cards over a switch), the main way's
    // steps at once, the other ways right under them. The password shows only while there is none.
    return (
        <div class="k-page k-set-home-add">
            <PageHead title={t.addDevice} lead={t.addLead} />
            <div class="k-set-home-kinds has-art" role="group" aria-label={t.kindsLabel}>
                {cards
                    .filter((card) => kinds.includes(card.id))
                    .map((card) => (
                        <button key={card.id} type="button" class="k-set-home-kind" aria-pressed={kind === card.id} onClick={() => pick(card.id)}>
                            <span class="k-set-home-kind-pic">
                                <KindArt kind={card.id} lit={kind === card.id} />
                            </span>
                            <span class="k-set-home-kind-t">{card.title}</span>
                            <span class="k-set-home-kind-s">{card.sub}</span>
                        </button>
                    ))}
            </div>
            {/* The devices meet in the home network: what keeps it out stands before the steps. */}
            {windowOnly === false && <NetworkAccess incoming={kind === 'phone'} />}
            {kind === 'computer' && <ComputerSteps view={view} windowOnly={windowOnly} onPassword={reread} />}
            {kind === 'server' && <ServerSteps windowOnly={windowOnly} onPassword={reread} />}
            {kind === 'station' && <StationSteps view={view} windowOnly={windowOnly} onPassword={reread} />}
            {kind === 'phone' && <PhoneSteps windowOnly={windowOnly} onPassword={reread} />}
            {/* DuoWave's own device, not out yet: the picture and the words of the onboarding's card (onb/more.tsx),
                nothing to press. */}
            <section class="k-set-home-soon" aria-label={own.deviceTitle}>
                <span class="k-set-home-kind-pic">
                    <KindArt kind="own" />
                </span>
                <div>
                    <h3 class="k-set-home-soon-t">
                        {own.deviceTitle}
                        <Chip>{own.soon}</Chip>
                    </h3>
                    <p class="k-set-home-soon-s">{own.deviceLead}</p>
                </div>
            </section>
        </div>
    );
}

/** The first password, step one of every kind: done once a password is set. */
function PasswordStep({ windowOnly, onDone, mark = 1 }: { windowOnly: boolean | null; onDone: () => void; mark?: number }) {
    const t = tr.setHome;
    // A password already made is not a step any more (variant Б, owner 19.12): the step shows only while there is none.
    if (windowOnly !== true) return null;
    return (
        <Step mark={mark} state="now" title={t.stepPassword} sub={t.stepPasswordSub} top>
            <FirstPassword onDone={onDone} />
        </Step>
    );
}

/** The other ways of a kind, right under its main steps: small buttons after «Другие способы». */
function OtherWays({ children }: { children: ComponentChildren }) {
    return (
        <div class="k-set-home-other" role="group" aria-label={tr.setHome.otherWays}>
            <span class="k-set-home-other-t">{tr.setHome.otherWays}</span>
            {children}
        </div>
    );
}

/** The site where DuoWave for a computer is downloaded. */
const INSTALL_URL = 'https://duowave.ai/download';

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
    const [dialing, setDialing] = useState(false);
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
    const base = windowOnly === true ? 1 : 0;
    const byKey = can('connectors.manage') && !!helpers;
    const away = can('users.manage');
    return (
        <>
            <Steps title={t.stepsComputer} row={windowOnly === false}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step
                    mark={base + 1}
                    state={password && !request && !joined ? 'now' : password ? 'done' : 'next'}
                    title={t.stepInstall}
                    end={
                        <Button size="sm" href={INSTALL_URL} target="_blank" icon={<KExternal size={16} />}>
                            {t.stepInstallButton}
                        </Button>
                    }
                />
                <Step
                    mark={base + 2}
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
                    mark={base + 3}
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
            {(byKey || away) && (
                <OtherWays>
                    {/* A computer away from home calls the hub through the relay (docs/plans/self-host-stage3.md, 2.7). */}
                    {away && (
                        <Button size="sm" icon={<KGlobe size={16} />} title={tr.dial.addRowSub} onClick={() => setDialing(true)}>
                            {t.awayWay}
                        </Button>
                    )}
                    {byKey && (
                        <Button size="sm" icon={<KPlus size={16} />} title={t.byKeySub} onClick={() => setAdding(true)}>
                            {t.byKeyWay}
                        </Button>
                    )}
                </OtherWays>
            )}
            {adding && helpers && <AddHelperSheet listed={helpers.helpers} onClose={() => setAdding(false)} onDone={() => setAdding(false)} />}
            {dialing && <DialSheet onClose={() => setDialing(false)} />}
        </>
    );
}

/** Where the server's image and its private-network recipes are told: deploy/server of the public repository. */
const SERVER_URL = 'https://github.com/duowaveai/duowave/tree/main/deploy/server';

/**
 * A server (owner 19.12: a card of its own): a computer with no screen that keeps the home round the clock. It runs the
 * image, joins the home's private network, and its own panel, opened by its address there, gives the address and the
 * key («Ключ подключения» → «Подключить дом»): they go in here. Then, if the home is to live there, «Сделать хабом»
 * in its window moves the whole home (docs/plans/self-host.md, stages 1 and 2).
 */
function ServerSteps({ windowOnly, onPassword }: { windowOnly: boolean | null; onPassword: () => void }) {
    const t = tr.setHome;
    const helpers = useHelpers().view;
    const [adding, setAdding] = useState(false);
    const base = windowOnly === true ? 1 : 0;
    const ready = windowOnly === false;
    return (
        <>
            <Steps title={t.stepsServer} row={ready}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step
                    mark={base + 1}
                    state={ready ? 'now' : 'next'}
                    title={t.serverRun}
                    sub={t.serverRunSub}
                    end={
                        <Button size="sm" href={SERVER_URL} target="_blank" icon={<KExternal size={16} />}>
                            {t.serverRunButton}
                        </Button>
                    }
                />
                <Step mark={base + 2} state="next" title={t.serverKey} sub={t.serverKeySub} />
                <Step
                    mark={base + 3}
                    state="next"
                    title={t.serverAdd}
                    end={
                        helpers ? (
                            <Button size="sm" kind={ready ? 'dark' : 'plain'} disabled={!ready} icon={<KPlus size={16} />} onClick={() => setAdding(true)}>
                                {t.serverAddButton}
                            </Button>
                        ) : undefined
                    }
                />
                <Step mark={base + 4} state="next" title={t.serverHub} sub={t.serverHubSub} />
            </Steps>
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
                    mark={windowOnly === true ? 2 : 1}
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

/**
 * A phone (owner 19.12): the DuoWave app by a QR is the main way. It finds the hub straight at home and through the
 * relay away (docs/plans/self-host-phone-spec.md, 10.2), acting as the person the admin picks in the QR's window. The
 * panel in the phone's browser by the home address is the other way. One who may not add people sees only the address.
 */
function PhoneSteps({ windowOnly, onPassword }: { windowOnly: boolean | null; onPassword: () => void }) {
    const t = tr.setHome;
    const [dialing, setDialing] = useState(false);
    const [web, setWeb] = useState(false);
    // A hub on a speaker has no relay: its phones call it at home only.
    const speaker = !!usePanel().health?.build?.station;
    const admin = can('users.manage');
    if (windowOnly === true)
        return (
            <Steps title={t.stepsPhone}>
                <PasswordStep windowOnly={windowOnly} onDone={onPassword} />
                <Step mark={2} state="next" title={admin ? t.phoneAppStep : t.stepPhone} sub={admin ? undefined : t.stepPhoneSub} />
            </Steps>
        );
    if (windowOnly !== false) return null;
    if (!admin) return <PhoneLine />;
    return (
        <>
            <Steps title={t.stepsPhoneApp} row>
                <Step mark={1} state="next" title={t.phoneAppInstall} sub={t.phoneAppInstallSub} />
                <Step
                    mark={2}
                    state="now"
                    title={t.phoneAppQr}
                    sub={t.phoneAppQrSub}
                    end={
                        <Button size="sm" kind="dark" onClick={() => setDialing(true)}>
                            {t.phoneAppQrButton}
                        </Button>
                    }
                />
                <Step mark={3} state="next" title={t.phoneAppScan} sub={speaker ? t.phoneAppScanHome : t.phoneAppScanSub} />
            </Steps>
            <OtherWays>
                <Button size="sm" icon={<KGlobe size={16} />} aria-pressed={web} onClick={() => setWeb(!web)}>
                    {t.phoneWebWay}
                </Button>
            </OtherWays>
            {web && <PhoneLine />}
            {dialing && <DialSheet phone onClose={() => setDialing(false)} />}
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
