// «Подключения» (docs/plans/one-interface.md, stage 7; board `SetConnections`): services, MCP servers, AI tools and
// agents in one list, joined here from four routes of the gateway (`/api/v1/connectors`, `/api/v1/mcp`,
// `/api/v1/harnesses`, `/api/v1/agent-links`) and the systems of works (one-interface-later.md, item 12). «Подключено ·
// Доступно» choose the half, the search narrows it. Each row opens the thing's window (screens/connectors.tsx,
// screens/mcp.tsx); `#/settings/connections/<id>` opens it by address. The list shows what the gateway returns:
// nothing is added by name here (item 10).

import { useEffect, useState } from 'preact/hooks';

import {
    AgentLinkView,
    ConnectorView,
    HarnessView,
    ListedAgent,
    McpCardIcon,
    McpServer,
    McpView,
    OwnAgentStatus,
    WorkSystemView,
    api,
    can,
    problemOf,
} from '../../api';
import { tr } from '../../i18n';
import { KPlus } from '../../kit/icons';
import { Button, Empty, Note, Row, SearchField, Section, Segments, SkeletonRows, State, Tile, type Tone } from '../../kit/parts';
import { usePoll } from '../../poll';
import { usePanel } from '../../shell/context';
import { openCube } from '../../shell/cube';
import { onComputer } from '../../voice-input';
import { AgentConnectSheet, ownAgentLine, useAgentLinks, useOwnAgent } from '../agent-connect';
import { ConnectionCard } from '../connection-card';
import {
    AgentLinkWindow,
    ConnectionTile,
    ConnectorWindow,
    HarnessWindow,
    SystemWindow,
    WITH_STATION,
    aboutWithoutStation,
    brandOf,
    canLine,
    connectorState,
    harnessLine,
} from '../connectors';
import { AddMcpWindows, McpServerWindow, McpWindowsRow, RegistrySearch, cardFrom, mcpState, serverFrom, serverLine, withFrom } from '../mcp';
import { connectedApart, offWeb } from '../own-agent-model';
import { useHarnesses, useWorkSystems } from '../work-folders';
import { SetPage } from './page';
import '../../kit/areas/set-agent.css';

/** A thing of the list. `key` is what the address names: a connector's id, `mcp:<id>`, `tool:<id>`, `agent:<id>`… */
interface Item {
    key: string;
    title: string;
    sub: string;
    brand?: string;
    /** The colour icon of what it is when it has no brand (scripts/app-icons.mjs): `weather`, `agent`. */
    icon?: string;
    /** The mark a connection card brings when the panel has no mark of its brand. */
    cardIcon?: McpCardIcon;
    /** Where its card comes from when it is not built in: «Подписано DuoWave», the publisher, «свой источник». */
    from?: string;
    connected: boolean;
    /** Where it stands among the available. */
    group: 'services' | 'tools';
    state?: { tone: Tone; word: string };
    /** It has a window: the row opens it, «Подключить» too. */
    opens: boolean;
    /** Not in this build yet. */
    soon?: boolean;
}

interface Sources {
    connectors: ConnectorView[] | null;
    mcp: McpView | null;
    harnesses: HarnessView[] | null;
    links: AgentLinkView[] | null;
    own: OwnAgentStatus | null;
    systems: WorkSystemView[] | null;
}

/**
 * The four routes as one list. The model, hearing and the voice live on their pages; DuoWave's own abilities that the
 * gateway lists as connectors (memory, the screen, the works) are not services and stay out. A system of works that is
 * a connected agent is that agent's row, once.
 */
function join({ connectors, mcp, harnesses, links, own, systems }: Sources): Item[] {
    const items: Item[] = [];
    const mayManage = can('connectors.manage');
    for (const view of connectors ?? []) {
        const { manifest, status } = view;
        if (manifest.kind === 'mcp' || manifest.setup === 'brain' || manifest.setup === 'voice') continue;
        if (onComputer() && WITH_STATION.has(manifest.id)) continue;
        if (!manifest.setup && !manifest.cloud) continue;
        const about = aboutWithoutStation(manifest.id) ?? manifest.description;
        const connected = status.state !== 'unset' && status.state !== 'soon';
        items.push({
            key: manifest.id,
            title: manifest.title,
            sub: connected ? (status.detail ?? about) : about,
            brand: brandOf(manifest.id),
            icon: manifest.id,
            connected,
            group: 'services',
            state: connected ? connectorState(status.state) : undefined,
            opens: manifest.setup === 'panel' && mayManage,
            soon: status.state === 'soon',
        });
    }
    const builtIn = (links ?? []).find((link) => link.own || link.id === own?.link);
    if (builtIn)
        items.push({
            key: `agent:${builtIn.id}`,
            title: tr.agentConnect.own.name,
            sub: own ? ownAgentLine(own) : builtIn.address,
            icon: 'agent',
            connected: true,
            group: 'tools',
            state: own?.phase === 'failed' ? { tone: 'danger', word: tr.agentConnect.own.pillFailed } : undefined,
            opens: true,
        });
    for (const link of connectedApart(links ?? [], own).filter((link) => link !== builtIn))
        items.push({ key: `agent:${link.id}`, title: link.title, sub: link.address, icon: 'agent', connected: true, group: 'tools', opens: true });
    for (const harness of harnesses ?? []) {
        const ready = !harness.ready.not;
        items.push({
            key: `tool:${harness.id}`,
            title: harness.title,
            sub: harnessLine(harness),
            brand: brandOf(harness.id),
            icon: 'agent',
            connected: ready,
            group: 'tools',
            state: ready ? { tone: 'ok', word: tr.connectors.toolReady } : undefined,
            opens: true,
        });
    }
    const agentSystems = new Set((links ?? []).map((link) => link.system));
    for (const system of systems ?? []) {
        if (agentSystems.has(system.id)) continue;
        const ready = system.ready.ready;
        items.push({
            key: `system:${system.id}`,
            title: system.title,
            sub: ready ? canLine(system) : (system.ready.why ?? canLine(system)),
            icon: 'agent',
            connected: ready,
            group: 'tools',
            state: ready ? { tone: 'ok', word: tr.connectors.systemReady } : undefined,
            opens: true,
        });
    }
    // A server keeps its card's id (docs/plans/connections.md, §1): `server.preset === card.id`, the rows of the old
    // presets too. The card gives a server its mark and where it comes from, and a card already added is not offered.
    const cards = mcp?.presets ?? [];
    for (const server of mcp?.servers ?? []) {
        const card = server.card ?? (server.preset ? cards.find((entry) => entry.id === server.preset) : undefined);
        items.push({
            key: `mcp:${server.id}`,
            title: server.title,
            sub: serverLine(server),
            brand: server.brand ?? undefined,
            cardIcon: card?.icon,
            from: serverFrom(server, card),
            connected: true,
            group: 'services',
            state: mcpState(server.state),
            opens: true,
        });
    }
    const added = new Set((mcp?.servers ?? []).map((server) => server.preset));
    for (const card of [...cards].sort((a, b) => a.order - b.order)) {
        if (added.has(card.id)) continue;
        // Its description tells it from a service of the same name (Home Assistant); why it is not ready, its window says.
        items.push({
            key: `preset:${card.id}`,
            title: card.title,
            sub: card.description,
            brand: card.brand,
            cardIcon: card.icon,
            from: cardFrom(card),
            connected: false,
            group: 'services',
            opens: mayManage,
        });
    }
    // An MCP server named as a service of the list (Home Assistant) says how it connects: «Home Assistant через MCP»
    // (the owner, 01.12).
    const services = new Set(items.filter((item) => !item.key.startsWith('mcp:') && !item.key.startsWith('preset:')).map((item) => item.title));
    for (const item of items) if ((item.key.startsWith('mcp:') || item.key.startsWith('preset:')) && services.has(item.title)) item.title = tr.connectors.viaMcp(item.title);
    return items;
}

/** The cube's item that names a connection (`#/cube/mine/connection:<key>`). */
export const LINKED = 'connection:';

/** A connected MCP server opens its card first; anything else its window. */
const cardOr = (key: string): string => (key.startsWith('mcp:') ? `card:${key}` : key);

/** Words for the search: lower case, «ё» as «е». */
const plain = (text: string): string => text.toLocaleLowerCase().replace(/ё/g, 'е');

/**
 * The list of «Подключения» with its windows: the former «Приложения» of a Turbo's panel, and (`mine`) the group
 * «Подключения» of «Мои» (docs/plans/simpler-hub.md, decision 10): only what is connected, and «Добавить подключение»
 * to the catalog's shelf. A connected MCP server opens its card (screens/connection-card.tsx), the card «Подробнее» its
 * window. `#/cube/mine/connection:<key>` opens one by address.
 */
export function ConnectionsList({ mine = false, agents: onlyAgents = false }: { mine?: boolean; agents?: boolean } = {}) {
    const t = tr.setAgent;
    const panel = usePanel();
    const mayManage = can('connectors.manage');
    const admin = can('settings.edit');
    const [connectors, setConnectors] = useState<ConnectorView[] | null>(null);
    const [connectorsError, setConnectorsError] = useState<string | null>(null);
    const [mcp, setMcp] = useState<McpView | null>(null);
    const [mcpError, setMcpError] = useState<string | null>(null);
    const tools = useHarnesses(admin);
    const agents = useAgentLinks();
    const own = useOwnAgent();
    const systems = useWorkSystems(admin);
    const [segment, setSegment] = useState<'on' | 'off' | null>(null);
    // «Кто берёт задачи»: which of them has a computer of its own, and so the web (finding 22).
    const [takers, setTakers] = useState<ListedAgent[] | null>(null);
    const takersKnown = (agents.links ?? []).map((link) => `${link.id}:${link.takes ? 1 : 0}`).join(',');
    useEffect(() => {
        const abort = new AbortController();
        api.takers(abort.signal)
            .then((read) => !abort.signal.aborted && setTakers(read.agents))
            .catch(() => !abort.signal.aborted && setTakers(null));
        return () => abort.abort();
    }, [takersKnown]);
    const [query, setQuery] = useState('');
    const [open, setOpen] = useState<string | null>(null);
    // A server just added: its window opens before the list is read again.
    const [added, setAdded] = useState<McpServer | null>(null);

    const rereadConnectors = usePoll({
        version: panel.version,
        every: 15_000,
        read: (signal) =>
            api.connectors().then(
                (answer) => {
                    if (signal.aborted) return;
                    setConnectors(answer.connectors);
                    setConnectorsError(null);
                },
                (e) => !signal.aborted && setConnectorsError(problemOf(e)),
            ),
    });
    // Servers connect and sign in on their own: read often while the page is open.
    const rereadMcp = usePoll({
        version: panel.version,
        every: 5000,
        read: (signal) =>
            api.mcp().then(
                (answer) => {
                    if (signal.aborted) return;
                    setMcp(answer);
                    setMcpError(null);
                },
                (e) => !signal.aborted && setMcpError(problemOf(e)),
            ),
    });

    // A link (`#/settings/connections/telegram`, a card of the desk) opens its window at once.
    useEffect(() => {
        const asked = panel.openConnector;
        // «Агенты» of «Дом» stand beside the cube's «Подключения»: the cube's list answers a link.
        if (!asked || onlyAgents) return;
        if (mayManage || asked.startsWith('mcp:')) setOpen(cardOr(asked));
        panel.connectorOpened();
    }, [panel.openConnector]);
    // In «Мои» the cube's address names it: `#/cube/mine/connection:<key>` (shell/links.ts leads the old one here).
    const linkedItem = mine && !onlyAgents && panel.link.section === 'cube' && panel.link.item?.startsWith(LINKED) ? panel.link.item.slice(LINKED.length) : null;
    useEffect(() => {
        if (linkedItem && (mayManage || linkedItem.startsWith('mcp:'))) setOpen(cardOr(linkedItem));
    }, [linkedItem]);

    const items = join({ connectors, mcp, harnesses: tools.harnesses, links: agents.links, own: own.status, systems: systems.systems });
    // Both main routes answered: the half shown first is chosen once, and it does not jump while the rest comes.
    const loaded = (connectors !== null || connectorsError !== null) && (mcp !== null || mcpError !== null);
    const connectedCount = items.filter((item) => item.connected).length;
    useEffect(() => {
        if (loaded && segment === null) setSegment(connectedCount > 0 ? 'on' : 'off');
    }, [loaded]);
    const shown = segment ?? 'on';
    const words = plain(query.trim());
    const matches = (item: Item) => !words || plain(`${item.title} ${item.sub}`).includes(words);
    const onSide = (side: 'on' | 'off') => items.filter((item) => item.connected === (side === 'on') && matches(item));
    const visible = onSide(shown);
    const other = shown === 'on' ? 'off' : 'on';
    const elsewhere = words ? onSide(other).length : 0;
    // The own agent and «Свой сервер» are ways to add: they stand among the available, and the search finds them too.
    const ownAgentRow = mayManage && can('users.manage') && (!words || plain(`${t.ownAgent} ${t.ownAgentSub}`).includes(words));
    const addMcpRow = mayManage && mcp !== null && (!words || plain(`${t.addMcp} ${t.addMcpSub}`).includes(words));
    const reread = () => {
        rereadConnectors();
        rereadMcp();
        agents.reread();
        tools.reread();
    };
    /** A server's window changed it: its new state at once, or the list again (removed). */
    const serverChanged = (fresh?: McpServer) => {
        if (!fresh) return rereadMcp();
        setAdded((was) => (was?.id === fresh.id ? fresh : was));
        setMcp((view) => view && { ...view, servers: view.servers.map((server) => (server.id === fresh.id ? fresh : server)) });
    };
    const onAdded = (server?: McpServer) => {
        setAdded(server ?? null);
        rereadMcp();
        rereadConnectors();
        setOpen(server ? `mcp:${server.id}` : null);
    };

    // The first «Подключить» on the page is the dark one (board `SetConnections`).
    let firstConnect = true;
    const row = (item: Item) => {
        const tile = <ConnectionTile brand={item.brand} icon={item.icon} cardIcon={item.cardIcon} title={item.title} />;
        if (item.connected)
            return (
                <Row
                    key={item.key}
                    icon={tile}
                    title={item.title}
                    sub={withFrom(item.sub, item.from)}
                    value={item.state && <State tone={item.state.tone}>{item.state.word}</State>}
                    onClick={item.opens ? () => setOpen(cardOr(item.key)) : undefined}
                />
            );
        const dark = item.opens && !item.soon && firstConnect;
        if (dark) firstConnect = false;
        return (
            <Row
                key={item.key}
                icon={tile}
                title={item.title}
                sub={withFrom(item.sub, item.from)}
                value={item.soon ? tr.connectors.stateSoon : undefined}
                end={
                    item.opens && !item.soon ? (
                        <Button kind={dark ? 'dark' : 'plain'} aria-label={t.connectThe(item.title)} onClick={() => setOpen(item.key)}>
                            {t.connect}
                        </Button>
                    ) : undefined
                }
            />
        );
    };

    const services = visible.filter((item) => item.group === 'services');
    const aiTools = visible.filter((item) => item.group === 'tools');
    const nothing = loaded && (shown === 'on' ? visible.length === 0 : visible.length === 0 && !ownAgentRow && !addMcpRow);
    // No web search connected: the agents with no way to the web answer from memory (finding 21 of the hand check of
    // 09.12). They are named by what each can reach: one on its own computer reads the web itself and is not named,
    // and with every agent able to, there is no hint (the hand check of 11.12, finding 22). A small hint with the
    // cards the gateway offers that search the web (their `webSearch`), in the cards' order; a tap opens one.
    const memoryOnly = mcp !== null && takers !== null ? offWeb(takers, mcp.servers.some((server) => server.search)) : [];
    const searches = mayManage && mcp !== null && !words && memoryOnly.length > 0 ? mcp.presets.filter((card) => card.webSearch) : [];

    const windows = (
        <Windows
            open={open}
            onOpen={setOpen}
            items={items}
            connectors={connectors}
            mcp={mcp}
            added={added}
            onAdded={onAdded}
            onServer={serverChanged}
            harnesses={tools.harnesses}
            links={agents.links}
            systems={systems}
            onChanged={reread}
            onHarness={tools.set}
        />
    );
    if (onlyAgents) {
        // «Агенты» of «Дом» (docs/plans/simpler-hub.md, stage 4): the agents and AI tools at work, adding one, and «Агент».
        const tools = items.filter((item) => item.connected && item.group === 'tools');
        return (
            // «Агент» first, the connected ones, and adding one last, as a row like the others (owner 19.12: a link in the head
            // was easy to miss, and «Подключить» says it is for an agent already at work, Hermes or OpenClaw).
            <Section title={tr.hub.agents} group>
                {can('settings.edit') && <Row title={tr.one.pages.agent.title} sub={tr.hub.agentsPage} onClick={() => panel.go('settings', 'agent')} />}
                {!loaded ? <SkeletonRows rows={1} icon label={t.reading} /> : tools.map(row)}
                {mayManage && (
                    <Row
                        icon={
                            <Tile>
                                <KPlus size={16} />
                            </Tile>
                        }
                        title={tr.hub.agentsAdd}
                        sub={tr.hub.agentsAddSub}
                        chevron={false}
                        onClick={() => setOpen('connect-agent')}
                    />
                )}
                {windows}
            </Section>
        );
    }
    if (mine) {
        const connected = items.filter((item) => item.connected);
        return (
            <Section title={tr.hub.mineConnections} group>
                {!loaded ? (
                    <SkeletonRows rows={2} icon label={t.reading} />
                ) : connected.length === 0 ? (
                    <Row title={tr.hub.connectionsNone} />
                ) : (
                    connected.map(row)
                )}
                {mayManage && (
                    <Row
                        icon={
                            <Tile>
                                <KPlus size={16} />
                            </Tile>
                        }
                        title={tr.hub.connectionsAdd}
                        sub={tr.hub.connectionsAddSub}
                        onClick={() => openCube('catalog', undefined, { shelf: 'connections' })}
                    />
                )}
                {connectorsError && <Note tone="danger">{connectorsError}</Note>}
                {mcpError && <Note tone="danger">{mcpError}</Note>}
                {windows}
            </Section>
        );
    }

    return (
        <>
            {mcp && mcp.toolsOn > mcp.toolsLimit && <Note tone="warn">{t.toolsOverLimit(mcp.toolsOn, mcp.toolsLimit)}</Note>}
            <div class="k-set-agent-bar">
                <SearchField value={query} onInput={setQuery} placeholder={t.find} />
                <Segments
                    role="group"
                    size="sm"
                    label={t.show}
                    value={shown}
                    onChange={setSegment}
                    items={[
                        { id: 'on', label: t.connected },
                        { id: 'off', label: t.available },
                    ]}
                />
            </div>
            {connectorsError && <Note tone="danger">{connectorsError}</Note>}
            {mcpError && <Note tone="danger">{mcpError}</Note>}
            {searches.length > 0 && (
                <Note>
                    <div class="k-set-agent-hint">
                        <p>{t.noWebSearch(memoryOnly)}</p>
                        <div class="k-set-agent-hint-actions">
                            {searches.map((preset, at) => (
                                <Button key={preset.id} kind={at === 0 ? 'dark' : 'plain'} onClick={() => setOpen(`preset:${preset.id}`)}>
                                    {preset.title}
                                </Button>
                            ))}
                        </div>
                    </div>
                </Note>
            )}
            {!loaded ? (
                <SkeletonRows rows={3} icon label={t.reading} />
            ) : shown === 'on' ? (
                <>
                    {visible.length > 0 && (
                        <Section title={t.connected} group>
                            {visible.map(row)}
                        </Section>
                    )}
                    {/* The windows of the servers' tools: one switch for all servers, once there is a server. */}
                    {mcp && mcp.servers.length > 0 && (!words || plain(`${tr.mcp.windowsTitle} ${tr.mcp.windowsSub}`).includes(words)) && (
                        <Section label={tr.mcp.windowsTitle} group>
                            <McpWindowsRow
                                on={mcp.windows}
                                onChanged={(on) => {
                                    setMcp((view) => view && { ...view, windows: on });
                                    rereadMcp();
                                }}
                            />
                        </Section>
                    )}
                </>
            ) : (
                <>
                    {services.length > 0 && (
                        <Section title={t.services} group>
                            {services.map(row)}
                        </Section>
                    )}
                    {(aiTools.length > 0 || ownAgentRow) && (
                        <Section title={t.tools} group>
                            {aiTools.map(row)}
                            {ownAgentRow && (
                                <Row
                                    icon={<ConnectionTile title="Hermes" />}
                                    title={t.ownAgent}
                                    sub={t.ownAgentSub}
                                    onClick={() => panel.go('settings', 'agent')}
                                />
                            )}
                        </Section>
                    )}
                    {addMcpRow && (
                        <Section title={t.ownServer} group>
                            <Row
                                icon={
                                    <Tile>
                                        <KPlus size={16} />
                                    </Tile>
                                }
                                title={t.addMcp}
                                sub={t.addMcpSub}
                                chevron={false}
                                onClick={() => setOpen('add-mcp')}
                            />
                        </Section>
                    )}
                    {/* «Найти ещё» (docs/plans/connections.md, §3): under the cards, the open registry, only when asked. */}
                    {mayManage && mcp !== null && (
                        <RegistrySearch cards={mcp.presets} servers={mcp.servers} onCard={(id) => setOpen(`preset:${id}`)} onAdded={onAdded} />
                    )}
                </>
            )}
            {nothing &&
                (words ? (
                    <Empty
                        title={t.nothingFound}
                        action={
                            elsewhere > 0 ? (
                                <Button onClick={() => setSegment(other)}>{other === 'on' ? t.foundConnected(elsewhere) : t.foundAvailable(elsewhere)}</Button>
                            ) : undefined
                        }
                    />
                ) : shown === 'on' ? (
                    <Empty title={t.noneConnected} text={t.noneConnectedText} action={<Button onClick={() => setSegment('off')}>{t.showAvailable}</Button>} />
                ) : (
                    <Empty title={t.noneAvailable} />
                ))}
            {windows}
        </>
    );
}

/** The window that is open now, by its key. Things not read yet wait; a thing that is gone closes its window. */
function Windows({
    open,
    onOpen,
    items,
    connectors,
    mcp,
    added,
    onAdded,
    onServer,
    harnesses,
    links,
    systems,
    onChanged,
    onHarness,
}: {
    open: string | null;
    onOpen: (key: string | null) => void;
    items: Item[];
    connectors: ConnectorView[] | null;
    mcp: McpView | null;
    added: McpServer | null;
    onAdded: (server?: McpServer) => void;
    onServer: (fresh?: McpServer) => void;
    harnesses: HarnessView[] | null;
    links: AgentLinkView[] | null;
    systems: ReturnType<typeof useWorkSystems>;
    onChanged: () => void;
    onHarness: (fresh: HarnessView) => void;
}) {
    const panel = usePanel();
    const close = () => onOpen(null);
    // `add-mcp` and `connect-agent` add a thing; `<kind>:<id>` is a thing of a kind; a plain id is a connector's;
    // `card:mcp:<id>` is a server's card (screens/connection-card.tsx), its «Подробнее» the window.
    const card = !!open?.startsWith('card:mcp:');
    const [kind, id] = !open
        ? [null, '']
        : card
          ? ['mcp', open.slice('card:mcp:'.length)]
          : open === 'add-mcp' || open === 'connect-agent'
          ? [open, '']
          : open.includes(':')
            ? [open.slice(0, open.indexOf(':')), open.slice(open.indexOf(':') + 1)]
            : ['connector', open];
    const server = kind === 'mcp' ? (mcp?.servers.find((entry) => entry.id === id) ?? (added?.id === id ? added : undefined)) : undefined;
    const preset = kind === 'preset' ? mcp?.presets.find((entry) => entry.id === id) : undefined;
    const harness = kind === 'tool' ? harnesses?.find((entry) => entry.id === id) : undefined;
    const link = kind === 'agent' ? links?.find((entry) => entry.id === id) : undefined;
    const system = kind === 'system' ? systems.systems?.find((entry) => entry.id === id) : undefined;
    // Read, and the thing is not there (removed, or a wrong address): no window.
    const gone =
        (kind === 'mcp' && mcp !== null && !server) ||
        (kind === 'preset' && mcp !== null && !preset) ||
        (kind === 'tool' && harnesses !== null && !harness) ||
        (kind === 'agent' && links !== null && !link) ||
        (kind === 'system' && systems.systems !== null && !system) ||
        (kind === 'connector' && connectors !== null && !connectors.some((view) => view.manifest.id === id));
    useEffect(() => {
        if (gone) onOpen(null);
    }, [gone]);
    if (!open || gone) return null;
    if (card && server)
        return (
            <ConnectionCard
                server={server}
                card={server.card ?? (server.preset ? mcp?.presets.find((entry) => entry.id === server.preset) : undefined)}
                onMore={() => onOpen(`mcp:${server.id}`)}
                onClose={close}
                onChanged={onServer}
            />
        );
    if (open === 'connect-agent') return <AgentConnectSheet onClose={close} onConnected={onChanged} />;
    if (open === 'add-mcp') return mcp ? <AddMcpWindows presets={mcp.presets} callback={mcp.callback} onClose={close} onAdded={onAdded} /> : null;
    if (kind === 'connector') {
        const item = items.find((entry) => entry.key === id);
        const view = connectors?.find((entry) => entry.manifest.id === id);
        return <ConnectorWindow id={id} title={item?.title} brand={item?.brand} cloud={view?.manifest.cloud} onClose={close} onChanged={onChanged} />;
    }
    if (server)
        return (
            <McpServerWindow
                server={server}
                card={server.card ?? (server.preset ? mcp?.presets.find((entry) => entry.id === server.preset) : undefined)}
                callback={mcp?.callback ?? ''}
                onClose={close}
                onChanged={onServer}
            />
        );
    if (preset) return <AddMcpWindows presets={mcp?.presets ?? []} callback={mcp?.callback ?? ''} start={preset} onClose={close} onAdded={onAdded} />;
    if (harness)
        return (
            <HarnessWindow
                harness={harness}
                onClose={close}
                onChanged={(fresh) => {
                    onHarness(fresh);
                    onChanged();
                }}
            />
        );
    if (link)
        return (
            <AgentLinkWindow
                link={link}
                system={systems.systems?.find((entry) => entry.id === link.system)}
                setup={systems.setup}
                onAssigned={systems.setSetup}
                onOpenPage={link.own ? () => panel.go('settings', 'agent') : undefined}
                onClose={close}
                onChanged={onChanged}
            />
        );
    if (system) return <SystemWindow system={system} setup={systems.setup} onAssigned={systems.setSetup} onClose={close} />;
    return null;
}

export function ConnectionsPage() {
    return (
        <SetPage id="connections">
            <ConnectionsList />
        </SetPage>
    );
}
