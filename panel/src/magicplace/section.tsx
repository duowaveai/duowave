// «Приложения» → «Каталог» (docs/plans/one-interface.md, stage 5; board `PcCatalog`): the store of DuoWave
// (docs/plans/magicplace.md), like an app store on a phone. The name MagicPlace stays with the catalog's site; in the
// panel it is «Каталог». Everything of the catalog's feeds: apps, characters, themes, agents; a search over the loaded
// list in every language of a package (by its kind, face and place words too); «Подобрано для вас» (what we recommend,
// then what is new) and the rest by kind. «Установить», «Обновить», «Включить» right here (card-button.tsx); a package's
// page (apppage/) by the address `#/apps/catalog/<id>` (`#/magicplace/store/<id>` of the site and the voice leads here,
// `?install` too). A link may ask for a filter (`?kind=word`, `?face=widget`): it shows as one line with «Сбросить».
// Own sources and the switch of the catalog are in its settings (the gear next to the search).
//
// The catalog is not a package but a part of the panel and the gateway: it cannot be turned off or removed, it has no
// rights of its own — it calls the same routes as the buttons with the rights of who is signed in (the gateway checks
// every action itself).

import { useEffect, useState } from 'preact/hooks';

import type { CatalogEntry, CatalogFace } from '../api';
import { AppPage } from '../apppage/page';
import { tr } from '../i18n';
import { KSearch, KSettings } from '../kit/icons';
import { Button, ChipButton, IconButton, Note, SkeletonRows } from '../kit/parts';
import { useLinkedItem } from '../shell/context';
import { AppTile } from '../screens/apps-list';
import { PackageActions, catalogOpen, catalogStatus, feedLines, isBlocked, isInstalled, placeOf, useCatalog, usePackageActions } from '../screens/catalog';
import { useMcpView } from '../screens/mcp-parts';
import { CardButton, CardSaid } from './card-button';
import {
    Filters,
    KindFilter,
    NO_FILTERS,
    faceTitle,
    filterWords,
    filtering,
    filtersFrom,
    goesHere,
    isNew,
    kindOf,
    kindTitle,
    passes,
    placeFilters,
    placeOfEntry,
    placeTitle,
    recommendedHere,
    shownAlone,
    speaksHere,
    stateTitle,
    wordOfEntry,
} from './filters';
import { whyNot } from './newer';
import { useCardRun } from './runs';
import { matchesQuery } from './search';
import { StoreSettings } from './settings';
import { ConnectionsShelf, LanguagesShelf, NotHere, OVERVIEW_ROW, SetsShelf, Shelf, ShelfHead, ShelfTabs, cardMatches, shelfFrom, shelfSearch } from './shelves';
import { noteStoreChange } from './state';
import '../kit/areas/apps.css';

/** Вкладка раздела — одна, магазин: пакет открыт — `#/magicplace/store/<id>` (в одном интерфейсе `#/apps/catalog/<id>`). */
export const STORE_TAB = 'store';

/** How many cards «Подобрано для вас» holds: one row of three on a computer (board `PcCatalog`). */
const PICKED = 3;

/** The word on a card of «Подобрано для вас»: «приложение», «навык», «виджет», «персонаж». */
function kindWord(entry: CatalogEntry): string {
    const t = tr.apps;
    const kind = kindOf(entry);
    if (kind === 'character') return t.wordCharacter;
    if (kind === 'theme') return t.wordTheme;
    if (kind === 'agent') return t.wordAgent;
    if (kind === 'word') return t.wordWord;
    if (kind === 'set') return tr.catalog.kindSet;
    const faces = entry.faces ?? [];
    if (faces.includes('widget')) return t.wordWidget;
    if (faces.includes('skill') && !faces.includes('window')) return t.wordSkill;
    return t.wordApp;
}

/** The parts of the catalog by kind (board `PcCatalog`): widgets, the other apps, characters, themes, agents, words. */
type Part = 'widgets' | KindFilter;

const PARTS: Part[] = ['widgets', 'app', 'character', 'theme', 'agent', 'word'];

const partOf = (entry: CatalogEntry): Part => {
    const kind = kindOf(entry);
    return kind === 'app' && (entry.faces ?? []).includes('widget') ? 'widgets' : kind;
};

const partTitle = (part: Part): string => (part === 'widgets' ? tr.apps.partWidgets : kindTitle(part));

/** The parts each shelf shows (docs/plans/connections.md, §6): «Обзор» all of them, a few of each. */
const SHELF_PARTS: Record<Shelf, Part[]> = {
    overview: PARTS,
    apps: ['widgets', 'app', 'agent'],
    characters: ['character', 'word'],
    themes: ['theme'],
    connections: [],
    sets: [],
    languages: [],
};

/** Where «Все N» of a part leads: its shelf, and the filter that shows the part alone there. */
function partShelf(part: Part): [Shelf, Filters] {
    if (part === 'widgets') return ['apps', { ...NO_FILTERS, face: 'widget' }];
    if (part === 'agent') return ['apps', { ...NO_FILTERS, kind: 'agent' }];
    if (part === 'character' || part === 'word') return ['characters', NO_FILTERS];
    if (part === 'theme') return ['themes', NO_FILTERS];
    return ['apps', NO_FILTERS];
}

/** A link's filter on its shelf: a kind that is a shelf of its own is that shelf, not a filter; words and agents stay one. */
function shelfFilters(asked: Filters): Filters {
    const own = asked.kind === 'character' || asked.kind === 'theme' || asked.kind === 'set' || asked.kind === 'app';
    return own ? { ...asked, kind: null } : asked;
}

/** The apps shelf's «Вид»: the faces of an app, by their plural names. */
const FACE_CHIPS: CatalogFace[] = ['widget', 'skill', 'window', 'schedule'];
const facesTitle = (face: CatalogFace): string =>
    face === 'widget' ? tr.magicplace.faceWidgets : face === 'skill' ? tr.magicplace.faceSkills : face === 'window' ? tr.magicplace.faceWindows : tr.magicplace.faceSchedules;

/** Where an app runs, as a small word on its row: «в DuoWave», «на колонке». */
function placeWord(entry: CatalogEntry): string {
    const place = placeOfEntry(entry);
    if (!place) return '';
    const title = placeTitle(place);
    return title.charAt(0).toLocaleLowerCase() + title.slice(1);
}

/** What a link's filter shows, in words: «Слова», «Виджет · На компьютере». */
function filterLine(filters: Filters): string {
    return [
        filters.kind ? kindTitle(filters.kind) : null,
        filters.face ? faceTitle(filters.face) : null,
        filters.place ? placeTitle(filters.place) : null,
        filters.state ? stateTitle(filters.state) : null,
    ]
        .filter(Boolean)
        .join(' · ');
}

/** What every card of the catalog is given. */
interface CardProps {
    entry: CatalogEntry;
    actions: PackageActions;
    /** Opens its page over the catalog. */
    onOpen: (id: string) => void;
    /** Something came in or was switched: the catalog is read again. */
    onChanged: () => void;
}

/** A card of «Подобрано для вас»: the tile and the kind, the name, a line, the button. The first one's button is dark. */
function Pick({ entry, actions, first, onOpen, onChanged }: CardProps & { first: boolean }) {
    const run = useCardRun(entry.id);
    return (
        <article class="k-apps-pick">
            <button type="button" class="k-apps-pick-open" onClick={() => onOpen(entry.id)}>
                <span class="k-apps-pick-top">
                    <AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind={entry.kind} large />
                    <span class="k-apps-pick-kind">{kindWord(entry)}</span>
                </span>
                <span class="k-apps-pick-title">{entry.title}</span>
                <span class="k-apps-pick-text">{entry.description || placeOf(entry.kind, entry.runtime, entry.runs, entry.place)}</span>
            </button>
            <div class="k-apps-pick-foot">
                <CardButton entry={entry} run={run} actions={actions} kind={first ? 'dark' : 'outline'} onOpen={onOpen} onChanged={onChanged} />
                <CardSaid entry={entry} run={run} actions={actions} />
            </div>
        </article>
    );
}

/** A package in a part of the catalog: the tile, the name and a line (a press opens its page), the button. */
function Cell({ entry, actions, onOpen, onChanged, word }: CardProps & { word?: string | null }) {
    const run = useCardRun(entry.id);
    const dim = isBlocked(entry) && !isInstalled(entry);
    return (
        <div class={`k-apps-cell${dim ? ' is-dim' : ''}`}>
            <button type="button" class="k-apps-cell-open" onClick={() => onOpen(entry.id)}>
                <AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind={entry.kind} />
                <span class="k-row-main">
                    <span class="k-row-t">{entry.title}</span>
                    {/* No line of its own: where it runs, by the gateway's word (the place the home gives it). */}
                    <span class="k-row-s k-apps-clamp">{entry.description || placeOf(entry.kind, entry.runtime, entry.runs, entry.place)}</span>
                    {/* An app's kind and place in small words (the scheme's screen 5): «виджет · на колонке». */}
                    {entry.description && (kindOf(entry) === 'app' || kindOf(entry) === 'agent') && (
                        <span class="k-row-s">{[kindWord(entry), placeWord(entry)].filter(Boolean).join(' · ')}</span>
                    )}
                    {word && <span class="k-row-s">{tr.apps.wordWith(word)}</span>}
                    {!isInstalled(entry) && whyNot(entry) && <span class="k-row-s">{whyNot(entry)}</span>}
                    <CardSaid entry={entry} run={run} actions={actions} />
                </span>
            </button>
            <span class="k-apps-cell-end">
                <CardButton entry={entry} run={run} actions={actions} onOpen={onOpen} onChanged={onChanged} />
            </span>
        </div>
    );
}

/** The catalog is read for the first time (the gateway fetches the feeds, it may take half a minute): cards to come. */
function Loading() {
    return (
        <section class="k-section" aria-busy="true" aria-label={tr.apps.reading}>
            <h2 class="k-apps-h2">{tr.apps.reading}</h2>
            <p class="k-sub" role="status">
                {tr.magicplace.readingNote}
            </p>
            <div class="k-apps-picks" aria-hidden="true">
                {[0, 1, 2].map((at) => (
                    <div key={at} class="k-apps-pick is-ghost">
                        <span class="k-skel is-tile" />
                        <span class="k-skel is-line" style={{ width: `${[60, 48, 70][at]}%` }} />
                        <span class="k-skel is-thin" style={{ width: '85%' }} />
                    </div>
                ))}
            </div>
            <SkeletonRows rows={3} icon label={tr.apps.reading} />
        </section>
    );
}

export function MagicPlaceSection() {
    const t = tr.apps;
    const catalog = useCatalog();
    // `#/apps/catalog/<id>` in the one interface, `#/magicplace/store/<id>` in the former shell: the same item.
    const linked = useLinkedItem('magicplace', STORE_TAB);
    const reread = () => void catalog.reload();
    const actions = usePackageActions(reread);
    const [query, setQuery] = useState('');
    const [filters, setFilters] = useState<Filters>(() => shelfFilters(filtersFrom(linked.query)));
    const [settings, setSettings] = useState(false);
    const [otherShown, setOtherShown] = useState(false);
    // The seven shelves (docs/plans/connections.md, §6): a link may name one (`?shelf=sets`) or a filter that is one.
    const [shelf, setShelfNow] = useState<Shelf>(() => shelfFrom(linked.query) ?? 'overview');
    const mcp = useMcpView();
    const toShelf = (next: Shelf, nextFilters: Filters = NO_FILTERS) => {
        setShelfNow(next);
        setFilters(nextFilters);
    };

    // Ссылка с фильтром («Персонажи» → «Каталог», «Новый виджет» → «Каталог», «Найти слово»): фильтр — её, и когда
    // каталог уже открыт.
    const asked = filtersFrom(linked.query);
    const askedShelf = shelfFrom(linked.query);
    const askedKey = `${asked.kind}|${asked.face}|${asked.place}|${asked.state}|${linked.query.shelf ?? ''}`;
    useEffect(() => {
        if (askedShelf) setShelfNow(askedShelf);
        if (filtering(asked)) setFilters(shelfFilters(asked));
    }, [askedKey]);
    // Окно прочитало каталог — точке в доке и виджету тот же снимок.
    useEffect(() => {
        if (catalog.view) noteStoreChange('', catalog.view);
    }, [catalog.view]);

    const view = catalog.view;
    const open = catalogOpen(view);
    // Слова-активаторы — не отдельные приложения (п. 65): их ставит мастер вместе с персонажем. По фильтру «Слова» — видны
    // (замечание 11 теста 19.11: «Найти слово» в «Слухе» и у персонажа без слова ведёт сюда).
    const listable = (view?.packages ?? []).filter((entry) => (open || isInstalled(entry)) && (shownAlone(entry) || filters.kind === 'word'));
    // Characters in other languages stand behind «На других языках»; a search by name finds them all the same.
    const otherCount = listable.filter((entry) => !speaksHere(entry)).length;
    const all = otherShown || query.trim() ? listable : listable.filter(speaksHere);
    const wordOf = (entry: CatalogEntry): string | null => (entry.kind === 'character' ? wordOfEntry(entry, view?.packages ?? []) : null);
    const searched = all.filter((entry) => matchesQuery(entry, query, filterWords(entry)));
    const found = searched.filter((entry) => passes(entry, filters));
    const here = found.filter(goesHere);
    const blocked = found.filter((entry) => !goesHere(entry));
    const browsing = !query.trim() && !filtering(filters);
    // «Подобрано для вас»: what we recommend, then what is new. Installed stays there with «Открыть» in its place
    // (владелец, проверка начисто 18.11, п. 11): just installed, opened at once.
    const recommended = all.filter((entry) => recommendedHere(entry) && goesHere(entry));
    const fresh = all
        .filter((entry) => isNew(entry) && goesHere(entry) && !recommendedHere(entry))
        .sort((a, b) => (b.addedAt ?? '').localeCompare(a.addedAt ?? ''));
    const picked = browsing && shelf === 'overview' ? [...recommended, ...fresh].slice(0, PICKED) : [];
    const pickedIds = new Set(picked.map((entry) => entry.id));
    const listed = here.filter((entry) => !pickedIds.has(entry.id));
    const linkedEntry = linked.item ? view?.packages.find((entry) => entry.id === linked.item) : undefined;
    const status = catalogStatus(catalog);
    const loading = !view && !catalog.error && !catalog.absent;
    // A shelf's parts; «Обзор» shows a few of each with «Все N», a search shows all it finds.
    const shelfParts = SHELF_PARTS[shelf];
    const withParts = shelfParts.length > 0;
    const few = shelf === 'overview' && browsing;
    const parts = shelfParts.map((part) => ({ part, entries: listed.filter((entry) => partOf(entry) === part) })).filter((group) => group.entries.length > 0);
    const blockedHere = blocked.filter((entry) => shelfParts.includes(partOf(entry)));
    const setEntries = searched.filter((entry) => kindOf(entry) === 'set');
    // A connection found by the words is a find too, one for a newer DuoWave as well: no «nothing found» under it.
    const cardFound = !!query.trim() && [...(mcp.view?.presets ?? []), ...(mcp.view?.later ?? [])].some((card) => cardMatches(card, query));

    return (
        <>
            <div class="k-apps-catalog-top">
                <label class="k-apps-search">
                    <KSearch size={18} />
                    <span class="k-hide">{shelfSearch(shelf)}</span>
                    <input type="search" autocomplete="off" placeholder={shelfSearch(shelf)} value={query} onInput={(event) => setQuery((event.target as HTMLInputElement).value)} />
                </label>
                <IconButton icon={KSettings} label={t.catalogSettings} onClick={() => setSettings(true)} />
            </div>
            <ShelfTabs shelf={shelf} onShelf={(next) => toShelf(next)} />

            {status && <Note tone={status.tone === 'warning' ? 'warn' : undefined}>{status.text}</Note>}
            {feedLines(view).map((line) => (
                <Note key={line} tone="warn">
                    {line}
                </Note>
            ))}
            {/* «Приложения»: where it runs and its kind as chips (the scheme's screen 5); agents are a view of the apps. */}
            {shelf === 'apps' && (
                <>
                    <div class="k-apps-filter-row" role="group" aria-label={tr.magicplace.whereRuns}>
                        <span class="k-apps-filter-label">{tr.magicplace.whereRuns}</span>
                        <ChipButton filter selected={!filters.place} onClick={() => setFilters({ ...filters, place: null })}>
                            {tr.magicplace.all}
                        </ChipButton>
                        {placeFilters().map((place) => (
                            <ChipButton key={place} filter selected={filters.place === place} onClick={() => setFilters({ ...filters, place: filters.place === place ? null : place })}>
                                {placeTitle(place)}
                            </ChipButton>
                        ))}
                    </div>
                    <div class="k-apps-filter-row" role="group" aria-label={tr.magicplace.kindLabel}>
                        <span class="k-apps-filter-label">{tr.magicplace.kindLabel}</span>
                        {FACE_CHIPS.map((face) => (
                            <ChipButton
                                key={face}
                                filter
                                selected={filters.face === face}
                                onClick={() => setFilters({ ...filters, kind: null, face: filters.face === face ? null : face })}
                            >
                                {facesTitle(face)}
                            </ChipButton>
                        ))}
                        <ChipButton
                            filter
                            selected={filters.kind === 'agent'}
                            onClick={() => setFilters({ ...filters, face: null, kind: filters.kind === 'agent' ? null : 'agent' })}
                        >
                            {tr.magicplace.kindAgents}
                        </ChipButton>
                    </div>
                </>
            )}
            {filtering(filters) && shelf !== 'apps' && (
                <div class="k-apps-filtered" role="status">
                    <span>{t.filtered(filterLine(filters))}</span>
                    <Button size="sm" onClick={() => setFilters(NO_FILTERS)}>
                        {tr.magicplace.resetFilters}
                    </Button>
                </div>
            )}

            {loading && (withParts || shelf === 'sets') && <Loading />}

            {shelf === 'overview' && picked.length > 0 && (
                <section class="k-section k-apps-picked" aria-labelledby="k-apps-picked">
                    <h2 id="k-apps-picked" class="k-apps-h2">
                        {t.picked}
                    </h2>
                    <div class="k-apps-picks">
                        {picked.map((entry, at) => (
                            <Pick key={entry.id} entry={entry} actions={actions} first={at === 0} onOpen={linked.open} onChanged={reread} />
                        ))}
                    </div>
                </section>
            )}

            {(shelf === 'overview' || shelf === 'sets') && !loading && (
                <SetsShelf entries={setEntries} mcp={mcp} query={query} actions={actions} preview={shelf === 'overview'} onAll={() => toShelf('sets')} onOpen={linked.open} onChanged={reread} />
            )}
            {(shelf === 'overview' || shelf === 'connections') && (
                <ConnectionsShelf mcp={mcp} query={query} preview={shelf === 'overview'} onAll={() => toShelf('connections')} />
            )}

            {parts.map(({ part, entries }) => (
                <section key={part} class="k-section" aria-labelledby={`k-apps-part-${part}`}>
                    <ShelfHead
                        id={`k-apps-part-${part}`}
                        title={partTitle(part)}
                        all={few && entries.length > OVERVIEW_ROW ? tr.magicplace.allCount(entries.length) : undefined}
                        onAll={() => toShelf(...partShelf(part))}
                    />
                    <div class="k-apps-cells">
                        {(few ? entries.slice(0, OVERVIEW_ROW) : entries).map((entry) => (
                            <Cell key={entry.id} entry={entry} actions={actions} onOpen={linked.open} onChanged={reread} word={wordOf(entry)} />
                        ))}
                    </div>
                </section>
            ))}

            {!few && (
                <NotHere key={shelf} count={blockedHere.length}>
                    <div class="k-apps-cells">
                        {blockedHere.map((entry) => (
                            <Cell key={entry.id} entry={entry} actions={actions} onOpen={linked.open} onChanged={reread} word={wordOf(entry)} />
                        ))}
                    </div>
                </NotHere>
            )}
            {otherCount > 0 && !query.trim() && (shelf === 'characters' || (shelf === 'overview' && !few)) && (
                <div>
                    <Button kind="ghost" onClick={() => setOtherShown(!otherShown)}>
                        {otherShown ? tr.characters.otherLanguagesHide : tr.characters.otherLanguages(otherCount)}
                    </Button>
                </div>
            )}
            {view && withParts && shelf !== 'overview' && parts.length === 0 && blockedHere.length === 0 && !status && (
                <p class="k-sub k-apps-pad">{browsing ? t.emptyCatalog : tr.magicplace.nothingFound}</p>
            )}
            {view && shelf === 'overview' && here.length === 0 && blocked.length === 0 && setEntries.length === 0 && !cardFound && !status && !browsing && (
                <p class="k-sub k-apps-pad">{tr.magicplace.nothingFound}</p>
            )}
            {shelf === 'overview' && browsing && <LanguagesShelf preview onAll={() => toShelf('languages')} />}
            {shelf === 'languages' && <LanguagesShelf />}

            {settings && <StoreSettings catalog={catalog} onClose={() => setSettings(false)} />}

            {linkedEntry && (
                <AppPage key={linkedEntry.id} id={linkedEntry.id} given={{ entry: linkedEntry, all: view?.packages, onChanged: reread }} onClose={linked.close} />
            )}
        </>
    );
}
