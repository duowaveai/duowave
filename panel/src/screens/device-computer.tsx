// A computer's page (docs/plans/hub-and-devices.md, «The list and the pages»; boards `AMac`, `BMac`, `PhMac`). One page for
// the hub's computer, for a Турбо and for the computer the panel is open on, wherever it is opened. From top to bottom:
// what is wrong with it, what it does for all devices (device-work.tsx), its own settings (device-own.tsx; from another
// device only where to change them), and «Дополнительно»: its models, the link with the hub, other homes, leaving the home.
// What the hub takes from it is the hub's; its own things are asked at its own gateway, past the pass.

import { useEffect, useState } from 'preact/hooks';

import { api, can, ownApi, problemOf } from '../api';
import type { BrainView, HelperView, HomeDevice, HomeDevices, HomeStatusRow } from '../api';
import { type DeviceWord, pairOf, thisIsMac } from '../device-word';
import { abilityTitle, applyHelpers, awayTitle, placeTitle, readHelpers, useHelpers } from '../helpers';
import { centreOf, deviceTitle, deviceWord, useHome, useOwnHealth } from '../home-devices';
import { formatList, tr } from '../i18n';
import { Lines } from '../kit/areas/set-home';
import { KAllDevices, KDown, KKey, KPlus } from '../kit/icons';
import { More } from '../kit/more';
import { Button, DangerRow, IconButton, Note, Row, Section, SkeletonRows, State, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { offeredVersion, useHubOffered } from '../updates';
import { ask } from '../ui/confirm';
import { VIA } from '../via';
import { backupWords } from './brain';
import { FarSettings, OwnSettings, VersionRow } from './device-own';
import { DevDanger, DevPage, DevSection, DevState, DevStateButton, DevSub, DeviceMarks, helperOfDevice, openDevice, troubleTitle, useSub } from './device-parts';
import { Plugged } from './device-plugged';
import { ComputerModels, OtherHomesWindow, ReportWindow, SharesWindow, useClients } from './device-this';
import { HubWorks, TurboWorks, WORKS, doesLine } from './device-work';
import { DialHubsWindow, useDialHubs } from './dial';
import { ClientSheet, GatewayNameSheet, KeySheet } from './helper-pc';
import { AddHelperSheet, FallSection, HubNameWindow, KUp, NameWindow, WithoutSheet, connectionLines, stateTone, stateWords, useHelpersChange } from './helpers';
import { useHomeStatus } from './home-status';
import { TurboHubRow } from './hub-move';
import { type Models, useModels } from './models';
import { OtherHubWindow } from './other-hub';
import { modelsAt } from './speech-who';
import { MicDenied } from './talk-parts';
import { useWake } from './wake';

// ─── The computer the hub runs on ────────────────────────────────

type HubSub = 'models' | 'plugged' | 'homes' | 'dials' | 'where' | 'name' | 'report';

/** The first problem of the home's state (`GET /api/v1/home/status`). */
function firstProblem(rows: HomeStatusRow[] | undefined): HomeStatusRow | undefined {
    return rows?.find((row) => row.state === 'bad') ?? rows?.find((row) => row.state === 'warn' && row.id !== 'wifi');
}

export function HubComputerPage({ device, mine, sub }: { device: HomeDevice; mine: boolean; sub?: string }) {
    const panel = usePanel();
    const t = tr.device;
    const p = t.page;
    const { view: devices, several } = useHome();
    const { view } = useHelpers();
    const status = useHomeStatus();
    const offered = useHubOffered();
    const [open, setOpen] = useSub<HubSub>((sub as HubSub) ?? null);
    const [dials] = useDialHubs();
    const word = deviceWord(device, mine);
    const computer = device.kind === 'computer';
    const gatewayName = view?.gateway?.name ?? panel.health?.gateway?.name;
    const problem = firstProblem(status.view?.rows);
    const fix = problem ? fixOf(problem, devices) : null;
    const version = panel.health?.build?.version;
    // What this hub's own gateway keeps of other homes is its owner's business there, not a second computer's.
    const itself = mine && !VIA && panel.health?.placement?.role === 'pc';
    const links = [
        several && <Row key="plugged" title={pairOf(mine ? p.plugged : p.pluggedFar, word)} sub={p.pluggedSub} onClick={() => setOpen('plugged')} />,
        itself && <Row key="homes" title={t.otherHomes} onClick={() => setOpen('homes')} />,
        itself && dials && can('users.manage') && <Row key="dials" title={tr.dial.hubsRow} value={dials.length ? tr.dial.hubsCount(dials.length) : tr.dial.hubsNone} onClick={() => setOpen('dials')} />,
    ].filter(Boolean);
    const models = can('station.view') && computer;
    const adds = !several && (can('stations.manage') || can('connectors.manage'));
    return (
        <DevPage
            title={deviceTitle(device)}
            marks={
                <DeviceMarks
                    device={device}
                    mine={mine}
                    several={several}
                    words={!several && status.view?.green ? t.allWorks : undefined}
                    tone={!several && status.view ? (status.view.green ? 'ok' : 'warn') : undefined}
                />
            }
            lead={doesLine(device, view, several)}
            menu={[
                ...(gatewayName && can('settings.edit') ? [{ label: t.rename, act: () => setOpen('name') }] : []),
                ...(itself && can('users.manage') ? [{ label: tr.helperPc.reportTitle, act: () => setOpen('report') }] : []),
            ]}
            state={
                <>
                    {mine && <MicDenied />}
                    {problem && (
                        <DevState
                            tone={problem.state === 'bad' ? 'danger' : 'warn'}
                            title={problem.text}
                            action={fix && <DevStateButton onClick={() => (fix.device ? openDevice(panel, fix.device) : panel.go(fix.section, fix.tab))}>{fix.label}</DevStateButton>}
                        />
                    )}
                </>
            }
        >
            <HubWorks
                mine={mine}
                word={word}
                first={
                    several && (
                        <Row
                            icon={
                                <Tile>
                                    <KAllDevices size={16} />
                                </Tile>
                            }
                            title={p.keeps}
                            sub={pairOf(mine ? p.keepsHere : p.keepsFar, word)}
                            to={can('stations.manage') ? p.otherHub : undefined}
                            onClick={can('stations.manage') ? () => setOpen('where') : undefined}
                        />
                    )
                }
            />
            {mine && computer ? (
                <OwnSettings device={device} word={word} />
            ) : (
                <>
                    {version && can('station.view') && (
                        <Section group>
                            <VersionRow version={version} offered={offered} />
                        </Section>
                    )}
                    {computer && <FarSettings device={device} word={word} />}
                </>
            )}
            {(models || links.length > 0 || adds) && (
                <More id="hub" inside={several ? pairOf(p.foldHub, word) : p.foldAlone} open={!!sub && sub !== 'where'}>
                    {models && (
                        <Section group>
                            <Row title={pairOf(mine ? p.modelsHere : p.modelsFar, word)} sub={p.modelsSub} onClick={() => setOpen('models')} />
                        </Section>
                    )}
                    {links.length > 0 && (
                        <Section title={p.linkOthers} group>
                            {links}
                        </Section>
                    )}
                    {adds && (
                        <div class="k-dev-more">
                            <span class="k-dev-more-main">
                                <span class="k-dev-more-t">{t.addPowerTitle}</span>
                                <span class="k-dev-more-s">{t.addPowerText}</span>
                            </span>
                            <Button kind="dark" icon={<KPlus size={16} />} onClick={() => openDevice(panel, 'add')}>
                                {tr.setHome.addDevice}
                            </Button>
                        </div>
                    )}
                </More>
            )}
            {open === 'models' && <ComputerModels title={pairOf(mine ? p.modelsHere : p.modelsFar, word)} onClose={() => setOpen(null)} />}
            {open === 'plugged' && (
                <DevSub title={pairOf(mine ? p.plugged : p.pluggedFar, word)} about={tr.devices.pluggedSub} onClose={() => setOpen(null)}>
                    <Plugged place="" bare />
                </DevSub>
            )}
            {open === 'homes' && <OtherHomesWindow onClose={() => setOpen(null)} />}
            {open === 'dials' && <DialHubsWindow onClose={() => setOpen(null)} />}
            {open === 'where' && <OtherHubWindow onClose={() => setOpen(null)} />}
            {open === 'report' && <ReportWindow onClose={() => setOpen(null)} />}
            {open === 'name' && gatewayName && (
                <HubNameWindow
                    name={gatewayName}
                    onClose={() => {
                        setOpen(null);
                        void readHelpers(true);
                    }}
                />
            )}
        </DevPage>
    );
}

/** Where the fix of a problem of the home is: a page, or a device's own. */
function fixOf(row: HomeStatusRow, devices: HomeDevices | undefined): { label: string; section: string; tab?: string; device?: string } | null {
    const open = tr.common.open;
    switch (row.action) {
        case 'brain':
            return { label: open, section: 'settings', tab: 'thinking' };
        case 'voice':
        case 'windowsVoice':
            return { label: open, section: 'settings', tab: 'persona' };
        case 'turbo':
        case 'firewall': {
            // The home's relay is listed with the Turbos but takes no work: a row about a Turbo never opens it.
            const turbo = devices?.devices.find((entry) => entry.roles.includes('turbo') && !entry.relay && (!row.turbo || entry.gatewayId === row.turbo));
            return turbo ? { label: open, section: 'settings', tab: 'devices', device: turbo.id } : null;
        }
        case 'mode':
        case 'station': {
            const speaker = devices?.devices.find((entry) => entry.kind === 'station');
            return speaker ? { label: open, section: 'settings', tab: 'devices', device: speaker.id } : null;
        }
        case 'addStations':
            return { label: tr.device.addSpeaker, section: 'settings', tab: 'devices', device: 'add' };
        default:
            return null;
    }
}

// ─── A Турбо ─────────────────────────────────────────────────────

type TurboSub = 'more' | 'models' | 'fall' | 'plugged' | 'shares' | 'link' | 'name' | 'repair' | 'gives' | 'key' | 'homes' | 'dials' | 'report';

/** The backup model's words («облачная модель …»): what thinks while a Turbo sleeps; null — not read. */
function useBackupWords(): string | null {
    const [choice, setChoice] = useState<BrainView['choice'] | null>(null);
    useEffect(() => {
        let alive = true;
        api.brain().then(
            (view) => alive && setChoice(view.choice),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, []);
    return choice ? backupWords(choice) : null;
}

/**
 * A Турбо's page. `device`: its record in the home; without one it is the computer the panel is open on, whose hub gives
 * no list of devices, and only its own things are shown.
 */
export function TurboPage({ device, helper, mine, sub }: { device?: HomeDevice; helper?: HelperView; mine: boolean; sub?: string }) {
    const panel = usePanel();
    const t = tr.device;
    const p = t.page;
    const { view: devices, several } = useHome();
    const { view, error } = useHelpers();
    const own = useOwnHealth();
    const change = useHelpersChange();
    const backup = useBackupWords();
    const [open, setOpen] = useSub<TurboSub>((sub as TurboSub) ?? null);
    const word = device ? deviceWord(device, mine) : thisIsMac() ? 'mac' : 'computer';
    const name = (mine ? own?.gateway?.name : undefined) ?? (device ? deviceTitle(device) : t.thisComputer);
    const manage = can('connectors.manage');
    const settable = manage && !!helper && !helper.builtin;
    const home = useThisHome(mine, devices);
    const hub = centreOf(devices);
    const at = helper ? modelsAt(view, helper, mine) : null;
    const models = useModels({ at: at ?? 'hub', every: 15_000, on: !!at && can('station.view') });
    // Another computer led from here: what is changed goes to it, now or once it is back.
    const led = !mine && !!models.view && (models.far?.state === 'up' || models.far?.state === 'away');
    const away = mine && !!VIA && !!hub && hub.state !== 'online';
    const troubled = !mine && !!device && (device.state === 'asleep' || device.state === 'offline');
    const waking = useWake(helper?.id, troubled);
    const check = (): void => void (mine ? readHelpers(true) : helper && change.run(() => api.checkHelper(helper.id)));
    const remove = async (): Promise<void> => {
        if (!helper) return;
        const h = tr.helpers;
        if (!(await ask({ title: h.removeTitle(helper.name), text: h.removeText, ok: h.removeOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) panel.go('home', 'devices');
    };
    const leave = async (): Promise<void> => {
        if (!(await ask({ title: t.leaveTitle, text: t.leaveText, ok: t.leaveOk, danger: true }))) return;
        if (await home.leave()) panel.go('home');
    };
    // The state line: asleep or away — who does its work meanwhile, and «Разбудить» when the hub can wake it.
    const cover = helper?.enabled && !helper.without.includes('model') && helper.abilities.some((entry) => entry.id === 'model') && backup ? t.coversCloud : null;
    const state = troubled && device && helper && (
        <DevState
            title={led && device.state === 'asleep' ? pairOf(p.asleep, word) : troubleTitle(device)}
            text={waking.state === 'slept' ? t.notWoke : waking.state === 'woke' ? t.woke : led && can('models.manage') ? pairOf(p.asleepSub, word) : cover ? t.turboCovers(cover) : t.turboCoversNobody}
            action={
                manage &&
                (waking.may ? (
                    <DevStateButton busy={waking.state === 'waking'} onClick={() => void waking.wake()}>
                        {waking.state === 'waking' ? t.waking : t.wake}
                    </DevStateButton>
                ) : (
                    <DevStateButton busy={change.busy} onClick={check}>
                        {t.checkNow}
                    </DevStateButton>
                ))
            }
        />
    );
    const notes = [device?.kept && tr.devices.keptAbout, helper?.allowed === false && !device?.kept && view && tr.helpers.blocked(awayTitle(view.away))].filter((note): note is string => !!note);
    // The hub takes nothing from it though it answers: it is this hub itself, or a Turbo listed twice. Said in sight.
    const odd = helper?.state === 'self' || helper?.state === 'twin';
    const does = home.switchable && !home.helping ? t.helpHubOff : device && doesLine(device, view, several);
    const lead = [does, led && can('models.manage') && can('system.update') && p.fromHere].filter(Boolean).join(' ') || undefined;
    const others = helper?.abilities.filter((entry) => !(WORKS as readonly string[]).includes(entry.id) && entry.ready && helper.enabled && !helper.without.includes(entry.id)) ?? [];
    const helpRow = home.switchable && (
        <Row title={t.helpHub} sub={home.line} end={<Toggle checked={home.helping} label={t.helpHub} busy={home.busy} onChange={(on) => void home.setHelping(on)} />} />
    );
    const link = helper && (
        <Row title={t.link} value={helper.state === 'up' ? reachWords(helper.kind, !!helper.link) : <State tone={stateTone(helper)}>{stateWords(helper)}</State>} onClick={() => setOpen('link')} />
    );
    const own_ = mine && device?.kind !== 'phone';
    return (
        <DevPage
            title={name}
            marks={
                device && <DeviceMarks device={device} mine={mine} several={several} words={mine ? (away ? t.hubAway : t.onLineWithHub) : undefined} tone={mine ? (away ? 'warn' : 'ok') : undefined} />
            }
            lead={lead}
            menu={[
                ...((mine ? can('settings.edit') : manage && helper) ? [{ label: t.rename, act: () => setOpen('name') }] : []),
                ...(mine || (manage && helper) ? [{ label: t.checkLink, act: check }] : []),
                // A device that dials in pairs again with a new key from «Подключить снаружи».
                ...(!mine && manage && helper && !helper.dial ? [{ label: t.repair, act: () => setOpen('repair') }] : []),
                ...(mine && can('users.manage') ? [{ label: tr.helperPc.reportTitle, act: () => setOpen('report') }] : []),
            ]}
            state={
                <>
                    {mine && <MicDenied />}
                    {state}
                    {notes.map((note) => (
                        <Note key={note} tone="warn">
                            {note}
                        </Note>
                    ))}
                </>
            }
        >
            {odd && <Section group>{link}</Section>}
            {helpRow && !home.helping && <Section group>{helpRow}</Section>}
            {home.error && <Note tone="danger">{home.error}</Note>}
            {helper ? (
                <TurboWorks helper={helper} mine={mine} word={word} models={models} />
            ) : device && error ? (
                <Note tone="danger">{error}</Note>
            ) : device && !view ? (
                <SkeletonRows rows={4} icon label={t.reading} />
            ) : (
                device && !mine && <Note>{tr.devices.givesNone}</Note>
            )}
            {own_ ? (
                <OwnSettings device={device} word={word} />
            ) : (
                <>
                    {helper && (helper.version || models.far?.computer?.version) && <FarVersion helper={helper} models={models} word={word} older={!!device?.older} />}
                    {device?.kind === 'computer' && <FarSettings device={device} word={word} />}
                </>
            )}
            <More id="turbo" inside={pairOf(mine ? p.foldHere : p.foldFar, word)} open={!!sub}>
                {mine && can('models.manage') && (
                    <Section group>
                        <Row title={pairOf(p.modelsHere, word)} sub={p.modelsSub} onClick={() => setOpen('models')} />
                    </Section>
                )}
                <DevSection title={p.link}>
                    {home.helping && helpRow}
                    {mine && home.switchable && <Row title={tr.helpers.clientGives} onClick={() => setOpen('gives')} />}
                    {/* The list goes under the title: as a one-line value on the right it squeezed «Ещё берёт» to a letter a line (owner, 07.12). */}
                    {settable && <Row title={t.moreTakes} sub={others.length ? formatList(others.map((entry) => abilityTitle(entry.id).toLowerCase())) : t.moreTakesNone} onClick={() => setOpen('more')} />}
                    {helper && can('connectors.view') && <Row title={pairOf(p.ifSleeps, word)} sub={p.ifSleepsSub} value={backup ?? undefined} onClick={() => setOpen('fall')} />}
                    {(helper || mine) && can('connectors.view') && (
                        <Row title={pairOf(mine ? p.plugged : p.pluggedFar, word)} sub={p.pluggedSub} onClick={() => setOpen(mine ? 'shares' : 'plugged')} />
                    )}
                    {mine && hub && (
                        <Row
                            title={t.hub}
                            value={
                                <State tone={hub.state === 'online' ? 'ok' : 'warn'}>
                                    {deviceTitle(hub)}
                                </State>
                            }
                            onClick={() => openDevice(panel, hub.id)}
                        />
                    )}
                    {mine && can('users.manage') && (
                        <Row
                            icon={
                                <Tile>
                                    <KKey size={16} />
                                </Tile>
                            }
                            title={t.key}
                            value={t.keyShow}
                            onClick={() => setOpen('key')}
                        />
                    )}
                    {mine && home.clients !== null && <Row title={t.otherHomes} value={home.others ? t.helpsCount(home.others) : t.helpsNobody} onClick={() => setOpen('homes')} />}
                    {mine && <DialsRow onOpen={() => setOpen('dials')} />}
                    {!odd && link}
                    {!mine && helper && <TurboHubRow helper={helper} />}
                </DevSection>
                {home.leaveError && <Note tone="danger">{home.leaveError}</Note>}
                {mine && home.client && manage && (
                    <DevDanger>
                        <DangerRow sub={pairOf(p.leaveSub, word)} onClick={() => void leave()}>
                            {t.leaveHome}
                        </DangerRow>
                    </DevDanger>
                )}
                {!mine && settable && (
                    <DevDanger>
                        <DangerRow sub={pairOf(p.leaveSub, word)} disabled={change.busy} onClick={() => void remove()}>
                            {t.removeFromHome}
                        </DangerRow>
                    </DevDanger>
                )}
            </More>
            {change.error && <Note tone="danger">{change.error}</Note>}
            {open === 'more' && helper && <WithoutSheet helper={helper} onClose={() => setOpen(null)} />}
            {open === 'models' && mine && <ComputerModels at="own" title={pairOf(p.modelsHere, word)} onClose={() => setOpen(null)} />}
            {open === 'fall' && view && (
                <DevSub title={pairOf(p.ifSleeps, word)} onClose={() => setOpen(null)}>
                    <FallSection view={view} station={panel.health?.placement?.role === 'station'} />
                </DevSub>
            )}
            {open === 'plugged' && helper && (
                <DevSub title={pairOf(p.pluggedFar, word)} about={tr.devices.pluggedSub} onClose={() => setOpen(null)}>
                    <Plugged place={helper.id} bare />
                </DevSub>
            )}
            {open === 'shares' && <SharesWindow title={pairOf(p.plugged, word)} onClose={() => setOpen(null)} />}
            {open === 'link' && helper && <LinkWindow helper={helper} onClose={() => setOpen(null)} />}
            {open === 'name' &&
                (mine ? (
                    <GatewayNameSheet name={name} onClose={() => setOpen(null)} />
                ) : (
                    helper && (
                        <NameWindow
                            title={tr.helpers.nameTitle}
                            name={helper.name}
                            onSave={async (value) => applyHelpers(await api.updateHelper(helper.id, { name: value }))}
                            onClose={() => setOpen(null)}
                        />
                    )
                ))}
            {open === 'repair' && helper && view && <AddHelperSheet repair={helper} listed={view.helpers} onClose={() => setOpen(null)} onDone={() => undefined} />}
            {open === 'gives' && home.client && <ClientSheet client={home.client} onClose={() => setOpen(null)} onSaved={home.setClients} />}
            {open === 'key' && <KeySheet onClose={() => setOpen(null)} />}
            {open === 'homes' && <OtherHomesWindow except={home.client?.id} onClose={() => setOpen(null)} />}
            {open === 'dials' && <DialHubsWindow onClose={() => setOpen(null)} />}
            {open === 'report' && <ReportWindow onClose={() => setOpen(null)} />}
        </DevPage>
    );
}

/** The version of another computer, and «Обновить» when its own feed offers it a newer one: the hub asks it to put it in. */
function FarVersion({ helper, models, word, older }: { helper: HelperView; models: Models; word: DeviceWord; older: boolean }) {
    const p = tr.device.page;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const far = models.far;
    const waits = far?.waits.update;
    const update = far?.computer?.update;
    const offered = offeredVersion(update ?? null);
    // One that is updated only where it runs says what to do there, and has no button.
    const byHand = offered && !update?.canInstall ? update?.hint : undefined;
    const goes = !!waits?.given || !!update?.installing;
    const run = async (job: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        try {
            await job();
            models.refreshView();
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const said = goes ? p.updateGoes(waits?.to ?? update?.available?.version) : waits ? pairOf(p.updateWaits, word) : offered ? [p.versionOut(offered), byHand].filter(Boolean).join('. ') : older ? tr.device.versionOlder : undefined;
    return (
        <>
            <Section group>
                <VersionRow
                    version={helper.version ?? far?.computer?.version ?? ''}
                    sub={said}
                    end={
                        waits && !goes ? (
                            can('system.update') && (
                                <Button size="sm" kind="ghost" busy={busy} onClick={() => void run(() => api.callOffComputer(helper.id, 'update'))}>
                                    {tr.models.cancelUpper}
                                </Button>
                            )
                        ) : offered && !goes && !byHand ? (
                            <Button size="sm" busy={busy} onClick={() => void run(() => api.updateComputer(helper.id))}>
                                {p.update}
                            </Button>
                        ) : undefined
                    }
                />
            </Section>
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

/**
 * This computer's part in the home the panel shows, at its own gateway: the client it helps first, «Помогать хабу»
 * (docs/plans/self-host.md, 2.1), the other homes it helps, and leaving. Nothing for another computer.
 */
function useThisHome(mine: boolean, devices: HomeDevices | undefined) {
    const t = tr.device;
    const [clients, setClients] = useClients(mine);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [leaveError, setLeaveError] = useState<string | null>(null);
    const client = clients?.find((entry) => (devices?.home.id ? entry.home?.id === devices.home.id : false)) ?? null;
    // Its home by another road (dialed from outside, 2.7) is the same home, not another.
    const others = (clients ?? []).filter((entry) => entry !== client && !(client?.home && entry.home?.id === client.home.id)).length;
    // For the hub it helps over the link. A gateway without the mark (`window`) does not know the switch.
    const switchable = !!client && client.via === 'link' && client.window !== undefined && can('connectors.manage');
    const helping = !!client && !client.window;
    const line = !helping ? t.helpHubOff : client && client.gives.length > 0 ? t.helpHubOn(formatList(client.gives.map((id) => abilityTitle(id).toLowerCase()))) : t.helpHubNothing;
    const setHelping = async (on: boolean): Promise<void> => {
        if (!client) return;
        setBusy(true);
        setError(null);
        try {
            setClients((await ownApi.setClientHelping(client.id, on)).clients);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const leave = async (): Promise<boolean> => {
        if (!client) return false;
        try {
            setClients((await ownApi.removeClient(client.id)).clients);
            return true;
        } catch (e) {
            setLeaveError(problemOf(e));
            return false;
        }
    };
    return { clients, setClients, client, others, switchable, helping, line, busy, error, setHelping, leave, leaveError };
}

/** «Хабы снаружи» of this computer; an older gateway has no such list. */
function DialsRow({ onOpen }: { onOpen: () => void }) {
    const [dials] = useDialHubs();
    if (!dials || !can('users.manage')) return null;
    return <Row title={tr.dial.hubsRow} value={dials.length ? tr.dial.hubsCount(dials.length) : tr.dial.hubsNone} onClick={onOpen} />;
}

/** «домашняя сеть», «через интернет», «облако»: how the hub reaches a device. */
export function reachWords(kind: 'home' | 'own' | 'cloud', linked: boolean): string {
    const t = tr.device;
    if (linked) return t.linkPass;
    return kind === 'home' ? t.linkHome : kind === 'own' ? t.linkOwn : t.linkCloud;
}

/** «Связь»: how the hub reaches a device, what went wrong with it, and its place among the Турбо the hub asks in turn. */
export function LinkWindow({ helper, onClose }: { helper: HelperView; onClose: () => void }) {
    const t = tr.device;
    const { view } = useHelpers();
    const change = useHelpersChange();
    if (!view) return null;
    const stored = view.helpers.filter((entry) => !entry.builtin);
    const at = stored.findIndex((entry) => entry.id === helper.id);
    const lines = connectionLines(helper, view);
    const move = (by: -1 | 1): void => {
        const to = at + by;
        if (at < 0 || to < 0 || to >= stored.length) return;
        const next = stored.slice();
        [next[at], next[to]] = [next[to], next[at]];
        applyHelpers({ ...view, helpers: [...view.helpers.filter((entry) => entry.builtin), ...next] });
        void change.run(() => api.orderHelpers(next.map((entry) => entry.id)));
    };
    const turns = can('connectors.manage') && !helper.relay && helper.dial?.device !== 'phone' && at >= 0 && stored.length >= 2;
    return (
        <DevSub title={t.link} onClose={onClose}>
            <Section group>
                <Row title={t.connectionState} sub={lines.length ? <Lines lines={lines} /> : undefined} value={<State tone={stateTone(helper)}>{stateWords(helper)}</State>} />
                {helper.dial?.device !== 'phone' && <Row title={t.whereIs} value={placeTitle(helper.kind)} />}
                {turns && (
                    <Row
                        title={t.order}
                        sub={t.orderSub}
                        value={t.orderOf(at + 1, stored.length)}
                        end={
                            <>
                                <IconButton label={tr.helpers.moveUp(helper.name)} icon={KUp} disabled={change.busy || at === 0} onClick={() => move(-1)} />
                                <IconButton label={tr.helpers.moveDown(helper.name)} icon={KDown} disabled={change.busy || at === stored.length - 1} onClick={() => move(1)} />
                            </>
                        }
                    />
                )}
            </Section>
            {change.error && <Note tone="danger">{change.error}</Note>}
        </DevSub>
    );
}

/** The page of any computer: the hub's, a Турбо's, or this one's whose hub gives no list. */
export function ComputerPage({ device, mine, sub }: { device?: HomeDevice; mine: boolean; sub?: string }) {
    const { view } = useHelpers();
    if (device?.roles.includes('centre')) return <HubComputerPage device={device} mine={mine} sub={sub} />;
    return <TurboPage device={device} helper={device && helperOfDevice(device, view)} mine={mine || !device} sub={sub} />;
}
