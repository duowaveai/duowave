// The catalog's shelves (docs/plans/connections.md, §6; the approved scheme docs/plans/connections/magicplace-scheme.html):
// Обзор, Приложения, Подключения, Наборы, Персонажи, Темы, Языки, one row of tabs under the search. Apps, characters
// and themes are the catalog's parts as before (section.tsx); this file holds what is new: the tabs, «Подключения» from
// the hub's cards (`GET /api/v1/mcp` presets: connection entries are no longer in the catalog's list), «Наборы» and a
// set's page (screen 3), «Языки». Three buttons by what happens (decision 11): «Установить» puts files on a device,
// «Подключить» a service, «Добавить» a set; then «Установлено ✓», «Подключено ✓», «Добавлено ✓».

import { useEffect, useState } from 'preact/hooks';

import { CatalogEntry, CatalogSkillText as SkillText, McpCardCategory, McpPreset, McpServer, McpView, SpeechLanguage, api, can } from '../api';
import { formatList, tr } from '../i18n';
import { KCheck, KDown, KPlus } from '../kit/icons';
import { Button, Chip, ChipButton, IconButton, Row, Segments, SkeletonRows, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { Sheet, WinSection } from '../ui/sheet';
import { AppTile } from '../screens/apps-list';
import { AuthorSection, NoteLine, PackageActions, canManage, isBlocked, isInstalled } from '../screens/catalog';
import { ConnectionTile } from '../screens/connectors';
import { AddMcpWindows, RegistrySearch, cardFrom } from '../screens/mcp';
import { GreenLine, ImportWindow, skillName } from '../screens/set/agent-sets';
import { ownName } from '../screens/settings';
import '../kit/areas/apps.css';
import '../kit/areas/set-agent.css';

export type Shelf = 'overview' | 'apps' | 'connections' | 'sets' | 'characters' | 'themes' | 'languages';

const SHELVES: Shelf[] = ['overview', 'apps', 'connections', 'sets', 'characters', 'themes', 'languages'];

/** The order of the cards' categories, as the hub names them (mcp_cards.rs, `CATEGORIES`). */
const CATEGORIES: McpCardCategory[] = ['tasks', 'notes', 'mail', 'calendar', 'files', 'chat', 'design', 'code', 'sales', 'meetings', 'search', 'home', 'music', 'other'];

/** How many things a shelf shows on «Обзор» before «Все». */
export const OVERVIEW_ROW = 3;

export function shelfTitle(shelf: Shelf): string {
    const t = tr.magicplace;
    return {
        overview: t.shelfOverview,
        apps: t.shelfApps,
        connections: t.shelfConnections,
        sets: t.shelfSets,
        characters: t.shelfCharacters,
        themes: t.shelfThemes,
        languages: t.shelfLanguages,
    }[shelf];
}

/** The search's words on a shelf. */
export function shelfSearch(shelf: Shelf): string {
    const t = tr.magicplace;
    if (shelf === 'apps') return t.searchApps;
    if (shelf === 'connections') return t.searchConnections;
    if (shelf === 'sets') return t.searchSets;
    if (shelf === 'characters') return t.searchCharacters;
    if (shelf === 'themes') return t.searchThemes;
    return t.searchOverview;
}

/** The shelf a link asks for: `?shelf=sets`, or the one of its filter (`?kind=character` is «Персонажи»). */
export function shelfFrom(query: Record<string, string>): Shelf | null {
    if (query.shelf && (SHELVES as string[]).includes(query.shelf)) return query.shelf as Shelf;
    if (query.kind === 'character' || query.kind === 'word') return 'characters';
    if (query.kind === 'theme') return 'themes';
    if (query.kind === 'set') return 'sets';
    if (query.kind === 'app' || query.kind === 'agent' || query.face || query.place) return 'apps';
    return null;
}

export function ShelfTabs({ shelf, onShelf }: { shelf: Shelf; onShelf: (shelf: Shelf) => void }) {
    return <Segments<Shelf> label={tr.magicplace.shelvesLabel} value={shelf} items={SHELVES.map((id) => ({ id, label: shelfTitle(id) }))} onChange={onShelf} />;
}

/** A shelf's heading with «Все N» on «Обзор». */
export function ShelfHead({ id, title, all, onAll }: { id: string; title: string; all?: string; onAll?: () => void }) {
    return (
        <div class="k-apps-part-head">
            <h2 id={id} class="k-apps-part">
                {title}
            </h2>
            {all && onAll && (
                <Button kind="ghost" size="sm" onClick={onAll}>
                    {all}
                </Button>
            )}
        </div>
    );
}

/** «Подключено ✓», «Добавлено ✓»: the end of something done. */
function Done({ text }: { text: string }) {
    return (
        <span class="k-apps-done">
            <KCheck size={14} />
            {text}
        </span>
    );
}

// ─── The hub's cards ──────────────────────────────────────────

export interface McpRead {
    view: McpView | null;
    failed: boolean;
    reread: () => void;
}

/** The hub's cards and servers, read again on every change at the hub. */
export function useMcpView(): McpRead {
    const panel = usePanel();
    const [view, setView] = useState<McpView | null>(null);
    const [failed, setFailed] = useState(false);
    const reread = () =>
        void api.mcp().then(
            (fresh) => {
                setView(fresh);
                setFailed(false);
            },
            () => setFailed(true),
        );
    useEffect(reread, [panel.version]);
    return { view, failed, reread };
}

/** Text to compare: lower case, «ё» as «е». */
const plain = (text: string): string => text.toLocaleLowerCase().replace(/ё/g, 'е');

/** Whether the search finds a card: by its name, its words or its category. */
export const cardMatches = (card: McpPreset, query: string): boolean =>
    plain(`${card.title} ${card.description} ${tr.mcp.categories[card.category] ?? ''}`).includes(plain(query.trim()));

/** What a card asks before it works, in the scheme's small words: who signed it, how it signs in, a key, a computer. */
function cardMarks(card: McpPreset): string {
    const t = tr.magicplace;
    const marks = [card.signed ? t.signedDuowave : cardFrom(card)];
    if (card.auth === 'oauth') marks.push(t.signInAccount);
    else if (card.auth === 'token' || card.fields.some((field) => field.secret)) marks.push(t.needsKey);
    if (card.transport === 'stdio') marks.push(t.onlyComputer);
    if (!card.ready && card.why) marks.push(card.why);
    return marks.filter(Boolean).join(' · ');
}

/** Who uses a connected server: «Голос, агент, приложения». */
function usesLine(server: McpServer): string {
    const t = tr.magicplace;
    const who = [server.voice ? t.usesVoice : '', server.agents ? t.usesAgent : '', server.apps ? t.usesApps : ''].filter(Boolean);
    const line = server.enabled && who.length > 0 ? formatList(who) : t.usesNobody;
    return line.charAt(0).toLocaleUpperCase() + line.slice(1);
}

/** A card on a shelf: its mark, title, line and small words; «Подключить», or «Подключено ✓» when the home has it. */
function CardCell({ card, server, mayAdd, onConnect }: { card: McpPreset; server?: McpServer; mayAdd: boolean; onConnect: () => void }) {
    const panel = usePanel();
    const may = mayAdd && card.ready;
    const body = (
        <>
            <ConnectionTile brand={card.brand} cardIcon={card.icon} title={card.title} />
            <span class="k-row-main">
                <span class="k-row-t">{card.title}</span>
                <span class="k-row-s k-apps-line" title={card.description}>
                    {card.description}
                </span>
                <span class="k-row-s k-apps-line">{cardMarks(card)}</span>
            </span>
        </>
    );
    // A press opens what the button does: the add step of a card (its fields and sign-in), the window of a server.
    const open = server ? () => panel.go('settings', 'connections', `mcp:${server.id}`) : may ? onConnect : null;
    return (
        <div class="k-apps-cell">
            {open ? (
                <button type="button" class="k-apps-cell-open" onClick={open}>
                    {body}
                </button>
            ) : (
                <span class="k-apps-cell-main">{body}</span>
            )}
            {/* Three to a row on a wide screen: a round «+» leaves the words their room (owner's check 16.12). */}
            <span class="k-apps-cell-end">
                {server ? (
                    <span class="k-apps-done" title={tr.magicplace.connected}>
                        <KCheck size={16} />
                        <span class="k-hide">{tr.magicplace.connected}</span>
                    </span>
                ) : may ? (
                    <IconButton label={tr.magicplace.connect} icon={KPlus} onClick={onConnect} />
                ) : null}
            </span>
        </div>
    );
}

/**
 * «Подключения» (screen 2): category chips, «Уже подключено», the cards by category, «Не нашли нужное?» (the open MCP
 * catalog, searched only when asked) and «Свой сервер». On «Обзор» (`preview`): three cards the home does not have yet,
 * and «Все». A card added here opens its server's window in «Настройки → Подключения», where its sign-in is.
 */
export function ConnectionsShelf({ mcp, query, preview, onAll }: { mcp: McpRead; query: string; preview?: boolean; onAll?: () => void }) {
    const t = tr.magicplace;
    const panel = usePanel();
    const mayAdd = can('connectors.manage');
    const [category, setCategory] = useState<McpCardCategory | null>(null);
    const [adding, setAdding] = useState<McpPreset | 'own' | null>(null);
    const view = mcp.view;
    if (!view) {
        if (preview) return null;
        return mcp.failed ? <p class="k-sub k-apps-pad">{t.connectionsOff}</p> : <SkeletonRows rows={3} icon label={tr.apps.reading} />;
    }
    const words = plain(query.trim());
    const serverOf = (card: McpPreset) => view.servers.find((server) => server.preset === card.id);
    const cards = [...view.presets].sort((a, b) => a.order - b.order).filter((card) => cardMatches(card, query));
    const added = (server?: McpServer) => {
        setAdding(null);
        mcp.reread();
        if (server) panel.go('settings', 'connections', `mcp:${server.id}`);
    };
    const windows = adding && (
        <AddMcpWindows
            presets={adding === 'own' ? [] : view.presets}
            callback={view.callback}
            start={adding === 'own' ? undefined : adding}
            onClose={() => setAdding(null)}
            onAdded={added}
        />
    );
    const cell = (card: McpPreset) => <CardCell key={card.id} card={card} server={serverOf(card)} mayAdd={mayAdd} onConnect={() => setAdding(card)} />;

    if (preview) {
        const shown = (words ? cards : cards.filter((card) => !serverOf(card) && card.ready)).slice(0, words ? 6 : OVERVIEW_ROW);
        if (shown.length === 0) return null;
        return (
            <section class="k-section" aria-labelledby="k-apps-shelf-connections">
                <ShelfHead id="k-apps-shelf-connections" title={t.shelfConnections} all={t.all} onAll={onAll} />
                <div class="k-apps-cells">{shown.map(cell)}</div>
                {windows}
            </section>
        );
    }

    const connected = view.servers.filter((server) => server.preset && (!words || plain(`${server.title} ${server.note}`).includes(words)));
    const open = cards.filter((card) => !serverOf(card));
    const present = CATEGORIES.filter((one) => open.some((card) => card.category === one));
    const groups = (category ? [category] : present).map((one) => ({ category: one, cards: open.filter((card) => card.category === one) }));
    return (
        <>
            {present.length > 1 && (
                <div class="k-chips" role="group" aria-label={t.kindLabel}>
                    <ChipButton filter selected={category === null} onClick={() => setCategory(null)}>
                        {t.all}
                    </ChipButton>
                    {present.map((one) => (
                        <ChipButton key={one} filter selected={category === one} onClick={() => setCategory(category === one ? null : one)}>
                            {tr.mcp.categories[one] ?? one}
                        </ChipButton>
                    ))}
                </div>
            )}
            {connected.length > 0 && !category && (
                <section class="k-section" aria-labelledby="k-apps-connected">
                    <ShelfHead id="k-apps-connected" title={t.connectedTitle} all={t.manage} onAll={() => panel.go('settings', 'connections')} />
                    <div class="k-apps-cells">
                        {connected.map((server) => (
                            <div key={server.id} class="k-apps-cell">
                                <button type="button" class="k-apps-cell-open" onClick={() => panel.go('settings', 'connections', `mcp:${server.id}`)}>
                                    <ConnectionTile brand={server.brand} cardIcon={server.card?.icon} title={server.title} />
                                    <span class="k-row-main">
                                        <span class="k-row-t">{server.title}</span>
                                        <span class="k-row-s">{usesLine(server)}</span>
                                    </span>
                                </button>
                                <span class="k-apps-cell-end">
                                    <Done text={t.connected} />
                                </span>
                            </div>
                        ))}
                    </div>
                </section>
            )}
            {groups.map((group) => (
                <section key={group.category} class="k-section" aria-labelledby={`k-apps-cat-${group.category}`}>
                    <ShelfHead
                        id={`k-apps-cat-${group.category}`}
                        title={tr.mcp.categories[group.category] ?? group.category}
                        all={!category && group.cards.length > OVERVIEW_ROW ? t.allCount(group.cards.length) : undefined}
                        onAll={() => setCategory(group.category)}
                    />
                    <div class="k-apps-cells">{(category ? group.cards : group.cards.slice(0, OVERVIEW_ROW)).map(cell)}</div>
                </section>
            ))}
            {groups.length === 0 && connected.length === 0 && <p class="k-sub k-apps-pad">{t.connectionsNone}</p>}
            {mayAdd && (
                <>
                    <RegistrySearch title={t.notFound} cards={view.presets} servers={view.servers} onCard={(id) => setAdding(view.presets.find((card) => card.id === id) ?? null)} onAdded={added} />
                    <div class="k-group">
                        <Row
                            icon={
                                <Tile round>
                                    <KPlus size={16} />
                                </Tile>
                            }
                            title={t.ownServer}
                            sub={t.ownServerSub}
                            chevron={false}
                            onClick={() => setAdding('own')}
                        />
                    </div>
                </>
            )}
            <p class="k-small k-apps-pad">{t.connectionsNote}</p>
            {windows}
        </>
    );
}

// ─── Sets ─────────────────────────────────────────────────────

/** A set's cards of «Работает с», as the hub's list has them. */
function worksCards(entry: CatalogEntry, cards: McpPreset[]): McpPreset[] {
    const ids = [...new Set((entry.set?.worksWith ?? []).flatMap((group) => group.cards))];
    return ids.map((id) => cards.find((card) => card.id === id)).filter((card): card is McpPreset => !!card);
}

const skillCount = (entry: CatalogEntry): number => (Array.isArray(entry.set?.skills) ? entry.set.skills.length : 0);

/** «Добавить», «Обновить», or «Добавлено ✓»: a set is added, not installed (decision 11). */
export function SetAction({ entry, actions, kind = 'plain' }: { entry: CatalogEntry; actions: PackageActions; kind?: 'plain' | 'dark' | 'outline' }) {
    const busy = actions.busy[entry.id];
    const manage = canManage('set');
    if (manage && entry.state === 'update')
        return (
            <Button kind={kind} busy={busy === 'update'} disabled={!!busy} onClick={() => void actions.update(entry.id, entry.title)}>
                {tr.magicplace.update}
            </Button>
        );
    if (isInstalled(entry)) return <Done text={tr.magicplace.added} />;
    if (!manage || isBlocked(entry)) return null;
    return (
        <Button kind={kind} busy={busy === 'install'} disabled={!!busy} onClick={() => void actions.install(entry)}>
            {tr.magicplace.add}
        </Button>
    );
}

/** A set's card: its tile and «Набор · N скиллов», title, line, the marks of what it works with, «Добавить». */
function SetCard({ entry, cards, actions, first, onOpen }: { entry: CatalogEntry; cards: McpPreset[]; actions: PackageActions; first: boolean; onOpen: (id: string) => void }) {
    const works = worksCards(entry, cards);
    return (
        <article class="k-apps-pick">
            <button type="button" class="k-apps-pick-open" onClick={() => onOpen(entry.id)}>
                <span class="k-apps-pick-top">
                    <AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind="set" large />
                    <span class="k-apps-pick-kind">{tr.sets.meta(skillCount(entry))}</span>
                </span>
                <span class="k-apps-pick-title">{entry.title}</span>
                <span class="k-apps-pick-text">{entry.description}</span>
                {works.length > 0 && (
                    <span class="k-apps-marks">
                        <span class="k-hide">{tr.magicplace.worksWith(formatList(works.map((card) => card.title)))}</span>
                        {works.slice(0, 5).map((card) => (
                            <ConnectionTile key={card.id} brand={card.brand} cardIcon={card.icon} title={card.title} />
                        ))}
                    </span>
                )}
            </button>
            <div class="k-apps-pick-foot">
                <SetAction entry={entry} actions={actions} kind={first ? 'dark' : 'outline'} />
                <NoteLine note={actions.notes[entry.id]} />
            </div>
        </article>
    );
}

/**
 * «Наборы» (§4, §6): the catalog's sets as cards, «Добавить» opens the install wizard on the set and its apps. On the
 * shelf itself «Добавить плагин Claude» brings a person's plugin in as a set (§5); it opens in «Настройки → Агент».
 */
export function SetsShelf({
    entries,
    mcp,
    actions,
    preview,
    onAll,
    onOpen,
}: {
    entries: CatalogEntry[];
    mcp: McpRead;
    actions: PackageActions;
    preview?: boolean;
    onAll?: () => void;
    onOpen: (id: string) => void;
}) {
    const t = tr.magicplace;
    const panel = usePanel();
    const [importing, setImporting] = useState(false);
    const cards = mcp.view?.presets ?? [];
    if (preview && entries.length === 0) return null;
    const shown = preview ? entries.slice(0, OVERVIEW_ROW) : entries;
    return (
        <section class="k-section" aria-labelledby="k-apps-shelf-sets">
            <ShelfHead id="k-apps-shelf-sets" title={t.setsTitle} all={preview ? t.setsAll : undefined} onAll={onAll} />
            {shown.length > 0 ? (
                <div class="k-apps-picks">
                    {shown.map((entry, at) => (
                        <SetCard key={entry.id} entry={entry} cards={cards} actions={actions} first={at === 0 && !isInstalled(entry)} onOpen={onOpen} />
                    ))}
                </div>
            ) : (
                <p class="k-sub k-apps-pad">{t.setsNone}</p>
            )}
            {!preview && can('settings.edit') && (
                <div class="k-group">
                    <Row
                        icon={
                            <Tile round>
                                <KPlus size={16} />
                            </Tile>
                        }
                        title={tr.sets.importRow}
                        sub={tr.sets.importRowSub}
                        chevron={false}
                        onClick={() => setImporting(true)}
                    />
                </div>
            )}
            {importing && (
                <ImportWindow
                    onClose={() => setImporting(false)}
                    onImported={() => undefined}
                    onOpen={(id) => {
                        setImporting(false);
                        panel.go('settings', 'agent', `set:${id}`);
                    }}
                />
            )}
        </section>
    );
}

/**
 * A set's page in the catalog (screen 3): what it is, «Добавить» and the green line, «Работает с» (one of a group is
 * enough), the apps it installs, each once, with what the home has, its skills. A connection added from here opens its
 * window in «Настройки → Подключения»; for a set already added it is noted as the set's.
 */
/**
 * A skill of a set on its page: its name and one line of what it is for; a press opens the whole of it (the feed's
 * `skillTexts`, from its SKILL.md), as the skill's author wrote it (owner's choice 16.12: as is).
 */
function SkillRow({ skill, text }: { skill: string | { name: string; title?: string; description?: string }; text?: SkillText }) {
    const title = typeof skill === 'string' ? skill : (skill.title ?? skill.name);
    const line = text?.description ?? (typeof skill === 'string' ? undefined : skill.description);
    if (!text?.about) return <Row title={title} sub={line} />;
    return (
        <details class="k-apps-skill">
            <summary class="k-row">
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    {line && <span class="k-row-s k-apps-line">{line}</span>}
                </span>
                <KDown size={16} />
            </summary>
            <p class="k-row-s k-apps-skill-about">{text.about}</p>
        </details>
    );
}

export function SetPage({ entry, all, mcp, actions, onClose }: { entry: CatalogEntry; all: CatalogEntry[]; mcp: McpRead; actions: PackageActions; onClose: () => void }) {
    const t = tr.magicplace;
    const s = tr.sets;
    const panel = usePanel();
    const [adding, setAdding] = useState<McpPreset | null>(null);
    const list = entry.set ?? {};
    const skills = Array.isArray(list.skills) ? list.skills : [];
    const texts = Array.isArray(list.skillTexts) ? list.skillTexts : [];
    const cards = mcp.view?.presets ?? [];
    const servers = mcp.view?.servers ?? [];
    const added = isInstalled(entry);
    const mayConnect = can('connectors.manage');
    const works = (list.worksWith ?? [])
        .map((group) => ({ category: group.category, cards: group.cards.map((id) => cards.find((card) => card.id === id)).filter((card): card is McpPreset => !!card) }))
        .filter((group) => group.cards.length > 0);
    const apps = [...new Set(list.apps ?? [])].map((id) => ({ id, entry: all.find((item) => item.id === id) }));
    const appSub = (app: { entry?: CatalogEntry }): string =>
        !app.entry
            ? s.appMissing
            : isInstalled(app.entry)
              ? s.appThere
              : isBlocked(app.entry)
                ? [s.appNoFit, app.entry.reason].filter(Boolean).join(': ')
                : t.setAppWill;
    const head = [s.meta(skills.length), entry.publisher ? t.setFrom(entry.publisher) : ''].filter(Boolean).join(' · ');
    return (
        <>
            <Sheet
                title={entry.title}
                about={head}
                icon={<AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind="set" large />}
                onClose={onClose}
                footer={
                    <>
                        <span class="k-win-grow" />
                        {added && (
                            <Button
                                onClick={() => {
                                    onClose();
                                    panel.go('settings', 'agent', `set:${entry.id}`);
                                }}
                            >
                                {t.setOpen}
                            </Button>
                        )}
                        <SetAction entry={entry} actions={actions} kind="dark" />
                    </>
                }
            >
                <GreenLine />
                <NoteLine note={actions.notes[entry.id]} />
                {entry.description && <p class="k-lead">{entry.description}</p>}
                {works.length > 0 && (
                    <WinSection title={s.worksTitle} aside={s.worksAside}>
                        {works.map((group) => (
                            <div key={group.category} class="k-set-agent-works">
                                <p class="k-field-label">{tr.mcp.categories[group.category] ?? group.category}</p>
                                <div class="k-group">
                                    {group.cards.map((card) => (
                                        <Row
                                            key={card.id}
                                            icon={<ConnectionTile brand={card.brand} cardIcon={card.icon} title={card.title} />}
                                            title={card.title}
                                            sub={card.description}
                                            end={
                                                servers.some((server) => server.preset === card.id) ? (
                                                    <Done text={t.connected} />
                                                ) : mayConnect && card.ready ? (
                                                    <Button onClick={() => setAdding(card)}>{t.connect}</Button>
                                                ) : undefined
                                            }
                                        />
                                    ))}
                                </div>
                            </div>
                        ))}
                    </WinSection>
                )}
                {apps.length > 0 && (
                    <WinSection title={t.setAppsTitle} aside={t.setAppsAside} group>
                        {apps.map((app) => (
                            <Row
                                key={app.id}
                                icon={<AppTile id={app.id} title={app.entry?.title ?? app.id} image={app.entry?.preview?.image} kind={app.entry?.kind} />}
                                title={app.entry?.title ?? app.id}
                                sub={appSub(app)}
                            />
                        ))}
                    </WinSection>
                )}
                {skills.length > 0 && (
                    <WinSection title={s.skillsTitle(skills.length)} group>
                        {skills.map((skill) => (
                            <SkillRow key={skillName(skill)} skill={skill} text={texts.find((one) => one.name === skillName(skill))} />
                        ))}
                    </WinSection>
                )}
                <AuthorSection author={entry.author} own={entry.own} />
                <p class="k-small">{t.setSkillsNote}</p>
            </Sheet>
            {adding && mcp.view && (
                <AddMcpWindows
                    presets={mcp.view.presets}
                    callback={mcp.view.callback}
                    start={adding}
                    onClose={() => setAdding(null)}
                    onAdded={(server) => {
                        setAdding(null);
                        mcp.reread();
                        if (!server) return;
                        if (added) void api.noteSetMember(entry.id, 'connection', server.id).catch(() => undefined);
                        onClose();
                        panel.go('settings', 'connections', `mcp:${server.id}`);
                    }}
                />
            )}
        </>
    );
}

// ─── Languages ────────────────────────────────────────────────

/**
 * «Языки»: the languages the home hears and answers in (the speech packs, docs/plans/multilingual-speech.md), the
 * home's one with ✓. The home's speech language is chosen in «Оформление». On «Обзор»: six of them and «Все N».
 */
export function LanguagesShelf({ preview, onAll }: { preview?: boolean; onAll?: () => void }) {
    const t = tr.magicplace;
    const panel = usePanel();
    const [read, setRead] = useState<{ chosen: string | null; speech: SpeechLanguage[] } | null | undefined>(undefined);
    useEffect(() => {
        let alive = true;
        api.language().then(
            (answer) => alive && setRead({ chosen: answer.language, speech: answer.speech ?? [] }),
            () => alive && setRead(null),
        );
        return () => {
            alive = false;
        };
    }, []);
    if (read === undefined) return null;
    const list = read?.speech ?? [];
    if (preview && list.length === 0) return null;
    const shown = preview ? list.slice(0, 6) : list;
    return (
        <section class="k-section" aria-labelledby="k-apps-shelf-languages">
            <ShelfHead
                id="k-apps-shelf-languages"
                title={preview ? t.shelfLanguages : t.languagesTitle}
                all={preview && list.length > shown.length ? t.allCount(list.length) : undefined}
                onAll={onAll}
            />
            {!preview && <p class="k-sub k-apps-pad">{t.languagesNote}</p>}
            {list.length === 0 ? (
                <p class="k-sub k-apps-pad">{t.languagesNone}</p>
            ) : (
                <div class="k-chips k-apps-pad">
                    {shown.map((language) => (
                        <span key={language.code} lang={language.code}>
                            <Chip tone={language.code === read?.chosen ? 'ok' : language.status === 'draft' ? 'outline' : undefined}>
                                {ownName(language.code)}
                                {language.code === read?.chosen ? ' ✓' : ''}
                            </Chip>
                        </span>
                    ))}
                </div>
            )}
            {!preview && list.some((language) => language.status === 'draft') && <p class="k-small k-apps-pad">{t.languagesDraftNote}</p>}
            {!preview && (
                <div class="k-apps-pad">
                    <Button onClick={() => panel.go('settings', 'look')}>{t.languagesChoose}</Button>
                </div>
            )}
        </section>
    );
}
