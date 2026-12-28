// The window «Этот компьютер» on a second computer (docs/plans/one-interface-devices.md, stage D7;
// docs/plans/settings-simple.md): the same window as a Turbo's, opened on the computer itself. In sight: whether it helps
// the hub («Помогать хабу», «Что давать») and what the hub takes from it. In «Дополнительно»: its own things, its
// connection with the home and «Выйти из дома», which lets the hub go. What the hub takes is the hub's (through the
// pass); its own things are set at its own gateway past the pass (`ownApi`): its models and voices, the microphone and the
// key, keep-awake, what is plugged into it and what it shares, its version, its name, the connection key and the other
// homes it helps. RAM and storage are not shown (the note for later, section 3, item 3).

import { useState } from 'preact/hooks';

import { ApiError, api, can, ownApi, problemOf } from '../api';
import type { Ability, BrainView, ClientView, HomeDevice, HomeDevices, ShareKind, SharesView } from '../api';
import { abilityTitle, applyHelpers, readHelpers, useHelpers } from '../helpers';
import { useOwnHealth, usePluggedTurn } from '../home-devices';
import { formatList, tr } from '../i18n';
import { KHomeIcon } from '../kit/areas/set-home';
import { KKey } from '../kit/icons';
import { More } from '../kit/more';
import { Button, DangerRow, Note, Row, Section, SkeletonRows, State, Tile, Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { since } from '../time';
import { ask } from '../ui/confirm';
import { VIA } from '../via';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { DevDanger, DevSection, DevSub, DevWindow, helperOfDevice, useSub } from './device-parts';
import { TakesRows } from './device-turbo';
import { DialHubsWindow, useDialHubs } from './dial';
import { WithoutSheet, useHelpersChange } from './helpers';
import { useKeepAwake } from './this-computer';
import { ClientSheet, GatewayNameSheet, KeySheet } from './helper-pc';
import { Updates } from './house';
import { ComputerEar } from './places';
import { HearingList, VoicesList, useModels } from './models';

type Sub = 'more' | 'models' | 'mic' | 'shares' | 'version' | 'hub' | 'homes' | 'key' | 'name' | 'report' | 'gives' | 'dials';

/** The homes this computer helps, at its own gateway; null — an older gateway without the list. */
function useClients(): [ClientView[] | null | undefined, (next: ClientView[]) => void, () => void] {
    const panel = usePanel();
    const [clients, setClients] = useState<ClientView[] | null>();
    const reread = usePoll({
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            ownApi.helperClients(signal).then(
                (answer) => !signal.aborted && setClients(answer.clients),
                (e) => !signal.aborted && e instanceof ApiError && e.status === 404 && setClients(null),
            ),
    });
    return [clients, setClients, reread];
}

export function ThisWindow({ device, devices, sub, onClose }: { device?: HomeDevice; devices?: HomeDevices; sub?: string; onClose: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const own = useOwnHealth();
    const { view } = useHelpers();
    const change = useHelpersChange();
    const awake = useKeepAwake(true);
    const key = keyLabel(useTalkKeyChoice());
    const [clients, setClients] = useClients();
    const [dials] = useDialHubs();
    const [open, setOpen] = useSub<Sub>((sub as Sub) ?? null);
    const [leaveError, setLeaveError] = useState<string | null>(null);
    const [helpBusy, setHelpBusy] = useState(false);
    const [helpError, setHelpError] = useState<string | null>(null);
    const helper = device ? helperOfDevice(device, view) : undefined;
    const name = own?.gateway?.name ?? device?.name ?? t.thisComputer;
    const hub = devices?.devices.find((entry) => entry.id === devices.centre);
    const hubName = hub?.name ?? devices?.home.name;
    // The home the panel shows is the client this computer helps first; the others are «Другие дома».
    const home = clients?.find((entry) => (devices?.home.id ? entry.home?.id === devices.home.id : false)) ?? null;
    // Its home by another road (dialed from outside, 2.7) is the same home, not another.
    const others = (clients ?? []).filter((entry) => entry !== home && !(home?.home && entry.home?.id === home.home.id));
    const away = VIA && hub?.state !== 'online' && !!hub;
    const settable = !!helper && can('connectors.manage') && !helper.builtin;
    const give = (ability: Ability, on: boolean): void => {
        if (!helper) return;
        void change.run(() => api.updateHelper(helper.id, { without: on ? helper.without.filter((entry) => entry !== ability) : [...helper.without, ability] }));
    };
    // «Помогать хабу» (docs/plans/self-host.md, 2.1): at this computer's own gateway, for the hub it helps over the
    // link. A gateway without the mark (`window`) does not know the switch.
    const switchable = !!home && home.via === 'link' && home.window !== undefined && can('connectors.manage');
    const helping = !!home && !home.window;
    const helpLine = !helping
        ? t.helpHubOff
        : home && home.gives.length > 0
          ? t.helpHubOn(formatList(home.gives.map((id) => abilityTitle(id).toLowerCase())))
          : t.helpHubNothing;
    const setHelping = async (on: boolean): Promise<void> => {
        if (!home) return;
        setHelpBusy(true);
        setHelpError(null);
        try {
            setClients((await ownApi.setClientHelping(home.id, on)).clients);
        } catch (e) {
            setHelpError(problemOf(e));
        } finally {
            setHelpBusy(false);
        }
    };
    const leave = async (): Promise<void> => {
        if (!home) return;
        if (!(await ask({ title: t.leaveTitle, text: t.leaveText, ok: t.leaveOk, danger: true }))) return;
        try {
            setClients((await ownApi.removeClient(home.id)).clients);
            onClose();
        } catch (e) {
            setLeaveError(problemOf(e));
        }
    };
    const shown = device ?? ({ id: 'this', kind: 'computer', name, roles: ['turbo'], hears: false, state: 'online', copy: false } as HomeDevice);
    return (
        <>
            <DevWindow
                device={shown}
                name={t.thisComputer}
                about={name}
                mine
                chip={tr.setHome.chipTurbo}
                stateWords={away ? t.hubAway : t.onLineWithHub}
                tone={away ? 'warn' : 'ok'}
                menu={[
                    ...(can('settings.edit') ? [{ label: t.rename, act: () => setOpen('name') }] : []),
                    { label: t.checkLink, act: () => void readHelpers(true) },
                    ...(can('users.manage') ? [{ label: tr.helperPc.reportTitle, act: () => setOpen('report') }] : []),
                ]}
                onClose={onClose}
            >
                {switchable && (
                    <Section group>
                        <Row
                            title={t.helpHub}
                            sub={helpLine}
                            end={<Toggle checked={helping} label={t.helpHub} busy={helpBusy} onChange={(on) => void setHelping(on)} />}
                        />
                        <Row title={tr.helpers.clientGives} onClick={() => setOpen('gives')} />
                    </Section>
                )}
                {helpError && <Note tone="danger">{helpError}</Note>}
                {helper && view && (
                    <DevSection title={t.takes}>
                        <TakesRows helper={helper} settable={settable} busy={change.busy} onGive={give} onMore={() => setOpen('more')} />
                    </DevSection>
                )}
                {change.error && <Note tone="danger">{change.error}</Note>}
                <More id="this" inside={t.foldThis} open={!!sub}>
                    <DevSection title={t.ownComputer}>
                        {can('models.manage') && <Row title={t.models} onClick={() => setOpen('models')} />}
                        <Row title={t.micKey} value={key} onClick={() => setOpen('mic')} />
                        {awake.shown && (
                            <Row
                                title={tr.setHome.keepAwake}
                                sub={t.keepAwakeTurboSub}
                                end={<Toggle checked={awake.on} label={tr.setHome.keepAwake} busy={awake.busy} disabled={!can('settings.edit')} onChange={awake.set} />}
                            />
                        )}
                        {can('connectors.view') && <Row title={t.pluggedShares} onClick={() => setOpen('shares')} />}
                        {can('station.view') && <Row title={t.version} value={own?.build?.version ? `DuoWave ${own.build.version}` : undefined} onClick={() => setOpen('version')} />}
                    </DevSection>
                    <DevSection title={t.homeLink}>
                        {hubName && <Row title={t.hub} value={hubName} onClick={() => setOpen('hub')} />}
                        {can('users.manage') && (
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
                        {clients !== null && <Row title={t.otherHomes} value={others.length ? t.helpsCount(others.length) : t.helpsNobody} onClick={() => setOpen('homes')} />}
                        {dials && can('users.manage') && <Row title={tr.dial.hubsRow} value={dials.length ? tr.dial.hubsCount(dials.length) : tr.dial.hubsNone} onClick={() => setOpen('dials')} />}
                    </DevSection>
                    {leaveError && <Note tone="danger">{leaveError}</Note>}
                    {home && can('connectors.manage') && (
                        <DevDanger>
                            <DangerRow onClick={() => void leave()}>{t.leaveHome}</DangerRow>
                        </DevDanger>
                    )}
                </More>
            </DevWindow>
            {open === 'more' && helper && <WithoutSheet helper={helper} onClose={() => setOpen(null)} />}
            {open === 'models' && <ComputerModels own onClose={() => setOpen(null)} />}
            {open === 'mic' && (
                <DevSub title={t.micKey} onClose={() => setOpen(null)}>
                    {/* The app's ear of this computer and its talk key (the trial of main 27.11): at its own gateway. */}
                    <ComputerEar />
                    <Section group>
                        <Row
                            title={tr.one.pages.talk.title}
                            onClick={() => {
                                onClose();
                                panel.go('settings', 'talk');
                            }}
                        />
                    </Section>
                </DevSub>
            )}
            {open === 'shares' && <SharesWindow onClose={() => setOpen(null)} />}
            {open === 'version' && (
                <DevSub title={t.version} onClose={() => setOpen(null)}>
                    <Updates own />
                </DevSub>
            )}
            {open === 'hub' && hub && (
                <DevSub title={t.hub} about={t.hubWindowLead} onClose={() => setOpen(null)}>
                    <Section group>
                        <Row title={hubName ?? hub.name} value={<State tone={hub.state === 'online' ? 'ok' : 'warn'}>{hub.state === 'online' ? t.speakerOnLine : t.offline}</State>} />
                        {home && home.via === 'link' && <Row title={t.hubState} value={tr.helpers.viaLink} />}
                    </Section>
                </DevSub>
            )}
            {open === 'homes' && <OtherHomesWindow except={home?.id} onClose={() => setOpen(null)} />}
            {open === 'dials' && <DialHubsWindow onClose={() => setOpen(null)} />}
            {open === 'gives' && home && <ClientSheet client={home} onClose={() => setOpen(null)} onSaved={setClients} />}
            {open === 'report' && <ReportWindow onClose={() => setOpen(null)} />}
            {open === 'key' && <KeySheet onClose={() => setOpen(null)} />}
            {open === 'name' && <GatewayNameSheet name={name} onClose={() => setOpen(null)} />}
        </>
    );
}

/**
 * «Другие дома»: the homes this computer helps besides the one the panel shows (`except`), at its own gateway: what it
 * gives each, «Что давать» and «Отключить» for one linked by a key.
 */
export function OtherHomesWindow({ except, onClose }: { except?: string; onClose: () => void }) {
    const t = tr.device;
    const [clients, setClients, reread] = useClients();
    const [client, setClient] = useState<ClientView | null>(null);
    // The home shown, by any road (at home, and dialed from outside: 2.7), is not another home.
    const skipped = except ? clients?.find((entry) => entry.id === except)?.home?.id : undefined;
    const others = (clients ?? []).filter((entry) => (!except || entry.id !== except) && !(skipped && entry.home?.id === skipped));
    return (
        <>
            <DevSub title={t.otherHomes} about={tr.setHome.helpsRowSub} onClose={onClose}>
                {clients === undefined ? (
                    <SkeletonRows rows={2} label={t.reading} />
                ) : others.length === 0 ? (
                    <Note>{tr.helpers.helpsNone}</Note>
                ) : (
                    <Section group>
                        {others.map((entry) => (
                            <ClientRow
                                key={entry.id}
                                client={entry}
                                onOpen={() => setClient(entry)}
                                onRemoved={(next) => {
                                    setClients(next);
                                    reread();
                                }}
                            />
                        ))}
                    </Section>
                )}
            </DevSub>
            {client && <ClientSheet client={client} onClose={() => setClient(null)} onSaved={setClients} />}
        </>
    );
}

/**
 * «Отчёт для разработчика»: something does not work on this computer — the report is copied and sent to us. Secrets,
 * the home folder, the name and the mail are taken out of it (the Windows test 21.11).
 */
function ReportWindow({ onClose }: { onClose: () => void }) {
    const t = tr.helperPc;
    const [text, setText] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<string | null>(null);
    const collect = async (): Promise<void> => {
        setBusy(true);
        setNote(null);
        try {
            const report = await ownApi.developerReport();
            setText(report.text);
            try {
                await navigator.clipboard.writeText(report.text);
                setNote(t.reportCopied);
            } catch {
                setNote(t.reportSelect);
            }
        } catch (e) {
            setNote(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <DevSub
            title={t.reportTitle}
            about={t.reportAbout}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} onClick={() => void collect()}>
                        {t.reportCollect}
                    </Button>
                </>
            }
        >
            {note && <p class="k-sub" role="status">{note}</p>}
            {text !== null && <textarea class="k-textarea" readOnly rows={8} aria-label={t.reportTitle} value={text} onFocus={(event) => (event.target as HTMLTextAreaElement).select()} />}
        </DevSub>
    );
}

/** One home this computer helps: its gateways, what it gives it, and its state; «Отключить» for one linked by a key. */
function ClientRow({ client, onOpen, onRemoved }: { client: ClientView; onOpen: () => void; onRemoved: (clients: ClientView[]) => void }) {
    const names = client.gateways.map((gateway) => gateway.name).join(', ') || client.name;
    const online = client.gateways.some((gateway) => gateway.online);
    const last = client.gateways.map((gateway) => gateway.lastSeen ?? '').sort().pop();
    const gives = client.gives.length ? formatList(client.gives.map((id) => abilityTitle(id).toLowerCase())) : undefined;
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: tr.helpers.clientRemoveTitle(names), text: tr.helpers.clientRemoveText, ok: tr.helpers.clientRemove, danger: true }))) return;
        onRemoved((await ownApi.removeClient(client.id)).clients);
    };
    const manage = client.via === 'link' && can('connectors.manage');
    return (
        <Row
            icon={
                <Tile>
                    <KHomeIcon size={16} />
                </Tile>
            }
            title={names}
            sub={gives}
            value={<State tone={online ? 'ok' : 'off'}>{online ? tr.helpers.helpsOnline : last ? tr.helpers.helpsSeen(since(last)) : tr.helpers.helpStationAway}</State>}
            end={
                manage ? (
                    <>
                        <Button size="sm" onClick={onOpen}>
                            {tr.helpers.clientGives}
                        </Button>
                        <Button size="sm" kind="ghost" onClick={() => void remove()}>
                            {tr.helpers.clientRemove}
                        </Button>
                    </>
                ) : undefined
            }
        />
    );
}

/**
 * «Подключено и чем делится» (docs/plans/turbo-devices.md, section 3): by kind of this computer's devices, whether the
 * home gets it and what is plugged in now. A camera, a microphone and keyboard-like devices go to the home only when
 * turned on here. Read at this computer's own gateway; all the ticks go at once.
 */
function SharesWindow({ onClose }: { onClose: () => void }) {
    const t = tr.helperPc;
    const turn = usePluggedTurn();
    const manage = can('connectors.manage');
    const [view, setView] = useState<SharesView | null>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    usePoll({
        version: turn,
        read: (signal) =>
            api.pluggedShares(signal).then(
                (fresh) => {
                    if (signal.aborted) return;
                    setView(fresh);
                    setError(null);
                },
                (e) => {
                    if (signal.aborted) return;
                    if (e instanceof ApiError && (e.status === 403 || e.status === 404)) setView(null);
                    else setError(problemOf(e));
                },
            ),
    });
    const save = async (kinds: ShareKind[], kind: string, on: boolean): Promise<void> => {
        const ticks = Object.fromEntries(kinds.map((entry) => [entry.kind, entry.kind === kind ? on : entry.given]));
        setBusy(true);
        setError(null);
        try {
            setView(await api.setPluggedShares(ticks));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <DevSub title={tr.device.pluggedShares} onClose={onClose}>
            {view === undefined && !error && <SkeletonRows rows={2} label={tr.device.reading} />}
            {view === null && <Note>{tr.device.nothingPluggedHere}</Note>}
            {view && view.kinds.length === 0 && <Note>{tr.device.nothingPluggedHere}</Note>}
            {view && view.kinds.length > 0 && (
                <Section group>
                    {view.kinds.map((kind) => {
                        const things = kind.instances.map((thing) => thing.title).filter((title) => title && title !== kind.title);
                        const plugged = things.length > 0 ? things.join(', ') : kind.instances.length === 0 ? t.sharesNothing : undefined;
                        return (
                            <Row
                                key={kind.kind}
                                title={kind.title}
                                sub={plugged}
                                end={<Toggle checked={kind.given} label={kind.title} disabled={!manage || busy} onChange={(on) => void save(view.kinds, kind.kind, on)} />}
                            />
                        );
                    })}
                </Section>
            )}
            {view?.kinds.some((kind) => kind.sensitive) && <p class="k-sub">{t.sharesSensitive}</p>}
            {view && !manage && <p class="k-sub">{t.sharesAdminOnly}</p>}
            {error && <Note tone="danger">{error}</Note>}
        </DevSub>
    );
}

export { applyHelpers };

/**
 * «Модели и голоса на нём» of the computer the panel is opened on (board `DevSub`, the first column): its hearing and
 * its voices, each downloaded or removed here; the models for answers stand in «Модель». `own` — at its own gateway
 * past the pass (a second computer).
 */
export function ComputerModels({ own = false, onClose }: { own?: boolean; onClose: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const m = useModels({ own });
    return (
        <DevSub title={t.modelsTurboTitle} onClose={onClose}>
            <CharacterVoiceSection />
            <HearingList m={m} />
            <VoicesList m={m} />
            {own ? (
                <OwnAnswerModels />
            ) : (
                <Section group>
                    <Row
                        title={t.modelsForAnswers}
                        onClick={() => {
                            onClose();
                            panel.go('settings', 'thinking');
                        }}
                    />
                </Section>
            )}
            {m.needs.dialog}
        </DevSub>
    );
}

/**
 * «Модели для ответов» on a second computer: its own Ollama or LM Studio, at its own gateway past the pass. A model
 * that answers here is what the hub may give its answers to (the switch «Модель» in this computer's window on the hub).
 * Before, the row led to the hub's «Модель», and a Turbo had no way to offer its model (owner's hand check 01.12).
 */
function OwnAnswerModels() {
    const t = tr.device;
    const [brain, setBrain] = useState<BrainView | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const reread = usePoll({
        every: 60_000,
        read: (signal) => ownApi.brain().then((view) => !signal.aborted && setBrain(view)),
    });
    const locals = (brain?.providers ?? []).filter((provider) => provider.local);
    /** Each local server in turn: the first that answers its check stays, a silent one is not left behind. */
    const find = (): void => {
        setBusy(true);
        setError(null);
        void (async () => {
            try {
                const here = brain ?? (await ownApi.brain());
                for (const preset of here.presets.filter((entry) => entry.local)) {
                    const existing = here.providers.find((provider) => provider.preset === preset.id);
                    const provider = existing ?? (await ownApi.addProvider({ preset: preset.id }));
                    const check = await ownApi.checkProvider(provider.id).catch(() => null);
                    if (check?.ok && check.model) {
                        if (!here.choice.fast) await ownApi.chooseBrain({ fast: { provider: provider.id, model: check.model } });
                        return;
                    }
                    if (!existing) await ownApi.removeProvider(provider.id).catch(() => undefined);
                }
                setError(t.ownModelsNone);
            } catch (e) {
                setError(problemOf(e));
            } finally {
                setBusy(false);
                reread();
            }
        })();
    };
    return (
        <Section title={t.modelsForAnswers} group>
            {brain === null ? (
                <SkeletonRows rows={1} label={t.modelsForAnswers} />
            ) : (
                locals.map((provider) => (
                    <Row
                        key={provider.id}
                        title={provider.title}
                        value={
                            provider.check?.ok ? (
                                <State tone="ok">{provider.check.model ?? t.ownModelAnswers}</State>
                            ) : (
                                <State tone="warn">{provider.check ? t.ownModelSilent : t.ownModelUnchecked}</State>
                            )
                        }
                    />
                ))
            )}
            <Note>{locals.length > 0 ? t.ownModelsNote : t.ownModelsEmpty}</Note>
            {error && <Note tone="warn">{error}</Note>}
            <Button kind="outline" busy={busy} onClick={find}>
                {locals.length > 0 ? t.ownModelsCheck : t.ownModelsFind}
            </Button>
        </Section>
    );
}

/** The character's voice model, where a Turbo makes it. */
function CharacterVoiceSection() {
    const { view } = useHelpers();
    const turbo = view?.helpers.some((helper) => !helper.builtin && helper.abilities.some((entry) => entry.id === 'voice'));
    if (!turbo) return null;
    return <Note>{tr.device.modelsTurboNote}</Note>;
}
