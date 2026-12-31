// «Кто что делает для всех устройств» of «Дом» (docs/plans/hub-and-devices.md, rule 4; board `AHome`): four small cards,
// hearing, thinking, the voice and the agent's works, each with who does it now. With what it does is in the card's hint
// (the owner, 31.12: the big cards took too much room). A part that does not work says so in place of its second line. A
// press opens the page where it is chosen. Under them, while «Живой разговор» is on, who hears and answers in a call. The
// rows beside the scheme of the home (home-scheme.tsx) say the same by the same reading
// (`useWorksNow`). And the rows of what is connected and what leaves the home, under the devices.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import {
    api,
    can,
    type BrainView,
    type ConnectorView,
    type HarnessView,
    type HomeStatusRow,
    type HomeStatusView,
    type McpServer,
    type WhereRow,
} from '../api';
import { ABILITY_ICONS, byHub, giverNow, useHelpers } from '../helpers';
import { centreOf, deviceTitle, useHome } from '../home-devices';
import { formatList, tr } from '../i18n';
import { lower } from '../i18n/format';
import { KCall, KCloud, KComputer, KGlobe, KPlug, KSpeaker } from '../kit/icons';
import { Row, Section, State, Tile, type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { openCube } from '../shell/cube';
import { useVoiceAttention } from '../voice/pending-voice';
import { ownAgentLine, useOwnAgent } from './agent-connect';
import { ProviderIcon } from './brain';
import { DeviceIcon } from './device-parts';
import { HomeStatusRows, useHomeStatus } from './home-status';
import { inLiveCall, type LiveTalk, useLiveTalk } from './live-talk';
import { shareOf, useVariants } from './variants';
import '../kit/areas/home-place.css';

/** Who does a part: a small picture and a name. */
export interface Doer {
    mark?: ComponentChildren;
    name: string;
}

/** A shared work as people see it: who does it now and with what, or what is wrong with it. */
export interface WorkNow {
    work: 'hearing' | 'model' | 'voice' | 'works';
    title: string;
    doer: Doer;
    sub?: string;
    /** `sub` is a name (of a model): it keeps its letters inside a sentence. */
    named?: boolean;
    trouble?: ComponentChildren;
    /** The page of the settings where it is chosen. */
    page: string;
}

export interface WorksNow {
    rows: WorkNow[];
    /** undefined — on its way; null — this gateway does not answer it (an older one, no right). */
    brain: BrainView | null | undefined;
    status: ReturnType<typeof useHomeStatus>;
    /** The home's «Живой разговор». */
    talk: LiveTalk;
}

const state = (tone: Tone, words: string): ComponentChildren => <State tone={tone}>{words}</State>;

/** The worst of the home's status rows that speak of one thing: bad, then warn; all green — null. */
function worst(view: HomeStatusView | null, ids: Array<HomeStatusRow['id']>): HomeStatusRow | null {
    const rows = (view?.rows ?? []).filter((row) => ids.includes(row.id) && row.state !== 'ok');
    return rows.find((row) => row.state === 'bad') ?? rows[0] ?? null;
}

const toneOf = (row: HomeStatusRow): Tone => (row.state === 'bad' ? 'danger' : 'warn');

/** What is wrong with the model: not chosen, out of its limit, its last check failed, the home says it does not answer. */
function modelTrouble(view: BrainView, status: HomeStatusView | null): ComponentChildren {
    const t = tr.setMain;
    const bad = worst(status, ['brain']);
    if (bad?.state === 'bad') return state('danger', t.broken);
    const { choice, providers, env } = view;
    if (!choice.fast && !env.usable) return state('warn', t.notChosen);
    const used = providers.filter((provider) => [choice.fast, choice.smart].some((pick) => pick?.provider === provider.id));
    if (used.some((provider) => provider.check && !provider.check.ok)) return state('danger', t.broken);
    if (used.some((provider) => provider.limit || provider.account?.problem === 'limit')) return state('warn', t.limit);
    return bad ? state('warn', t.notChosen) : undefined;
}

/** The services the model comes from, by name and mark, and the models themselves. */
function modelsOf(view: BrainView): { doer: Doer; models: string; named: boolean } {
    const t = tr.setMain;
    const { choice, providers, env } = view;
    if (!choice.fast) return { doer: { name: env.usable ? env.title : t.nobody }, models: env.usable ? env.models.fast : '', named: true };
    const fast = choice.fast;
    const smart = choice.smart ?? fast;
    const used = [fast, smart].map((pick) => providers.find((entry) => entry.id === pick.provider)).filter((entry, at, all): entry is NonNullable<typeof entry> => !!entry && all.indexOf(entry) === at);
    // A model of a service of many is named with its maker («openai/gpt-5-mini»): the line takes the name alone.
    const short = (model: string) => model.split('/').pop() ?? model;
    return {
        doer: {
            mark: used.length > 0 && (
                <span class="k-who-marks">
                    {used.map((entry) => (
                        <ProviderIcon key={entry.id} brand={entry.brand} title={entry.title} />
                    ))}
                </span>
            ),
            name: formatList(used.map((entry) => entry.title)) || fast.provider,
        },
        models: choice.autoFast && choice.autoSmart ? t.modelAutoShort : fast.model === smart.model ? short(fast.model) : t.modelPair(short(fast.model), short(smart.model)),
        named: !(choice.autoFast && choice.autoSmart) && fast.model === smart.model,
    };
}

/** Who does the shared works now: one reading for the cards and for the scheme. */
export function useWorksNow(): WorksNow {
    const panel = usePanel();
    const t = tr.setMain;
    const p = tr.device.page;
    const station = panel.health?.placement?.role === 'station';
    const sees = can('station.view');
    const { view } = useHelpers();
    const { view: devices, mine } = useHome();
    const home = useHomeStatus();
    const variants = useVariants(sees && !station);
    const agent = useOwnAgent();
    const talk = useLiveTalk();
    const asks = useVoiceAttention();
    const [brain, setBrain] = useState<BrainView | null | undefined>(undefined);
    usePoll({
        on: sees,
        every: 30_000,
        version: panel.version,
        read: () => api.brain().then(setBrain, () => setBrain((old) => old ?? null)),
    });
    const centre = centreOf(devices);
    /** Who gives hearing or the voice, or does the works. */
    const doerOf = (row: WhereRow | undefined): Doer => {
        if (!row) return { name: '' };
        if (byHub(row, view)) return centre ? { mark: <DeviceIcon device={centre} mine={mine?.id === centre.id} size={16} />, name: deviceTitle(centre) } : { mark: <KComputer size={16} />, name: tr.one.thisComputer };
        if (row.by === 'helper') return { mark: <KComputer size={16} />, name: row.name ?? '' };
        if (row.by === 'cloud') return { mark: <KCloud size={16} />, name: row.name || tr.hub.cloud };
        return row.by === 'yandex' ? { mark: <KSpeaker size={16} />, name: tr.setMain.whereYandex } : { name: t.nobody };
    };
    /** With what it does: the hub's own model or voice, or what a helper says of itself. */
    const withWhat = (row: WhereRow | undefined, part: 'hearing' | 'voice'): string | undefined => {
        const now = variants.view?.[part];
        const title = row?.by === 'cloud' ? undefined : byHub(row, view) ? (now?.side === 'here' ? now.title : undefined) : view?.helpers.find((entry) => entry.id === row?.helper)?.abilities.find((entry) => entry.id === part)?.details?.title;
        if (row?.by === 'cloud') return tr.hub.cloud;
        if (!title) return undefined;
        // A recognition server of one's own is named as it is: which model it runs is not known here.
        if (part === 'hearing' && byHub(row, view) && !variants.view?.hearings.some((entry) => entry.title === title)) return title;
        return part === 'hearing' ? p.modelOf(title) : p.voiceOf(title);
    };
    /** What is wrong with hearing or the voice now; nothing — it works. */
    const trouble = (row: WhereRow | undefined, part: 'hearing' | 'voice', ids: Array<HomeStatusRow['id']>): ComponentChildren => {
        if (!row) return undefined;
        // A voice that did not come, or lacks the memory, waits for the owner's word.
        if (part === 'voice' && asks) return state('warn', t.look);
        const own = byHub(row, view) || row.by === 'none' ? variants.view?.[part] : null;
        // While the hub's own model or voice gets ready nobody may give the part: no fault.
        if (own?.state === 'preparing') return state('run', t.preparing(shareOf(own) ?? null));
        if (row.by === 'none') return state('danger', t.broken);
        // The hub still gives it: what was chosen after that did not come.
        if (own?.state === 'failed') return state('warn', t.look);
        const bad = worst(home.view, ids);
        return bad ? state(toneOf(bad), bad.state === 'bad' ? t.broken : t.look) : undefined;
    };
    const hearing = giverNow(view, 'hearing');
    const voice = giverNow(view, 'voice');
    const works = giverNow(view, 'works');
    const models = brain ? modelsOf(brain) : null;
    const status = agent.status;
    // The agent on the hub's own computer says itself how it is; elsewhere it is ready when the device gives it.
    const own = byHub(works, view) || works?.by === 'none' ? status : null;
    const agentWords = own?.supported ? ownAgentLine(own) : works?.by === 'helper' ? tr.hub.agentOn : undefined;
    const rows: WorkNow[] = [];
    if (sees) {
        rows.push({ work: 'hearing', title: p.hearing, doer: doerOf(hearing), sub: withWhat(hearing, 'hearing'), trouble: trouble(hearing, 'hearing', []), page: 'talk' });
        rows.push({ work: 'model', title: tr.hub.thinks, doer: models?.doer ?? { name: brain === null ? t.nobody : '' }, sub: models?.models, named: models?.named, trouble: brain ? modelTrouble(brain, home.view) : undefined, page: 'thinking' });
        rows.push({ work: 'voice', title: p.voice, doer: doerOf(voice), sub: withWhat(voice, 'voice'), trouble: trouble(voice, 'voice', ['voice', 'characterVoice']), page: 'persona' });
    }
    if (works) rows.push({ work: 'works', title: p.works, doer: doerOf(works), sub: agentWords, page: 'agent' });
    return { rows, brain, status: home, talk };
}

/** What is wrong with the home, with the buttons that mend it: first on «Дом». */
export function HomeFaults({ status }: { status: WorksNow['status'] }) {
    const panel = usePanel();
    return status.view && <HomeStatusRows view={status.view} found={status.found} onFixed={status.reread} go={(section, tab) => panel.go(section, tab)} look="kit" />;
}

/** «Кто что делает» as four small cards. `inner`: under the heading of «Устройства и связи». */
export function WhoDoes({ works, inner }: { works: WorksNow; inner?: boolean }) {
    const panel = usePanel();
    const { several } = useHome();
    const inCall = inLiveCall(works.talk);
    if (works.rows.length === 0) return null;
    return (
        <Section title={several ? tr.hub.whoDoesAll : tr.hub.whoDoes} inner={inner}>
            <div class="k-who">
                {works.rows.map(({ page, ...row }) => (
                    <WhoCard key={row.work} {...row} onClick={() => panel.go('settings', page)} />
                ))}
            </div>
            {inCall && (
                <div class="k-group k-who-call">
                    <Row
                        icon={
                            <Tile>
                                <KCall size={16} />
                            </Tile>
                        }
                        title={inCall}
                        sub={tr.cloudSpeech.liveGoes}
                        onClick={() => panel.go('settings', 'talk')}
                    />
                </div>
            )}
        </Section>
    );
}

/** A row's second line whole: who does it and with what. */
export const workLine = ({ doer, sub, named }: Pick<WorkNow, 'doer' | 'sub' | 'named'>): string => [doer.name, sub && (named ? sub : lower(sub))].filter(Boolean).join(', ');

/** The work and who does it. The hint has the whole line, with what it does too. */
function WhoCard({ work, title, doer, sub, named, trouble, onClick }: Omit<WorkNow, 'page'> & { onClick: () => void }) {
    const Icon = ABILITY_ICONS[work];
    const whole = workLine({ doer, sub, named });
    return (
        <button type="button" class="k-who-card" title={whole ? `${title}: ${whole}` : title} onClick={onClick}>
            <span class="k-who-pic">
                <Icon size={18} />
            </span>
            <span class="k-who-main">
                <b>{title}</b>
                <span class="k-who-line">
                    {trouble ?? (
                        <>
                            {doer.mark}
                            {doer.name ? <span>{doer.name}</span> : <span class="k-skel is-thin" style={{ width: '60%' }} />}
                        </>
                    )}
                </span>
            </span>
        </button>
    );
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

/** What is connected: null — on its way, or not this person's to see. */
export interface Connected {
    names: string[] | null;
    connectors: ConnectorView[] | null;
}

export function useConnected(): Connected {
    const panel = usePanel();
    const [connectors, setConnectors] = useState<ConnectorView[] | null>(null);
    const [servers, setServers] = useState<McpServer[] | null>(null);
    const [harnesses, setHarnesses] = useState<HarnessView[] | null>(null);
    usePoll({
        on: can('connectors.view'),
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
    return { names: connectors && connectedOf(connectors, servers, harnesses), connectors };
}

/** What is connected and what leaves the home, under the devices. */
export function HomeRows({ connected: { names } }: { connected: Connected }) {
    const panel = usePanel();
    const { several } = useHome();
    if (!can('connectors.view')) return null;
    const t = tr.setMain;
    return (
        <Section label={tr.hub.home} group>
            <Row
                icon={
                    <Tile>
                        <KPlug size={16} />
                    </Tile>
                }
                title={tr.one.pages.connections.title}
                sub={names ? (names.length === 0 ? t.connectedNone : names.length > 3 ? t.connectedMore(names.slice(0, 3).join(', '), names.length - 3) : formatList(names)) : undefined}
                value={names && names.length > 0 ? String(names.length) : undefined}
                onClick={() => openCube('mine')}
            />
            <Row
                icon={
                    <Tile>
                        <KGlobe size={16} />
                    </Tile>
                }
                title={tr.devices.awayTitle}
                sub={several ? tr.devices.awaySub : tr.setHome.awaySubAlone}
                onClick={() => panel.go('settings', 'privacy', 'away')}
            />
        </Section>
    );
}
