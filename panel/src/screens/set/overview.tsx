// «Обзор» (docs/plans/one-interface.md, stage 6; board `Settings`): whether hearing, the model, the voice and the agent
// work, what is connected, the home's devices, and the switch of this computer. Each row says what it does now, as the
// gateway says it, and its state on the right; a tap opens its page. Above them, what needs a look (the home's status,
// `/api/v1/home/status`) with the button that fixes it.
//
// Hearing comes from the gateway's «Где сейчас» (`/api/v1/helpers` → `now`): the home's status has no hearing row
// (docs/plans/one-interface-later.md, item 13). «Запускать при входе» is not shown until it has its route (item 3).

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import {
    api,
    can,
    problemOf,
    type Ability,
    type BrainView,
    type HarnessView,
    type HomeStatusRow,
    type HomeStatusView,
    type McpServer,
    type ConnectorView,
    type OwnAgentStatus,
    type WhereRow,
} from '../../api';
import { useHelpers } from '../../helpers';
import { useHomeDevices, useOwnHealth, useThisDevice } from '../../home-devices';
import { dotOf } from '../../home-model';
import { tr } from '../../i18n';
import { KAgent, KDevices, KMic, KModel, KPlug, KWave } from '../../kit/icons';
import { Note, Row, Section, State, Tile, Toggle, type Tone } from '../../kit/parts';
import { usePoll } from '../../poll';
import { usePanel } from '../../shell/context';
import { HomeStatusRows, useHomeStatus } from '../home-status';
import { useVariants } from '../variants';
import { SetPage } from './page';
import '../../kit/areas/set-main.css';

/** The state on the right of a row: a dot and its words, or plain grey words («подключено 3», «одно»). */
interface Said {
    sub: string;
    value?: ComponentChildren;
}

const state = (tone: Tone, words: string): ComponentChildren => <State tone={tone}>{words}</State>;

/** A grey line in place of a row's second line while the gateway answers: when it comes, nothing moves. */
const waiting = <span class="k-skel is-thin" style={{ width: '46%' }} />;

/** «a», «a и b», «a, b и c». */
function listOf(items: string[]): string {
    if (items.length < 2) return items[0] ?? '';
    return `${items.slice(0, -1).join(', ')} ${tr.setMain.and} ${items[items.length - 1]}`;
}

/** The worst of the home's status rows that speak of one thing: bad, then warn; all green — null. */
function worst(view: HomeStatusView | null, ids: Array<HomeStatusRow['id']>): HomeStatusRow | null {
    const rows = (view?.rows ?? []).filter((row) => ids.includes(row.id) && row.state !== 'ok');
    return rows.find((row) => row.state === 'bad') ?? rows[0] ?? null;
}

const toneOf = (row: HomeStatusRow): Tone => (row.state === 'bad' ? 'danger' : 'warn');

/** Who hears or speaks now, in the gateway's words of «Где сейчас». */
function giverSub(row: WhereRow | undefined, ability: 'hearing' | 'voice', station: boolean): string {
    const t = tr.setMain;
    const hearing = ability === 'hearing';
    if (!row) return '';
    switch (row.by) {
        case 'here':
            return hearing ? (station ? t.hearHereStation : t.hearHere) : station ? t.speakHereStation : t.speakHere;
        case 'helper':
            return hearing ? t.hearBy(row.name ?? '') : t.speakBy(row.name ?? '');
        case 'cloud':
            return hearing ? t.hearCloud(row.name ?? '') : t.speakCloud(row.name ?? '');
        case 'yandex':
            return hearing ? t.hearYandex : t.speakAlice;
        default:
            return hearing ? t.hearNone : t.speakNone;
    }
}

/** The model in a line: «OpenRouter, быстрая gpt-5-mini, умная claude-sonnet-4.5»; two services — only their names. */
function modelSub(view: BrainView): string {
    const t = tr.setMain;
    const { choice, providers, env } = view;
    const title = (id: string | undefined) => providers.find((provider) => provider.id === id)?.title ?? id ?? '';
    if (!choice.fast) return env.usable ? t.modelEnv(env.title, env.models.fast) : t.modelNone;
    // Both picked by DuoWave itself (stage 10, item 5): the board's line.
    if (choice.autoFast && choice.autoSmart) return t.modelAuto(title(choice.fast.provider));
    const smart = choice.smart ?? choice.fast;
    if (smart.provider !== choice.fast.provider) return t.modelTwo(title(choice.fast.provider), title(smart.provider));
    // A model of a service of many is named with its maker («openai/gpt-5-mini»): the line takes the name alone.
    const short = (model: string) => model.split('/').pop() ?? model;
    return t.modelOne(title(choice.fast.provider), short(choice.fast.model), short(smart.model));
}

/** Is the model working: chosen, not out of its limit, its last check did not fail, the home says it answers. */
function modelValue(view: BrainView, status: HomeStatusView | null): ComponentChildren {
    const t = tr.setMain;
    const bad = worst(status, ['brain']);
    if (bad?.state === 'bad') return state('danger', t.broken);
    const { choice, providers, env } = view;
    if (!choice.fast && !env.usable) return state('warn', t.notChosen);
    const used = providers.filter((provider) => [choice.fast, choice.smart].some((pick) => pick?.provider === provider.id));
    if (used.some((provider) => provider.check && !provider.check.ok)) return state('danger', t.broken);
    if (used.some((provider) => provider.limit || provider.account?.problem === 'limit')) return state('warn', t.limit);
    if (bad) return state('warn', t.notChosen);
    return state('ok', t.works);
}

/** The built-in agent: in its own machine on this Mac; where it is now, as the gateway says. */
function agentSaid(agent: OwnAgentStatus): Said {
    const t = tr.setMain;
    if (!agent.supported) return { sub: agent.whyNot ?? t.agentElsewhere, value: state('off', t.notHere) };
    const share = agent.total > 0 ? Math.round((agent.bytes / agent.total) * 100) : null;
    const value = agent.paused
        ? state('danger', t.paused)
        : agent.phase === 'running'
          ? state('ok', t.works)
          : agent.phase === 'downloading' || agent.phase === 'unpacking'
            ? state('run', t.downloading(share))
            : agent.phase === 'starting'
              ? state('run', t.starting)
              : agent.phase === 'stopping'
                ? state('run', t.stopping)
                : agent.phase === 'failed'
                  ? state('danger', t.failed)
                  : state('off', t.off);
    return { sub: agent.phase === 'failed' && agent.error ? agent.error : t.agentBox, value };
}

/** What is connected: services, MCP servers and AI tools, joined as the page «Подключения» joins them. */
function connectedOf(connectors: ConnectorView[] | null, servers: McpServer[] | null, harnesses: HarnessView[] | null): string[] {
    const names: string[] = [];
    for (const { manifest, status } of connectors ?? []) {
        // The model, hearing and voice have their own pages: here only the outside services.
        if (manifest.kind === 'mcp' || manifest.setup === 'brain' || manifest.setup === 'voice' || manifest.setup === 'mode') continue;
        if (status.state === 'ready' || status.state === 'configured' || status.state === 'error') names.push(manifest.title);
    }
    for (const harness of harnesses ?? []) if (!harness.ready.not) names.push(harness.title);
    for (const server of servers ?? []) if (server.enabled) names.push(server.title);
    return names;
}

export function OverviewPage() {
    const panel = usePanel();
    const t = tr.setMain;
    const p = tr.one.pages;
    const station = panel.health?.placement?.role === 'station';
    const seesStation = can('station.view');
    const seesConnectors = can('connectors.view');
    const helpers = useHelpers();
    const devices = useHomeDevices();
    const self = useThisDevice(devices.view, useOwnHealth() ?? panel.health);
    const home = useHomeStatus();
    const variants = useVariants(seesStation && !station);
    /** undefined — on its way; null — this gateway does not answer it (an older one, no right). */
    const [brain, setBrain] = useState<BrainView | null | undefined>(undefined);
    const [agent, setAgent] = useState<OwnAgentStatus | null | undefined>(undefined);
    const [connectors, setConnectors] = useState<ConnectorView[] | null>(null);
    const [servers, setServers] = useState<McpServer[] | null>(null);
    const [harnesses, setHarnesses] = useState<HarnessView[] | null>(null);
    const [awake, setAwake] = useState<{ managed: boolean; keepAwake?: boolean } | null>(null);
    const [awakeBusy, setAwakeBusy] = useState(false);
    const [awakeError, setAwakeError] = useState<string | null>(null);
    // «Запускать при входе» (stage 10, item 1): the app's own login item, shown only where the app manages it.
    const [login, setLogin] = useState<{ managed: boolean; autostart?: boolean } | null>(null);
    const [loginBusy, setLoginBusy] = useState(false);

    usePoll({
        on: seesStation,
        every: 30_000,
        version: panel.version,
        read: () => api.brain().then(setBrain, () => setBrain((old) => old ?? null)),
    });
    // While the agent's machine is on its way, more often: its share of the download moves.
    const moving = !!agent && ['downloading', 'unpacking', 'starting', 'stopping'].includes(agent.phase);
    usePoll({
        on: seesConnectors,
        every: moving ? 3_000 : 20_000,
        version: panel.version,
        read: (signal) => api.ownAgent(signal).then(setAgent, () => setAgent((old) => old ?? null)),
    });
    usePoll({
        on: seesConnectors,
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            Promise.all([
                api.connectors().then(
                    (answer) => setConnectors(answer.connectors),
                    () => setConnectors([]),
                ),
                api.mcp().then(
                    (answer) => setServers(answer.servers),
                    () => setServers([]),
                ),
                api.harnesses(signal).then(
                    (answer) => setHarnesses(answer.harnesses),
                    () => setHarnesses([]),
                ),
            ]),
    });
    // The switch of the desktop app: shown only where the app keeps the computer awake (`managed`).
    usePoll({ read: () => api.desktopAwake().then(setAwake, () => setAwake({ managed: false })) });
    // An older gateway has no such route (404): the row is not shown.
    usePoll({ read: () => api.desktopAutostart().then(setLogin, () => setLogin({ managed: false })) });

    const giver = (ability: Ability) => helpers.view?.now.find((row) => row.ability === ability);
    // The gateway's «Где сейчас» is read (or will not be: an older gateway): no grey line for ever.
    const helpersRead = !!helpers.view || helpers.older || !!helpers.error;
    const hearingRow = giver('hearing');
    const voiceRow = giver('voice');

    // Hearing and voice: who gives them now; on this computer the parts' own state (getting ready, failed) speaks too.
    const partValue = (row: WhereRow | undefined, part: 'hearing' | 'voice', ids: Array<HomeStatusRow['id']>): ComponentChildren => {
        if (!row) return undefined;
        if (row.by === 'none') return state('danger', t.broken);
        const own = variants.view && row.by === 'here' ? variants.view[part] : null;
        if (own?.state === 'preparing') return state('run', t.preparing(own.progress ?? null));
        if (own?.state === 'failed') return state('danger', t.broken);
        const bad = worst(home.view, ids);
        if (bad) return state(toneOf(bad), bad.state === 'bad' ? t.broken : t.look);
        return state('ok', t.works);
    };
    const partSub = (row: WhereRow | undefined, part: 'hearing' | 'voice', ids: Array<HomeStatusRow['id']>): string => {
        const own = variants.view && row?.by === 'here' ? variants.view[part] : null;
        if (own?.state === 'failed' && own.problem) return own.problem;
        const bad = worst(home.view, ids);
        return bad ? bad.text : giverSub(row, part, station);
    };

    const connected = connectedOf(connectors, servers, harnesses);
    const connectedSub =
        connected.length === 0
            ? t.connectedNone
            : connected.length > 3
              ? t.connectedMore(connected.slice(0, 3).join(', '), connected.length - 3)
              : listOf(connected);

    // The home's devices: how many, what this one does, who is away.
    const list = devices.view?.devices ?? [];
    const away = list.filter((device) => dotOf(device) !== 'ok');
    const name = (id: string) => {
        const device = list.find((entry) => entry.id === id);
        return device && device.id === self?.id ? t.thisComputer : (device?.name ?? '');
    };
    const hub = list.find((device) => device.itself) ?? list.find((device) => device.id === devices.view?.centre);
    const does = (['hearing', 'model', 'voice'] as Ability[])
        .filter((ability) => {
            const row = giver(ability);
            if (row?.by === 'here') return true;
            return row?.by === 'helper' && !!helpers.view?.helpers.find((entry) => entry.id === row.helper)?.builtin;
        })
        .map((ability) => (ability === 'hearing' ? t.hears : ability === 'model' ? t.thinks : t.speaks));
    const devicesBad = worst(home.view, ['stations', 'turbo', 'wifi', 'mode']);
    const devicesSub =
        devicesBad?.state === 'bad'
            ? devicesBad.text
            : list.length === 1 && hub
              ? does.length
                  ? `${name(hub.id)} ${listOf(does)}`
                  : name(hub.id)
              : listOf(list.slice(0, 3).map((device) => name(device.id) || device.name));
    // Someone away: how many; a fault of the home's devices (Wi-Fi drops, a speaker unreachable): the count with its dot.
    const devicesValue = !devices.view
        ? undefined
        : away.length
          ? state(devicesBad?.state === 'bad' ? 'danger' : 'warn', t.offline(away.length))
          : devicesBad
            ? state(toneOf(devicesBad), t.count(list.length))
            : t.count(list.length);

    const go = (page: string, item?: string) => () => panel.go('settings', page, item);
    const toggleAwake = (on: boolean) => {
        setAwakeBusy(true);
        setAwakeError(null);
        void api
            .setDesktopAwake(on)
            .then(setAwake)
            .catch((e) => setAwakeError(problemOf(e)))
            .finally(() => setAwakeBusy(false));
    };
    const toggleLogin = (on: boolean) => {
        setLoginBusy(true);
        setAwakeError(null);
        void api
            .setDesktopAutostart(on)
            .then(setLogin)
            .catch((e) => setAwakeError(problemOf(e)))
            .finally(() => setLoginBusy(false));
    };
    const agentNow = agent ? agentSaid(agent) : null;

    return (
        <SetPage id="overview">
            {home.view && (
                <HomeStatusRows
                    view={home.view}
                    found={home.found}
                    onFixed={home.reread}
                    go={(section, tab) => panel.go(section, tab)}
                    look="kit"
                />
            )}
            <Section title={tr.one.now} group>
                {seesStation && (
                    <Row
                        icon={
                            <Tile>
                                <KMic size={16} />
                            </Tile>
                        }
                        title={t.hearing}
                        sub={hearingRow ? partSub(hearingRow, 'hearing', []) : helpersRead ? '' : waiting}
                        value={partValue(hearingRow, 'hearing', [])}
                        onClick={go('voice', 'hearing')}
                    />
                )}
                {seesStation && (
                    <Row
                        icon={
                            <Tile>
                                <KModel size={16} />
                            </Tile>
                        }
                        title={p.model.title}
                        sub={brain ? modelSub(brain) : brain === null ? '' : waiting}
                        value={brain ? modelValue(brain, home.view) : undefined}
                        onClick={go('model')}
                    />
                )}
                {seesStation && (
                    <Row
                        icon={
                            <Tile>
                                <KWave size={16} />
                            </Tile>
                        }
                        title={t.voice}
                        sub={voiceRow ? partSub(voiceRow, 'voice', ['voice', 'characterVoice']) : helpersRead ? '' : waiting}
                        value={partValue(voiceRow, 'voice', ['voice', 'characterVoice'])}
                        onClick={go('voice')}
                    />
                )}
                {seesConnectors && (
                    <Row
                        icon={
                            <Tile>
                                <KAgent size={16} />
                            </Tile>
                        }
                        title={p.agent.title}
                        sub={agentNow?.sub ?? (agent === null ? '' : waiting)}
                        value={agentNow?.value}
                        onClick={go('agent')}
                    />
                )}
                {seesConnectors && (
                    <Row
                        icon={
                            <Tile>
                                <KPlug size={16} />
                            </Tile>
                        }
                        title={p.connections.title}
                        sub={connectors ? connectedSub : waiting}
                        value={connectors ? (connected.length ? t.connectedCount(connected.length) : t.connectedZero) : undefined}
                        onClick={go('connections')}
                    />
                )}
                <Row
                    icon={
                        <Tile>
                            <KDevices size={16} />
                        </Tile>
                    }
                    title={p.devices.title}
                    sub={devices.view ? devicesSub : devices.older || devices.error ? '' : waiting}
                    value={devicesValue}
                    onClick={go('devices')}
                />
            </Section>
            {(awake?.managed || login?.managed) && (
                <Section title={tr.one.thisComputer} group>
                    {login?.managed && (
                        <Row
                            title={t.launchAtLogin}
                            sub={t.launchAtLoginSub}
                            end={
                                <Toggle
                                    checked={login.autostart === true}
                                    label={t.launchAtLogin}
                                    busy={loginBusy}
                                    disabled={!can('settings.edit')}
                                    onChange={toggleLogin}
                                />
                            }
                        />
                    )}
                    {awake?.managed && (
                        <Row
                            title={t.keepAwake}
                            sub={t.keepAwakeSub}
                            end={
                                <Toggle
                                    checked={awake.keepAwake !== false}
                                    label={t.keepAwake}
                                    busy={awakeBusy}
                                    disabled={!can('settings.edit')}
                                    onChange={toggleAwake}
                                />
                            }
                        />
                    )}
                </Section>
            )}
            {awakeError && <Note tone="danger">{awakeError}</Note>}
        </SetPage>
    );
}
