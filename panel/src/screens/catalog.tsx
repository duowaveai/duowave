// Пакеты и общий каталог: «Приложения» → «Список» показывает, что стоит (screens/apps-list.tsx); сам каталог — магазин
// (magicplace/*, docs/plans/magicplace.md; в пульте он «Каталог», имя MagicPlace осталось у сайта), «Персонаж» →
// «Персонажи» — он же, отфильтрованный по виду character. Хуки, метки и «Свои источники» — отсюда, общие для них;
// страница пакета — apppage/. Каталог сам ничего не ставит и не обновляет: только кнопка человека с правом на этот вид
// (шлюз всё равно проверяет каждое действие сам).

import { useEffect, useState } from 'preact/hooks';

import { ApiError, CatalogEntry, CatalogPlace, CatalogSource, CatalogView, PackageKind, VoiceLabEngine, api, can, installApi, problemOf, sessionStore } from '../api';
import { tr } from '../i18n';
import { soonAsked } from '../magicplace/runs';
import { KApps } from '../kit/icons';
import { Button, Chip, Input } from '../kit/parts';
import { usePanel } from '../shell/context';
import { timeAgo } from '../time';
import { CardNote } from '../ui/cards';
import { useMediaUrl } from '../ui/media';
import { needsSize } from '../ui/needs';
import { WinRow, WinSection } from '../ui/sheet';
import { ask } from '../ui/confirm';
import '../kit/areas/apps.css';

/**
 * Вид пакета одним словом — на метке. Людям — не «плагин» и «приложение», а где оно работает (docs/ARCHITECTURE.md, «Как
 * называем и где работает»): плагин — в шлюзе, приложение со своей программой — на компьютере.
 */
export const KIND_TITLES: Record<PackageKind, string> = {
    get character() {
        return tr.catalog.kindCharacter;
    },
    get plugin() {
        return tr.catalog.kindPlugin;
    },
    get app() {
        return tr.catalog.kindApp;
    },
    get theme() {
        return tr.catalog.kindTheme;
    },
    get agent() {
        return tr.catalog.kindAgent;
    },
    get recipes() {
        return tr.catalog.kindRecipes;
    },
    get skill() {
        return tr.catalog.kindSkill;
    },
    get set() {
        return tr.catalog.kindSet;
    },
};

/** Работает только на колонке: в `runs` нет компьютера (AirPlay). Без `runs` — не знаем, считаем как раньше. */
export function onStationOnly(runs?: string[] | null): boolean {
    return !!runs && runs.length > 0 && !runs.includes('pc');
}

/**
 * Где работает приложение — словами для людей: «в шлюзе», «на компьютере», «на колонке» (приложение только для
 * колонки, AirPlay, или и для колонки, и для компьютера на шлюзе колонки — `place` от шлюза), «в сети» (MCP);
 * персонаж и тема — как есть.
 */
export function placeOf(
    kind: PackageKind | null | undefined,
    runtime?: string | null,
    runs?: string[] | null,
    place?: CatalogPlace | null,
): string {
    if (runtime === 'mcp') return tr.catalog.placeNetwork;
    const station = place ? place === 'station' : onStationOnly(runs);
    if ((runtime === 'process' || kind === 'app') && station) return tr.catalog.kindAppStation;
    if (runtime === 'process' || kind === 'app') return tr.catalog.kindApp;
    return KIND_TITLES[kind ?? 'plugin'] ?? tr.catalog.kindPlugin;
}

/** Может ли этот вход ставить и удалять пакеты такого вида: персонажа — с правом на характер, тему — на настройки, код — администратор. */
export function canManage(kind?: PackageKind | null): boolean {
    if (kind === 'character') return can('persona.edit');
    if (kind === 'theme' || kind === 'agent' || kind === 'set') return can('settings.edit');
    return can('plugins.manage') && sessionStore.get()?.role === 'admin';
}

/** Стоит ли пакет каталога здесь. */
export const isInstalled = (entry: CatalogEntry): boolean => !!entry.installed || entry.state === 'installed' || entry.state === 'update';

/** Можно ли его поставить: не пойдёт здесь и плагины без подписи — нет (серым, с причиной). */
export const isBlocked = (entry: CatalogEntry): boolean => entry.state === 'incompatible' || entry.state === 'needsSignature';

/** Как скоро спросить каталог снова, пока его картинки докачиваются. */
const PREVIEWS_AGAIN_MS = 3000;

export interface CatalogState {
    view: CatalogView | null;
    /** Шлюз без каталога (постарше): экраны показывают только то, что стоит. */
    absent: boolean;
    error: string | null;
    refreshing: boolean;
    /** Перечитать; refresh — скачать ленту заново, не дожидаясь шести часов. */
    reload: (refresh?: boolean) => Promise<void>;
    setView: (view: CatalogView) => void;
}

/**
 * Каталог пакетов с состоянием каждого; перечитывается, когда шлюз говорит о переменах (packages.changed). `station` —
 * каталог центра дома через проход помощника (первые шаги на компьютере-помощнике, п. 46).
 */
export function useCatalog(station?: string): CatalogState {
    const panel = usePanel();
    const api = installApi(station);
    const [view, setView] = useState<CatalogView | null>(null);
    const [absent, setAbsent] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [refreshing, setRefreshing] = useState(false);

    const reload = async (refresh = false): Promise<void> => {
        if (refresh) setRefreshing(true);
        try {
            setView(await api.packagesCatalog(refresh));
            setError(null);
        } catch (e) {
            if (e instanceof ApiError && (e.status === 404 || e.status === 501)) setAbsent(true);
            else setError(problemOf(e));
        } finally {
            if (refresh) setRefreshing(false);
        }
    };
    useEffect(() => {
        if (!absent) void reload();
    }, [panel.version, station]);
    // Картинки и звуки ещё идут (шлюз отдал список, не дождавшись их): перечитать, пока идут, — они появятся на плитках.
    useEffect(() => {
        if (!view?.previewsComing || absent) return;
        const timer = setTimeout(() => void reload(), PREVIEWS_AGAIN_MS);
        return () => clearTimeout(timer);
    }, [view]);
    return { view, absent, error, refreshing, reload, setView };
}

/**
 * Модели голоса этого компьютера: стоит ли модель, что нужна пакету, — тогда «нужна модель» на плитке не пишется.
 * Шлюз на колонке моделей не ставит (501): тогда не знаем — и метку не ставим, окно пакета скажет само.
 */
export function useEngines(): Record<string, VoiceLabEngine['status']> | null {
    const [engines, setEngines] = useState<Record<string, VoiceLabEngine['status']> | null>(null);
    useEffect(() => {
        let alive = true;
        void api
            .voiceLab()
            .then((lab) => alive && setEngines(Object.fromEntries(lab.engines.map((engine) => [engine.id, engine.status]))))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    return engines;
}

/** Модель, нужная пакету, которой здесь нет (или null): для метки «нужна модель · 4 ГБ». */
export function missingEngine(entry: CatalogEntry, engines: Record<string, VoiceLabEngine['status']> | null) {
    if (!engines) return null;
    return (entry.needs ?? []).find((need) => need.kind === 'engine' && engines[need.id] && engines[need.id] !== 'ready') ?? null;
}

/** Метки пакета каталога: откуда он (дополнительная лента — её название), что с ним здесь. */
export function entryPills(entry: CatalogEntry, engines: Record<string, VoiceLabEngine['status']> | null): Array<{ text: string; cls: string }> {
    const pills: Array<{ text: string; cls: string }> = [];
    // Свой источник — заметно: его пакеты никто не проверял.
    if (entry.own) pills.push({ text: `${tr.catalog.pillOwnSource} · ${entry.source ?? ''}`.trim(), cls: 'pill-yandex' });
    else if (entry.source) pills.push({ text: entry.source, cls: 'pill-off' });
    if (entry.signed) pills.push({ text: tr.catalog.pillSigned, cls: 'pill-own' });
    if (entry.state === 'update') pills.push({ text: tr.catalog.pillNewVersion, cls: 'pill-agent' });
    else if (isInstalled(entry)) pills.push({ text: tr.catalog.pillInstalled, cls: 'pill-off' });
    if (entry.state === 'incompatible') pills.push({ text: tr.catalog.pillIncompatible, cls: 'pill-off' });
    if (entry.state === 'needsSignature') pills.push({ text: tr.catalog.pillNeedsSignature, cls: 'pill-off' });
    if (entry.verified === false) pills.push({ text: tr.catalog.pillUnverified, cls: 'pill-off' });
    const missing = !isInstalled(entry) && !isBlocked(entry) ? missingEngine(entry, engines) : null;
    if (missing) {
        const size = needsSize(missing);
        pills.push({ text: size ? tr.catalog.pillNeedsModelSize(size) : tr.catalog.pillNeedsModel, cls: 'pill-yandex' });
    }
    return pills;
}

/** Права на шине (`call:system/mic`, `see:files/*`): они стоят на странице приложения, и нажатие «Установить» — «да» на них. */
export function busRights(entry: CatalogEntry): string[] {
    return (entry.permissions ?? []).filter((right) => /^(see|listen|call|edit):/.test(right));
}

export interface PackageActions {
    busy: Record<string, string>;
    notes: Record<string, CardNote>;
    /** Включить поставленное, но выключенное приложение. */
    switchOn: (entry: CatalogEntry) => Promise<boolean>;
    remove: (id: string, title: string, kind?: PackageKind | null) => Promise<boolean>;
}

/**
 * Включить и удалить: у каждого пакета своя занятость и свой итог; после — перечитать экран. Установка и обновление идут
 * сами по себе, без окна (magicplace/runs.ts). `station` — у центра дома через проход помощника (п. 46).
 */
export function usePackageActions(onChanged: () => void, station?: string): PackageActions {
    const api = installApi(station);
    const [busy, setBusy] = useState<Record<string, string>>({});
    const [notes, setNotes] = useState<Record<string, CardNote>>({});
    const run = async <T,>(id: string, what: string, action: () => Promise<T>, done: string | ((result: T) => string)): Promise<boolean> => {
        const say = (note: CardNote) => setNotes((all) => ({ ...all, [id]: note }));
        setBusy((all) => ({ ...all, [id]: what }));
        say({});
        try {
            const result = await action();
            say({ notice: typeof done === 'string' ? done : done(result) });
            return true;
        } catch (e) {
            say({ error: problemOf(e) });
            return false;
        } finally {
            setBusy((all) => {
                const next = { ...all };
                delete next[id];
                return next;
            });
            onChanged();
        }
    };
    return {
        busy,
        notes,
        switchOn: async (entry) => {
            const done = await run(entry.id, 'on', () => api.enablePackage(entry.id), tr.catalog.switchedOnNote);
            if (done) soonAsked();
            return done;
        },
        remove: async (id, title, kind) => {
            const what = kind === 'character' ? tr.catalog.removeCharacterWhat : tr.catalog.removeWhat;
            if (!(await ask({ title: tr.catalog.removeTitle(title), text: tr.catalog.removeText(what), ok: tr.catalog.remove, danger: true })))
                return false;
            // Карточка агента: шлюз говорит, из каких рабочих папок агент ушёл.
            const done = await run(id, 'remove', () => api.removePackage(id), (result) => result?.said ?? tr.catalog.removedNote);
            if (done) await removePairs(id, (other) => run(other.id, 'remove', () => api.removePackage(other.id), tr.catalog.removedNote), api);
            return done;
        },
    };
}

/** Каталог сейчас: пара удалённого смотрится в нём. Каталог того, у кого удаляли (`at` — у центра дома через проход,
 *  п. 46), а не этого пульта: иначе пару удаляли по чужому каталогу (20.11). */
async function catalogNow(at: CatalogApi): Promise<CatalogEntry[]> {
    try {
        return (await at.packagesCatalog()).packages;
    } catch {
        return [];
    }
}

/** Чей каталог смотрят пары: `installApi(station)`. */
type CatalogApi = Pick<ReturnType<typeof installApi>, 'packagesCatalog'>;

/** Удалили один из пары — спросить про другой, если он стоит: сам по себе он может быть и не нужен. */
async function removePairs(id: string, remove: (other: CatalogEntry) => Promise<boolean>, at: CatalogApi) {
    const all = await catalogNow(at);
    const removed = all.find((item) => item.id === id);
    for (const pair of removed?.companions ?? []) {
        const other = all.find((item) => item.id === pair.id);
        if (!other || !isInstalled(other) || !canManage(other.kind)) continue;
        const yes = await ask({
            title: tr.catalog.pairRemoveTitle(other.title),
            text: tr.catalog.pairRemoveText,
            ok: tr.catalog.remove,
            cancel: tr.catalog.pairLater,
            danger: true,
        });
        if (yes) await remove(other);
    }
}

/** Картинка превью пакета во всю свою рамку (плитка строки, круг окна), без неё — значок приложения. */
export function PackageThumb({ url }: { url?: string | null }) {
    const src = useMediaUrl(url);
    return src ? <img class="k-apps-thumb" src={src} alt="" /> : <KApps size={20} />;
}

/** Итог последнего нажатия под пакетом. */
export function NoteLine({ note }: { note?: CardNote }) {
    if (!note) return null;
    return (
        <>
            {note.notice && <span class="k-small k-apps-said">{note.notice}</span>}
            {note.warning && (
                <span class="k-small k-apps-said is-warn" role="status">
                    {note.warning}
                </span>
            )}
            {note.error && (
                <span class="k-small k-apps-said k-apps-bad" role="alert">
                    {note.error}
                </span>
            )}
        </>
    );
}

/** Что сказать о самом каталоге: не настроен, выключен, без сети, когда скачан. */
export function catalogStatus(catalog: CatalogState): { text: string; tone: 'meta' | 'warning' } | null {
    const view = catalog.view;
    if (catalog.absent) return { text: tr.catalog.statusAbsent, tone: 'meta' };
    if (catalog.error && !view) return { text: tr.catalog.statusError(catalog.error), tone: 'warning' };
    if (!view) return null;
    if (!view.configured) return { text: tr.catalog.statusNotConfigured, tone: 'meta' };
    if (!view.enabled) return { text: tr.catalog.statusDisabled, tone: 'meta' };
    if (view.offline) return { text: tr.catalog.statusOffline, tone: 'warning' };
    if (view.problem) return { text: view.problem, tone: 'warning' };
    return null;
}

/** Показывать ли пакеты каталога, которых здесь нет: без сети и с выключенным каталогом — нет (поставить их нельзя). */
export function catalogOpen(view: CatalogView | null): boolean {
    return !!view && view.configured && view.enabled && !view.offline;
}

/** Строки о дополнительных лентах, которые сейчас не прочитались; пока каталог закрыт — о нём уже сказано, их нет. О своих источниках говорит их блок. */
export function feedLines(view: CatalogView | null): string[] {
    if (!catalogOpen(view)) return [];
    return (view?.feeds ?? [])
        .filter((feed) => !feed.own && (feed.offline || feed.problem))
        .map((feed) =>
            feed.offline || !feed.problem
                ? tr.catalog.feedOffline(feed.title, feed.count > 0)
                : feed.problem,
        );
}

/** Сколько своих источников можно добавить — столько же держит шлюз. */
const MAX_SOURCES = 4;

/** Что сказать о своём источнике одной строкой. */
function sourceLine(feed: CatalogSource): { text: string; warning: boolean } {
    if (feed.closed) return { text: tr.catalog.sourceClosed, warning: true };
    if (feed.offline) return { text: tr.catalog.sourceOffline(feed.count > 0), warning: true };
    if (feed.problem) return { text: feed.problem, warning: true };
    const count = tr.catalog.sourceCount(feed.count);
    return { text: feed.fetchedAt ? tr.catalog.sourceFetched(count, timeAgo(feed.fetchedAt)) : count, warning: false };
}

/**
 * «Свои источники»: ленты пакетов, добавленные здесь по ссылке (её дают лично — показать персонажа, проверить пакет).
 * Их пакеты никто не проверял: сначала предупреждение, ставятся только персонажи и темы. Только администратор.
 */
export function OwnSources({ view, onView }: { view: CatalogView | null; onView: (view: CatalogView) => void }) {
    const [link, setLink] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const own = (view?.feeds ?? []).filter((feed) => feed.own);
    const full = own.length >= MAX_SOURCES;

    const add = async () => {
        const url = link.trim();
        let host: string;
        try {
            host = new URL(url).host;
        } catch {
            setError(tr.catalog.notALink);
            return;
        }
        const yes = await ask({
            title: tr.catalog.addSourceTitle(host),
            text: tr.catalog.addSourceText,
            ok: tr.catalog.add,
            danger: true,
        });
        if (!yes) return;
        setBusy('add');
        setError(null);
        try {
            onView(await api.addPackageSource(url));
            setLink('');
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    const remove = async (feed: CatalogSource) => {
        const yes = await ask({
            title: tr.catalog.removeSourceTitle(feed.title),
            text: tr.catalog.removeSourceText,
            ok: tr.catalog.removeSource,
            danger: true,
        });
        if (!yes) return;
        setBusy(feed.url);
        setError(null);
        try {
            onView(await api.removePackageSource(feed.url));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    return (
        <WinSection title={tr.catalog.ownSources}>
            <p class="k-small k-apps-pad">{tr.catalog.ownSourcesNote}</p>
            {own.length > 0 && (
                <div class="k-group">
                    {own.map((feed) => {
                        const line = sourceLine(feed);
                        return (
                            <WinRow
                                key={feed.url}
                                title={feed.title}
                                sub={
                                    <>
                                        <span class="k-apps-url">{feed.url}</span>
                                        <span class={line.warning ? 'k-apps-warn' : undefined} role={line.warning ? 'status' : undefined}>
                                            {line.text}
                                        </span>
                                    </>
                                }
                            >
                                <Chip tone="warn">{tr.catalog.pillUnverified}</Chip>
                                <Button size="sm" busy={busy === feed.url} disabled={busy !== null} onClick={() => void remove(feed)}>
                                    {tr.catalog.removeSource}
                                </Button>
                            </WinRow>
                        );
                    })}
                </div>
            )}
            {full ? (
                <p class="k-small k-apps-pad">{tr.catalog.sourcesFull(MAX_SOURCES)}</p>
            ) : (
                <form
                    class="k-apps-inline-form"
                    // Enter в поле сам нажимает «Добавить» (кнопка формы): здесь — только не перезагрузить страницу,
                    // иначе предупреждение всплывало дважды.
                    onSubmit={(e) => e.preventDefault()}
                >
                    <Input
                        type="url"
                        inputMode="url"
                        autocomplete="off"
                        aria-label={tr.catalog.sourceLinkLabel}
                        placeholder="https://…/catalog.json"
                        value={link}
                        onInput={(e) => {
                            setLink((e.target as HTMLInputElement).value);
                            setError(null);
                        }}
                    />
                    <Button type="submit" busy={busy === 'add'} disabled={!link.trim() || busy !== null} onClick={() => void add()}>
                        {tr.catalog.add}
                    </Button>
                </form>
            )}
            {error && (
                <p class="k-small k-apps-bad k-apps-pad" role="alert">
                    {error}
                </p>
            )}
        </WinSection>
    );
}
