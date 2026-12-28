// The catalog's shelves (docs/plans/connections.md, §6; the approved scheme docs/plans/connections/magicplace-scheme.html):
// Обзор, Приложения, Подключения, Наборы, Персонажи, Темы, Языки, one row of tabs under the search. Apps, characters
// and themes are the catalog's parts as before (section.tsx); this file holds what is new: the tabs, «Подключения» from
// the hub's cards (`GET /api/v1/mcp` presets: connection entries are no longer in the catalog's list), «Наборы»,
// «Языки». Three buttons by what happens (decision 11): «Установить» puts files on a device,
// «Подключить» a service, «Добавить» a set; then «Установлено ✓», «Подключено ✓», «Добавлено ✓».

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { CatalogEntry, McpCardCategory, McpLater, McpPreset, McpServer, SpeechLanguage, api, can } from '../api';
import { ConnectionPage } from '../apppage/connection';
import { formatList, tr } from '../i18n';
import { KCheck, KPlus } from '../kit/icons';
import { Button, Chip, ChipButton, IconButton, Row, Segments, SkeletonRows, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { AppTile } from '../screens/apps-list';
import { PackageActions, isInstalled } from '../screens/catalog';
import { ConnectionTile } from '../screens/connectors';
import { AddMcpWindows, RegistrySearch } from '../screens/mcp';
import { McpRead, cardFrom } from '../screens/mcp-parts';
import { ImportWindow } from '../screens/set/agent-sets';
import { ownName } from '../screens/settings';
import { CardButton, CardSaid, Done } from './card-button';
import { goesHere } from './filters';
import { UpdateHub, whyNot } from './newer';
import { useCardRun } from './runs';
import '../kit/areas/apps.css';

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

/** What does not go in here, at the end of its shelf: folded behind a button; `found` by a search, it is open. */
export function NotHere({ count, found, children }: { count: number; found?: boolean; children: ComponentChildren }) {
    const t = tr.apps;
    const [open, setOpen] = useState(false);
    if (count === 0) return null;
    if (!found && !open)
        return (
            <div>
                <Button kind="ghost" onClick={() => setOpen(true)}>
                    {t.blockedMore(count)}
                </Button>
            </div>
        );
    return (
        <section class="k-section k-apps-nothere" aria-label={t.blockedTitle}>
            <h2 class="k-apps-part">{t.blockedTitle}</h2>
            {children}
            {!found && (
                <div>
                    <Button kind="ghost" onClick={() => setOpen(false)}>
                        {tr.magicplace.blockedHide}
                    </Button>
                </div>
            )}
        </section>
    );
}

// ─── The hub's cards ──────────────────────────────────────────

/** Text to compare: lower case, «ё» as «е». */
const plain = (text: string): string => text.toLocaleLowerCase().replace(/ё/g, 'е');

/** Whether the search finds a card: by its name, its words or its category. */
export const cardMatches = (card: Pick<McpPreset, 'title' | 'description' | 'category'>, query: string): boolean =>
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
function CardCell({ card, server, mayAdd, onOpen }: { card: McpPreset; server?: McpServer; mayAdd: boolean; onOpen: () => void }) {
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
    // A press opens the service's page, the same before and after it is connected (apppage/connection.tsx).
    return (
        <div class="k-apps-cell">
            <button type="button" class="k-apps-cell-open" onClick={onOpen}>
                {body}
            </button>
            {/* Three to a row on a wide screen: a round «+» leaves the words their room (owner's check 16.12). */}
            <span class="k-apps-cell-end">
                {server ? (
                    <span class="k-apps-done" title={tr.magicplace.connected}>
                        <KCheck size={16} />
                        <span class="k-hide">{tr.magicplace.connected}</span>
                    </span>
                ) : may ? (
                    <IconButton label={tr.magicplace.connect} icon={KPlus} onClick={onOpen} />
                ) : null}
            </span>
        </div>
    );
}

/** A card for a newer DuoWave: pale, with the reason. There is no page to open, its only button is the update. */
function LaterCell({ card }: { card: McpLater }) {
    return (
        <div class="k-apps-cell is-dim">
            <div class="k-apps-cell-open">
                <ConnectionTile brand={card.brand} cardIcon={card.icon} title={card.title} />
                <span class="k-row-main">
                    <span class="k-row-t">{card.title}</span>
                    <span class="k-row-s k-apps-clamp" title={card.description}>
                        {card.description}
                    </span>
                    <span class="k-row-s">{tr.magicplace.needsNewer(card.needsGateway)}</span>
                </span>
            </div>
            <span class="k-apps-cell-end">
                <UpdateHub needs={card.needsGateway} />
            </span>
        </div>
    );
}

/**
 * «Подключения» (screen 2): category chips, «Уже подключено», the cards by category, those for a newer DuoWave folded
 * after them, «Не нашли нужное?» (the open MCP catalog, searched only when asked) and «Свой сервер». On «Обзор»
 * (`preview`): three cards the home does not have yet, and «Все». A card opens the service's page, and a server found or
 * added by hand opens the same page once it stands.
 */
export function ConnectionsShelf({ mcp, query, preview, onAll }: { mcp: McpRead; query: string; preview?: boolean; onAll?: () => void }) {
    const t = tr.magicplace;
    const panel = usePanel();
    const mayAdd = can('connectors.manage');
    const [category, setCategory] = useState<McpCardCategory | null>(null);
    const [own, setOwn] = useState(false);
    const [opened, setOpened] = useState<{ card?: McpPreset; server?: McpServer } | null>(null);
    const view = mcp.view;
    if (!view) {
        if (preview) return null;
        return mcp.failed ? <p class="k-sub k-apps-pad">{t.connectionsOff}</p> : <SkeletonRows rows={3} icon label={tr.apps.reading} />;
    }
    const words = plain(query.trim());
    const serverOf = (card: McpPreset) => view.servers.find((server) => server.preset === card.id);
    const cards = [...view.presets].sort((a, b) => a.order - b.order).filter((card) => cardMatches(card, query));
    const later = (view.later ?? []).filter((card) => cardMatches(card, query));
    const added = (server?: McpServer) => {
        setOwn(false);
        mcp.reread();
        if (server) setOpened({ server });
    };
    const windows = own ? (
        <AddMcpWindows presets={[]} callback={view.callback} onClose={() => setOwn(false)} onAdded={added} onChanged={mcp.reread} />
    ) : opened ? (
        <ConnectionPage
            key={opened.card?.id ?? opened.server?.id}
            card={opened.card}
            server={opened.server}
            callback={view.callback}
            onClose={() => setOpened(null)}
            onAdded={mcp.reread}
            onChanged={mcp.reread}
        />
    ) : null;
    const cell = (card: McpPreset) => <CardCell key={card.id} card={card} server={serverOf(card)} mayAdd={mayAdd} onOpen={() => setOpened({ card })} />;

    const laterCell = (card: McpLater) => <LaterCell key={card.id} card={card} />;

    if (preview) {
        const shown = words ? [...cards.map(cell), ...later.map(laterCell)].slice(0, 6) : cards.filter((card) => !serverOf(card) && card.ready).slice(0, OVERVIEW_ROW).map(cell);
        if (shown.length === 0) return null;
        return (
            <section class="k-section" aria-labelledby="k-apps-shelf-connections">
                <ShelfHead id="k-apps-shelf-connections" title={t.shelfConnections} all={t.all} onAll={onAll} />
                <div class="k-apps-cells">{shown}</div>
                {windows}
            </section>
        );
    }

    const connected = view.servers.filter((server) => server.preset && (!words || plain(`${server.title} ${server.note}`).includes(words)));
    const open = cards.filter((card) => !serverOf(card));
    const present = CATEGORIES.filter((one) => open.some((card) => card.category === one));
    const groups = (category ? [category] : present).map((one) => ({ category: one, cards: open.filter((card) => card.category === one) }));
    const notYet = category ? later.filter((card) => card.category === category) : later;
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
                                <button type="button" class="k-apps-cell-open" onClick={() => setOpened({ server })}>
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
            {groups.length === 0 && connected.length === 0 && !(words && notYet.length > 0) && <p class="k-sub k-apps-pad">{t.connectionsNone}</p>}
            <NotHere count={notYet.length} found={!!words}>
                <div class="k-apps-cells">{notYet.map(laterCell)}</div>
            </NotHere>
            {mayAdd && (
                <>
                    <RegistrySearch title={t.notFound} cards={view.presets} servers={view.servers} onCard={(id) => setOpened({ card: view.presets.find((card) => card.id === id) })} onAdded={added} />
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
                            onClick={() => setOwn(true)}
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

/** A set's card: its tile and «Набор · N скиллов», title, line, the marks of what it works with, «Добавить». */
function SetCard({
    entry,
    cards,
    actions,
    first,
    onOpen,
    onChanged,
}: {
    entry: CatalogEntry;
    cards: McpPreset[];
    actions: PackageActions;
    first: boolean;
    onOpen: (id: string) => void;
    onChanged: () => void;
}) {
    const run = useCardRun(entry.id);
    const works = worksCards(entry, cards);
    const dim = !goesHere(entry);
    return (
        <article class={`k-apps-pick${dim ? ' is-dim' : ''}`}>
            <button type="button" class="k-apps-pick-open" onClick={() => onOpen(entry.id)}>
                <span class="k-apps-pick-top">
                    <AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind="set" large />
                    <span class="k-apps-pick-kind">{tr.sets.meta(skillCount(entry))}</span>
                </span>
                <span class="k-apps-pick-title">{entry.title}</span>
                <span class="k-apps-pick-text">{entry.description}</span>
                {dim && whyNot(entry) && <span class="k-row-s">{whyNot(entry)}</span>}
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
                <CardButton entry={entry} run={run} actions={actions} kind={first ? 'dark' : 'outline'} onOpen={onOpen} onChanged={onChanged} />
                <CardSaid entry={entry} run={run} actions={actions} />
            </div>
        </article>
    );
}

/**
 * «Наборы» (§4, §6): the catalog's sets as cards, «Добавить» opens the set's page (apppage/set.tsx) with its skills and
 * apps. Those that do not go in here are folded after them, pale; a search shows them at once. On the shelf itself
 * «Добавить плагин Claude» brings a person's plugin in as a set (§5); it opens in «Настройки → Агент».
 */
export function SetsShelf({
    entries,
    mcp,
    query,
    actions,
    preview,
    onAll,
    onOpen,
    onChanged,
}: {
    entries: CatalogEntry[];
    mcp: McpRead;
    query: string;
    actions: PackageActions;
    preview?: boolean;
    onAll?: () => void;
    onOpen: (id: string) => void;
    onChanged: () => void;
}) {
    const t = tr.magicplace;
    const panel = usePanel();
    const [importing, setImporting] = useState(false);
    const cards = mcp.view?.presets ?? [];
    const words = !!query.trim();
    const [here, notYet] = [entries.filter(goesHere), entries.filter((entry) => !goesHere(entry))];
    const shown = preview ? [...here, ...(words ? notYet : [])].slice(0, OVERVIEW_ROW) : here;
    if (preview && shown.length === 0) return null;
    const card = (entry: CatalogEntry, at: number) => (
        <SetCard key={entry.id} entry={entry} cards={cards} actions={actions} first={at === 0 && goesHere(entry) && !isInstalled(entry)} onOpen={onOpen} onChanged={onChanged} />
    );
    return (
        <section class="k-section" aria-labelledby="k-apps-shelf-sets">
            <ShelfHead id="k-apps-shelf-sets" title={t.setsTitle} all={preview ? t.setsAll : undefined} onAll={onAll} />
            {shown.length > 0 ? (
                <div class="k-apps-picks">{shown.map(card)}</div>
            ) : (
                !(words && notYet.length > 0) && <p class="k-sub k-apps-pad">{t.setsNone}</p>
            )}
            {!preview && (
                <NotHere count={notYet.length} found={words}>
                    <div class="k-apps-picks">{notYet.map(card)}</div>
                </NotHere>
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
                    <Button onClick={() => panel.go('settings', 'language')}>{t.languagesChoose}</Button>
                </div>
            )}
        </section>
    );
}
