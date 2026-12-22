// «Мои» in the cube (docs/plans/simpler-hub.md, stage 3): «Сделать своё» first, then «Приложения и виджеты», «Подключения»
// and «Наборы». Earlier «Приложения» → «Список» (docs/plans/one-interface.md, stage 5; board `PcList`): everything installed, without the
// characters and the themes (they are chosen in «Персонаж» and «Оформление»). A search and the filters «Все · На столе ·
// Сделано вами»; the update on top; each app with «на столе», «На стол» (its widget goes onto the desk) or «Открыть»
// (its own window), and the chevron to its window with the tabs «Обзор · Доступ · Настройки · Версии». Below: what the
// apps do by themselves (schedules, delayed commands), «Пока не умеем» with «Научить», the tabs apps put into
// «Приложения», and what the home's other devices run. The table «Что умеет колонка» stands on the speaker's page.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, sessionStore } from '../api';
import type { CatalogEntry, HomeApp, HomeAppPlace, PackageKind, PackageView, PackagesView } from '../api';
import { useHomeDevices } from '../home-devices';
import { locale, tr } from '../i18n';
import { KAgent, KCharacter, KChevron, KPalette, KPlus, type KIcon } from '../kit/icons';
import { Button, ChipButton, Empty, IconButton, Note, Row, RowGroup, SearchField, Section, SkeletonRows, State, Tile, type Tone } from '../kit/parts';
import { panelSafeMode } from '../plugins/loader';
import { usePoll } from '../poll';
import { useLinkedItem, usePanel } from '../shell/context';
import { openCube } from '../shell/cube';
import { DeskWidget, onDesk, useDeskLayout, useWidgets } from '../shell/widgets';
import { appIconOf } from '../ui/app-icon';
import { BuiltinGlyph, hasBuiltinLogo } from '../ui/builtin-logos';
import { useMediaUrl } from '../ui/media';
import { Sheet } from '../ui/sheet';
import { onComputer } from '../voice-input';
import { CatalogEntrySheet, canManage, isInstalled, placeOf, useCatalog, useEngines, usePackageActions } from './catalog';
import { ConnectionsList } from './set/connections';
import { SetsSection } from './set/agent-sets';
import { InstalledPackageSheet, appSectionOf, scheduleWords, useClockSchedule, useLaterCommands } from './plugins';
import { isTimed } from './schedule';
import '../kit/areas/apps.css';

const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** What the list of apps shows: not a character, a theme or «Рецепты», each chosen or kept elsewhere. */
const isApp = (kind?: PackageKind | null): boolean => kind !== 'character' && kind !== 'theme' && kind !== 'recipes' && kind !== 'skill';

/** The glyph of what has no picture of its own: a character, a theme, an agent. */
const KIND_GLYPHS: Partial<Record<PackageKind, KIcon>> = { character: KCharacter, theme: KPalette, agent: KAgent };

/**
 * The tile of an app in a row (36 points, board `PcList`) or on a card of the catalog (`lg`, 40 points, white): its
 * picture, else the colour icon of a built-in app, else the icon of its window or widget in the panel, else the glyph of
 * its kind, else its first letter.
 */
export function AppTile({ id, title, image, kind, large }: { id: string; title: string; image?: string | null; kind?: PackageKind | null; large?: boolean }) {
    const src = useMediaUrl(image);
    const Glyph = appIconOf(id);
    const Kind = kind ? KIND_GLYPHS[kind] : undefined;
    return (
        <span class={`k-apps-tile${large ? ' is-lg' : ''}`} aria-hidden="true">
            {src ? <img src={src} alt="" /> : hasBuiltinLogo(id) ? <BuiltinGlyph id={id} size={large ? 26 : 23} /> : Glyph ? <Glyph size={18} /> : Kind ? <Kind size={18} /> : <span class="k-apps-tile-letter">{title.trim().slice(0, 1).toUpperCase()}</span>}
        </span>
    );
}

type Filter = 'all' | 'desk' | 'mine';

/** Made by the person: in the workshop or in the chat, not from the catalog or the build. */
const madeByYou = (entry: PackageView): boolean => (entry.origin ?? (entry.source === 'catalog' ? 'catalog' : 'user')) === 'user';

/** An app only for a computer: no speaker and no speaker's gateway among the places it runs. */
const elsewhere = (runs?: string[] | null): boolean => !!runs && runs.length > 0 && runs.every((place) => place === 'pc');

/** What is wrong with an app in one word, or null when it works: an error, a key it waits for, off. */
function trouble(entry: PackageView, station: boolean): { tone: Tone; text: string } | null {
    const runs = (entry.kind ?? 'plugin') === 'plugin' || entry.kind === 'app';
    // Только для компьютера, а стоит у центра на колонке (встроенные «Папки»): не ошибка — здесь ему просто не место
    // (проверка начисто 18.11, п. 10). Шлюз пишет «не работает здесь…» в `problem`; строка говорит, где оно работает.
    if (entry.problem && station && elsewhere(entry.runs)) return { tone: 'off', text: tr.catalog.kindApp };
    if (entry.problem) return { tone: 'danger', text: tr.plugins.stateProblem };
    if ((entry.waits?.length ?? 0) > 0) return { tone: 'warn', text: tr.core.waitsKey };
    if (runs && !entry.enabled) return { tone: 'off', text: tr.plugins.stateOff };
    if (runs && entry.state === 'error') return { tone: 'danger', text: tr.plugins.stateProblem };
    return null;
}

/** When a question was asked, for «Вы спрашивали вчера…»: today, yesterday or the date. */
function askedWhen(iso: string): string {
    const date = new Date(iso);
    if (date.toDateString() === new Date().toDateString()) return tr.apps.today;
    if (date.toDateString() === new Date(Date.now() - 86_400_000).toDateString()) return tr.apps.yesterday;
    return date.toLocaleDateString(locale(), { day: 'numeric', month: 'long' });
}

export function AppsList({ extra }: { extra: Array<{ key: string; title: string }> }) {
    const panel = usePanel();
    const t = tr.apps;
    const catalog = useCatalog();
    const engines = useEngines();
    const linked = useLinkedItem('skills', 'installed');
    const role = panel.role.role;
    const widgets = useWidgets(role, panel.health);
    const [layout, deskDo] = useDeskLayout(role);
    const later = useLaterCommands();
    const clock = useClockSchedule();
    const [installed, setInstalled] = useState<PackagesView | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [query, setQuery] = useState('');
    const [filter, setFilter] = useState<Filter>('all');
    const [updatingAll, setUpdatingAll] = useState(false);
    const admin = isAdmin();
    const viewing = can('connectors.view');

    const read = () =>
        api
            .packages()
            .then((view) => {
                setInstalled(view);
                setError(null);
            })
            .catch((e) => setError(problemOf(e)));
    useEffect(() => {
        if (viewing) void read();
    }, [panel.version]);
    const changed = () => {
        void catalog.reload();
        if (viewing) void read();
    };
    const actions = usePackageActions(changed);

    const entries = catalog.view?.packages ?? [];
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    const station = installed?.placement === 'station' || installed?.placement === 'stationServer';
    // Персонажи и темы — не приложения: их выбирают в «Персонаже» и в «Оформлении» (docs/plans/menu-scheme.md).
    // «Рецепты» are not one either: data the builders read, always on (docs/plans/widgets-apps.md, §3).
    const all = (installed?.packages ?? []).filter((entry) => isApp(entry.kind));
    const widgetsOf = (id: string): DeskWidget[] => widgets.filter((widget) => widget.plugin === `package.${id}`);
    const onDeskOf = (id: string): boolean => widgetsOf(id).some((widget) => onDesk(widget, layout));
    const asked = query.trim().toLowerCase();
    const listed = all.filter(
        (entry) =>
            (!asked || `${entry.title} ${entry.description ?? ''}`.toLowerCase().includes(asked)) &&
            (filter === 'all' || (filter === 'desk' ? onDeskOf(entry.id) : madeByYou(entry))),
    );
    const updates = all.filter((entry) => byId.get(entry.id)?.state === 'update');
    const waiting = all.map((entry) => byId.get(entry.id)).filter((entry): entry is CatalogEntry => !!entry?.waits);
    const manageable = updates.filter((entry) => canManage(entry.kind));
    const timed = all.filter(isTimed);
    const unsupported = !onComputer() && can('journal.view') ? panel.debug.unsupported : [];
    const opened = linked.item ? installed?.packages.find((entry) => entry.id === linked.item) : undefined;
    // Ссылка вела на ещё не поставленный пакет: его окно каталога.
    const linkedEntry = linked.item && installed && !opened ? byId.get(linked.item) : undefined;
    const browsing = !asked && filter === 'all';

    const updateAll = async () => {
        setUpdatingAll(true);
        try {
            for (const entry of manageable) await actions.update(entry.id, entry.title);
        } finally {
            setUpdatingAll(false);
        }
    };

    /** «на столе», «На стол», «Открыть» or what is wrong: the right end of an app's row. */
    const endOf = (entry: PackageView) => {
        const wrong = trouble(entry, station);
        if (wrong) return { value: <State tone={wrong.tone}>{wrong.text}</State> };
        if (onDeskOf(entry.id)) return { value: <State tone="ok">{t.onDesk}</State> };
        const widget = widgetsOf(entry.id)[0];
        if (widget) return { button: <Button aria-label={t.toDeskLabel(entry.title)} onClick={() => deskDo.add(widget.key)}>{t.toDesk}</Button> };
        const section = appSectionOf(entry.id);
        if (section) return { button: <Button onClick={() => panel.go(section)}>{tr.magicplace.open}</Button> };
        return {};
    };

    const noteOf = (id: string): preact.ComponentChildren => {
        const note = actions.notes[id];
        if (!note) return null;
        if (note.error) return <span class="k-apps-bad">{note.error}</span>;
        return note.warning ?? note.notice ?? null;
    };

    return (
        <>
            {/* «Сделать своё» (H1): the first row of «Мои», what the person wants made is said in the chat. */}
            {role !== 'helper' && (
                <Section group>
                    <Row
                        icon={
                            <Tile>
                                <KPlus size={16} />
                            </Tile>
                        }
                        title={t.makeOwn}
                        sub={tr.hub.makeOwnSub}
                        onClick={() => panel.go('chat', '')}
                    />
                </Section>
            )}
            <div class="k-apps-tools">
                <SearchField value={query} onInput={setQuery} placeholder={t.searchList} />
                <div class="k-chips" role="group" aria-label={t.filterGroup}>
                    {(['all', 'desk', 'mine'] as Filter[]).map((id) => (
                        <ChipButton key={id} filter selected={filter === id} onClick={() => setFilter(id)}>
                            {id === 'all' ? t.filterAll : id === 'desk' ? t.filterDesk : t.filterMine}
                        </ChipButton>
                    ))}
                </div>
            </div>

            {installed?.safeMode && <Note tone="warn">{t.safeMode}</Note>}
            {panelSafeMode() && <Note tone="warn">{tr.catalog.panelSafeMode}</Note>}
            {error && <Note tone="danger">{error}</Note>}

            {browsing && (updates.length > 0 || waiting.length > 0) && (
                <Section
                    title={t.updatesTitle(updates.length)}
                    aside={
                        manageable.length > 1 ? (
                            <Button size="sm" kind="accent" busy={updatingAll} disabled={updatingAll || Object.keys(actions.busy).length > 0} onClick={() => void updateAll()}>
                                {tr.magicplace.updateAll}
                            </Button>
                        ) : undefined
                    }
                    group
                >
                    {updates.map((entry) => {
                        const fresh = byId.get(entry.id);
                        return (
                            <Row
                                key={entry.id}
                                icon={<AppTile id={entry.id} title={entry.title} image={fresh?.preview?.image} kind={entry.kind} />}
                                title={entry.title}
                                sub={noteOf(entry.id) ?? t.updateLine(entry.version ?? null, fresh?.version ?? '')}
                                end={
                                    canManage(entry.kind) && (
                                        <Button kind="accent" busy={actions.busy[entry.id] === 'update'} disabled={!!actions.busy[entry.id]} onClick={() => void actions.update(entry.id, entry.title)}>
                                            {tr.magicplace.update}
                                        </Button>
                                    )
                                }
                            />
                        );
                    })}
                    {waiting.map((entry) => (
                        <Row key={`wait:${entry.id}`} icon={<AppTile id={entry.id} title={entry.title} image={entry.preview?.image} kind={entry.kind} />} title={entry.title} sub={t.waitsGateway(entry.waits ?? '')} />
                    ))}
                </Section>
            )}

            {viewing && (
                <Section title={tr.hub.mineApps}>
                    {!installed && !error && <SkeletonRows rows={4} icon label={tr.ui.loading} />}
                    {installed && all.length === 0 && (
                        <Empty title={t.nothingInstalled} text={t.nothingInstalledText} action={<Button kind="dark" onClick={() => openCube('catalog')}>{t.openCatalog}</Button>} />
                    )}
                    {installed && all.length > 0 && listed.length === 0 && <p class="k-sub k-apps-pad">{t.nothingFound}</p>}
                    {listed.length > 0 && (
                        <RowGroup>
                            {listed.map((entry) => {
                                const end = endOf(entry);
                                return (
                                    <Row
                                        key={entry.id}
                                        icon={<AppTile id={entry.id} title={entry.title} image={byId.get(entry.id)?.preview?.image} kind={entry.kind} />}
                                        title={entry.title}
                                        sub={noteOf(entry.id) ?? (entry.description ? <span class="k-apps-desc">{entry.description}</span> : placeOf(entry.kind, entry.runtime, entry.runs, entry.place))}
                                        value={end.value}
                                        end={
                                            <>
                                                {end.button}
                                                <IconButton kind="plain" size={16} icon={KChevron} label={t.openWindow(entry.title)} class="k-apps-chev" onClick={() => linked.open(entry.id)} />
                                            </>
                                        }
                                    />
                                );
                            })}
                        </RowGroup>
                    )}
                    {!admin && all.some((entry) => (entry.kind ?? 'plugin') === 'plugin') && <p class="k-small k-apps-pad">{tr.catalog.adminTurnsOn}</p>}
                </Section>
            )}

            {/* «Подключения» and «Наборы» (decision 10): the connected ones with their cards, and the home's sets. */}
            {browsing && viewing && role !== 'helper' && <ConnectionsList mine />}
            {browsing && can('settings.edit') && role !== 'helper' && <SetsSection />}

            {/* Always here, an empty one too (hand check 47: the owner looked for it and did not find it). The list itself
                is on «Время и расписание» of the settings. */}
            {browsing && (
                <Section title={t.selfTitle} group>
                    <Row
                        title={t.schedules}
                        sub={<SchedulesLine apps={timed} later={later.commands.length} timers={clock.lines.length} offer={clock.offers[0]?.title} />}
                        onClick={() => panel.go('settings', 'time')}
                        label={t.schedulesOpen}
                    />
                </Section>
            )}

            {browsing && unsupported.length > 0 && (
                <Section title={tr.skills.unsupportedTitle} group>
                    {unsupported.slice(0, 5).map((entry) => (
                        <Row
                            key={entry.at + entry.text}
                            title={`«${entry.text}»`}
                            sub={t.askedNobody(askedWhen(entry.at))}
                            end={
                                admin && (
                                    <Button kind="dark" onClick={() => panel.go('skills', 'workshop', undefined, { new: 'plugin', teach: entry.text })}>
                                        {tr.skills.teach}
                                    </Button>
                                )
                            }
                        />
                    ))}
                </Section>
            )}

            {browsing && extra.length > 0 && (
                <Section title={tr.skills.fromApps} group>
                    {extra.map((entry) => (
                        <Row key={entry.key} title={entry.title} sub={tr.skills.placeFromApp} onClick={() => panel.go('skills', entry.key)} />
                    ))}
                </Section>
            )}

            {browsing && can('station.view') && <OtherDevices />}

            {opened && (
                <InstalledPackageSheet
                    entry={opened}
                    onClose={linked.close}
                    onChanged={changed}
                    update={
                        byId.get(opened.id)?.state === 'update' && canManage(byId.get(opened.id)?.kind)
                            ? { busy: actions.busy[opened.id] === 'update', run: () => void actions.update(opened.id, byId.get(opened.id)?.title ?? opened.id) }
                            : undefined
                    }
                    onRemove={(entry) =>
                        void actions.remove(entry.id, entry.title, entry.kind).then((removed) => {
                            if (removed) linked.close();
                        })
                    }
                />
            )}
            {linkedEntry && (
                <CatalogEntrySheet
                    entry={linkedEntry}
                    actions={actions}
                    engines={engines}
                    all={catalog.view?.packages}
                    onClose={linked.close}
                    open={linkedEntry.kind === 'character' && isInstalled(linkedEntry) ? { label: tr.catalog.openCharacter, go: () => panel.go('character', 'characters', linkedEntry.id) } : null}
                />
            )}
        </>
    );
}

/**
 * The line under «Расписания»: what the first timed app does and when («Погода: прогноз на день, каждый день в 07:30»),
 * how many apps keep schedules, the delayed commands, the clock's own tasks and a task offered.
 */
function SchedulesLine({ apps, later, timers, offer }: { apps: PackageView[]; later: number; timers: number; offer?: string }) {
    const t = tr.apps;
    const panel = usePanel();
    const first = apps[0];
    const [line, setLine] = useState<string | null>(null);
    useEffect(() => {
        setLine(null);
        if (!first) return;
        let alive = true;
        api.packageSchedule(first.id)
            .then((view) => {
                const job = view.jobs.find((entry) => !entry.paused) ?? view.jobs[0];
                if (alive && job) setLine(t.scheduleOf(first.title, job.title.toLowerCase(), scheduleWords(job.spec)));
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [first?.id, panel.version]);
    const parts = [
        apps.length > 1 ? t.schedulesApps(apps.length) : apps.length === 1 ? (line ?? t.schedulesApps(1)) : null,
        later > 0 ? t.laterCount(later) : null,
        timers > 0 ? t.clockCount(timers) : null,
        offer && apps.length === 0 && later === 0 && timers === 0 ? t.offerOne(offer) : null,
    ].filter(Boolean);
    return <>{parts.length ? parts.join(' ') : t.schedulesNone}</>;
}

/**
 * «На других устройствах дома» (docs/plans/home-and-devices.md, этап 5а): what the home's Turbos run, by device; a
 * device that sleeps says so.
 */
function OtherDevices() {
    const panel = usePanel();
    const { view } = useHomeDevices();
    const [answer, setAnswer] = useState<{ apps: HomeApp[]; places: HomeAppPlace[] } | null>(null);
    const [error, setError] = useState<string | null>(null);
    usePoll({
        on: can('station.view'),
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api.homeApps(signal).then(
                (next) => {
                    if (signal.aborted) return;
                    setAnswer(next);
                    setError(null);
                },
                (e) => !signal.aborted && setError(problemOf(e)),
            ),
    });
    const centre = view?.centre;
    const others = (answer?.places ?? []).filter((place) => place.device !== centre);
    if (others.length === 0) return error ? <Note tone="danger">{error}</Note> : null;
    return (
        <>
            {others.map((place) => {
                const apps = (answer?.apps ?? []).filter((app) => app.place.device === place.device && isApp(app.kind));
                return (
                    <Section key={place.device} title={tr.apps.onDevice(place.name)} group>
                        {!place.reached ? (
                            <Row title={place.name} sub={tr.devices.placeAway(place.name, place.why ?? tr.devices.stateOffline)} />
                        ) : (
                            apps.map((app) => (
                                <Row
                                    key={`${place.device}:${app.id}`}
                                    icon={<AppTile id={app.id} title={app.title} kind={app.kind} />}
                                    title={app.title}
                                    sub={app.version ?? undefined}
                                    value={<State tone={app.enabled ? 'ok' : 'off'}>{app.enabled ? tr.plugins.stateOn : tr.plugins.stateOff}</State>}
                                />
                            ))
                        )}
                    </Section>
                );
            })}
        </>
    );
}
