// «Папки» (docs/plans/shared-folders.md): домашняя папка DuoWave — `~/DuoWave` в приложении, обычная папка в Finder.
// Голос, агент и приложения видят только её: Photos, Documents, Videos, Downloads, Pictures; музыку и сказки дома
// (Music, Stories); проекты (Projects); и Connected — флешку или папку с диска, подключённые по желанию человека (ссылкой: всё остаётся на месте). Здесь
// видно, что в каждой папке, кто её видит и что из неё уходит из дома; администратор меняет галочки, подключает и
// отключает. Голосом по папкам ходит приложение «Папки». Фото, видео и звук открываются в просмотрщике пульта — тем же
// движком показа, что у окон приложений и карточек (gateway/media, media/viewer.tsx): миниатюры фото и кадры видео
// шлюз делает сам, длительность читает из заголовка файла.

import { useEffect, useRef, useState } from 'preact/hooks';

import { recalled, remember } from '../shell/memory';

import { FolderItem, FolderPage, FolderRole, FolderRule, FolderView, FoldersView, MediaLink, api, can, problemOf } from '../api';
import { formatList, formatNumber, tr } from '../i18n';
import { foldersChanged, useFoldersVersion } from '../folders/state';
import { folderTitle } from '../folders/title';
import { IconChevronLeft, IconChevronRight, IconFolder, IconMusic, IconPlay } from '../icons';
import { clock, folderLinks, mediaSrc } from '../media/links';
import { openMedia } from '../media/viewer';
import { shareFrom } from '../frame/share';
import { usePanel, useSectionTab } from '../shell/context';
import { Action } from '../ui/cards';
import { ask } from '../ui/confirm';
import { Switch } from '../ui/switch';
import { FolderOffers } from './folder-offers';
import './folders.css';

const groups = (): Array<{ kind: FolderView['kind']; title: string; empty?: string }> => [
    { kind: 'home', title: tr.folders.groupHome },
    { kind: 'content', title: tr.folders.groupContent },
    { kind: 'attached', title: tr.folders.groupAttached, empty: tr.folders.groupAttachedEmpty },
    { kind: 'project', title: tr.folders.groupProject },
];

const roleTitles = (): Record<FolderRole, string> => ({ admin: tr.folders.roleAdmin, member: tr.folders.roleMember, guest: tr.folders.roleGuest });

/** The section's tab while no folder is open (a folder's tab is its address, files/…). */
const LIST = 'list';

/** Размер словами: «18 ГБ», «340 КБ». */
function sizeWords(bytes: number): string {
    const units = tr.folders.sizeUnits;
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit += 1;
    }
    return `${value >= 10 || unit === 0 ? Math.round(value) : formatNumber(value, { maximumFractionDigits: 1 })} ${units[unit]}`;
}

/** Кто видит папку словами: «вы и семья». */
function rolesWords(roles: FolderRole[]): string {
    const titles = roleTitles();
    return formatList((['admin', 'member', 'guest'] as FolderRole[]).filter((role) => role === 'admin' || roles.includes(role)).map((role) => titles[role]));
}

/** Память пульта о «Папках»: открытая папка и путь внутри неё. */
interface FoldersMemory {
    opened?: string;
    at?: string;
}
const MEMORY = 'folders';

export function FoldersSection() {
    const version = useFoldersVersion();
    const [view, setView] = useState<FoldersView | null>(null);
    const [error, setError] = useState<string | null>(null);
    // The list is a tab of its own: an empty tab is never remembered (app.tsx settle), so «назад» to '' kept the card open.
    // Which folder was open is remembered for the person on the gateway (shell/memory.ts): the phone opens where the
    // computer left off (docs/plans/menu-scheme.md).
    const [opened, setOpened] = useSectionTab<string>('folders', recalled<FoldersMemory>(MEMORY)?.opened ?? LIST);
    useEffect(() => {
        const kept = recalled<FoldersMemory>(MEMORY);
        if (kept?.opened !== opened) remember(MEMORY, opened === LIST ? undefined : { opened, at: opened });
    }, [opened]);
    useEffect(() => {
        let alive = true;
        api.folders()
            .then((next) => {
                if (!alive) return;
                setView(next);
                setError(null);
            })
            .catch((e) => alive && setError(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [version]);
    if (error && !view)
        return (
            <section class="card glass" role="alert">
                <p class="t-meta m-0">{tr.folders.loadError(error)}</p>
            </section>
        );
    if (!view) return null;
    const folder = view.folders.find((entry) => entry.address === opened);
    if (folder) return <FolderCard view={view} folder={folder} onBack={() => setOpened(LIST)} />;
    return <FoldersList view={view} onOpen={setOpened} />;
}

function FoldersList({ view, onOpen }: { view: FoldersView; onOpen: (address: string) => void }) {
    const admin = can('plugins.manage');
    return (
        <div class="folders-page">
            <section class="card glass card-list" aria-labelledby="folders-h">
                <div class="section-head">
                    <h2 id="folders-h" class="t-title-xs m-0">
                        {tr.folders.homeTitle}
                    </h2>
                </div>
                <p class="t-caption m-0 mb-8">
                    {view.visible
                        ? tr.folders.homeVisible
                        : tr.folders.homeHidden}
                    {view.home ? ` ${view.home}` : ''}
                </p>
                {/* Папки Турбо — тоже папки дома: на хабе-колонке их файлы видны внутри папок, а сказано об этом не было
                    (находка 12 проверки шага 11). */}
                {view.turbo && <p class="t-caption m-0 mb-8">{tr.folders.alsoAtTurbo(view.turbo)}</p>}
                <div class="flex flex-wrap gap-8">
                    {view.local && view.folders[0] && <Action label={tr.folders.revealInFinder} onClick={() => void api.folderReveal(view.folders[0].address).catch(() => {})} />}
                </div>
            </section>
            <FolderOffers offers={view.offers} />
            {admin && view.attach && <AttachCard view={view} />}
            {admin && view.notes && view.notes.length > 0 && (
                <section class="card glass" role="status">
                    {view.notes.map((note) => (
                        <p key={note} class="t-caption m-0">
                            {note}
                        </p>
                    ))}
                </section>
            )}
            {groups().map((group) => {
                const folders = view.folders.filter((entry) => entry.kind === group.kind);
                if (folders.length === 0 && !group.empty) return null;
                return (
                    <section key={group.kind} class="card glass card-list" aria-label={group.title}>
                        <div class="section-head">
                            <h2 class="t-title-xs m-0">{group.title}</h2>
                        </div>
                        {folders.length === 0 && <p class="t-caption m-0">{group.empty}</p>}
                        <div class="w-rows">
                            {folders.map((folder) => (
                                <button key={folder.address} class="w-row w-row-btn" onClick={() => onOpen(folder.address)}>
                                    <span class="folders-icon" aria-hidden="true">
                                        <IconFolder size={18} />
                                    </span>
                                    <span class="flex-1 min-w-0 flex flex-col">
                                        <span class="w-text">{folderTitle(folder.address)}</span>
                                        <span class="w-cap">
                                            {folder.here ? tr.folders.seenBy(rolesWords(folder.rule.roles)) : tr.folders.notHere}
                                            {folder.apps && folder.apps.length > 0
                                                ? ` · ${tr.folders.appsCount(folder.apps.length)}`
                                                : ''}
                                        </span>
                                    </span>
                                    <IconChevronRight size={16} />
                                </button>
                            ))}
                        </div>
                    </section>
                );
            })}
        </div>
    );
}

/** «Подключить папку…»: окно выбора в приложении DuoWave; в браузере на этом компьютере — путь словами. */
function AttachCard({ view }: { view: FoldersView }) {
    const [path, setPath] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const run = async (action: () => Promise<unknown>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await action();
            setPath('');
            foldersChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <section class="card glass" aria-labelledby="attach-h">
            <h2 id="attach-h" class="t-title-xs m-0 mb-8">
                {tr.folders.attachTitle}
            </h2>
            <p class="t-caption m-0 mb-8">
                {tr.folders.attachNote}
            </p>
            {!view.local ? (
                <p class="t-caption m-0">{tr.folders.attachOnlyOnComputer}</p>
            ) : view.pick ? (
                <Action label={tr.folders.pickFolder} busy={busy} onClick={() => void run(() => api.folderPick())} />
            ) : (
                <form
                    class="flex flex-wrap gap-8"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (path.trim()) void run(() => api.folderAttach(path.trim()));
                    }}
                >
                    <input class="field flex-1" placeholder={tr.folders.pathPlaceholder} value={path} onInput={(e) => setPath((e.target as HTMLInputElement).value)} aria-label={tr.folders.pathLabel} />
                    <Action label={tr.folders.attach} busy={busy} disabled={!path.trim()} onClick={() => path.trim() && void run(() => api.folderAttach(path.trim()))} />
                </form>
            )}
            {error && (
                <p class="t-caption c-dot-offline m-0 mt-8" role="alert">
                    {error}
                </p>
            )}
        </section>
    );
}

function FolderCard({ view, folder, onBack }: { view: FoldersView; folder: FolderView; onBack: () => void }) {
    const admin = can('plugins.manage');
    const [size, setSize] = useState<{ files: number; bytes: number; partial: boolean } | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    // A folder opens at its top, not where the list was scrolled to.
    const top = useRef<HTMLButtonElement>(null);
    useEffect(() => top.current?.scrollIntoView({ block: 'start' }), [folder.address]);
    useEffect(() => {
        if (!admin || !folder.here) return;
        let alive = true;
        api.folderSize(folder.address)
            .then((counted) => alive && setSize(counted))
            .catch(() => {});
        return () => {
            alive = false;
        };
    }, [folder.address, folder.here]);
    const rule = folder.rule;
    const change = async (patch: Parameters<typeof api.folderRule>[1]): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await api.folderRule(folder.address, patch);
            foldersChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const toggleRole = (role: FolderRole, on: boolean) => {
        const roles = new Set<FolderRole>(rule.roles);
        if (on) roles.add(role);
        else roles.delete(role);
        void change({ roles: [...roles] });
    };
    const detach = async () => {
        if (!(await ask({ title: tr.folders.detachTitle(folder.name), text: tr.folders.detachText, ok: tr.folders.detach }))) return;
        setBusy(true);
        try {
            await api.folderDetach(folder.name);
            foldersChanged();
            onBack();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <>
            <button ref={top} class="deeper-back" onClick={onBack}>
                <IconChevronLeft size={16} />
                {tr.folders.back}
            </button>
            <section class="card glass" aria-labelledby="folder-h">
                <h2 id="folder-h" class="t-title-xs m-0">
                    {folderTitle(folder.address)}
                </h2>
                <p class="t-caption m-0 mb-8">
                    {folder.here ? (folder.path ?? folder.address) : tr.folders.folderGone}
                    {size ? tr.folders.sizeLine(size.files, sizeWords(size.bytes), size.partial) : ''}
                </p>
                <div class="flex flex-wrap gap-8">
                    {view.local && folder.here && <Action label={tr.folders.revealInFinder} onClick={() => void api.folderReveal(folder.address).catch((e) => setError(problemOf(e)))} />}
                    {admin && folder.kind === 'attached' && <Action label={tr.folders.detach} disabled={busy} onClick={() => void detach()} />}
                </div>
                {error && (
                    <p class="t-caption c-dot-offline m-0 mt-8" role="alert">
                        {error}
                    </p>
                )}
            </section>
            {admin && (
                <section class="card glass" aria-label={tr.folders.visibilityLabel}>
                    <h3 class="t-title-xs m-0 mb-8">{tr.folders.whoSees}</h3>
                    <Tick label={tr.folders.tickFamily} on={rule.roles.includes('member')} disabled={busy} onChange={(on) => toggleRole('member', on)} />
                    <Tick label={tr.folders.tickGuests} on={rule.roles.includes('guest')} disabled={busy} onChange={(on) => toggleRole('guest', on)} />
                    {folder.kind === 'attached' && (
                        <>
                            <h3 class="t-title-xs m-0 mt-8 mb-8">{tr.folders.attachedTitle}</h3>
                            <Tick label={tr.folders.tickWrite} on={rule.write} disabled={busy} onChange={(on) => void change({ write: on })} />
                            {rule.how === 'drive' && <Tick label={tr.folders.tickRemember} on={rule.remember} disabled={busy} onChange={(on) => void change({ remember: on })} />}
                        </>
                    )}
                    <h3 class="t-title-xs m-0 mt-8 mb-8">{tr.folders.leavesHome}</h3>
                    <Tick
                        label={tr.folders.tickModel}
                        on={rule.model}
                        disabled={busy}
                        amber={view.cloudModel ? tr.folders.modelCloud : undefined}
                        hint={view.cloudModel ? undefined : tr.folders.modelLocal}
                        onChange={(on) => void change({ model: on })}
                    />
                    <Tick
                        label={tr.folders.tickSpeak}
                        on={rule.speak}
                        disabled={busy}
                        amber={view.yandexVoice ? tr.folders.speakYandex : undefined}
                        hint={view.yandexVoice ? undefined : tr.folders.speakLocal}
                        onChange={(on) => void change({ speak: on })}
                    />
                    <Tick label={tr.folders.tickRemote} on={rule.remote} disabled={busy} hint={tr.folders.remoteHint} onChange={(on) => void change({ remote: on })} />
                    {folder.apps && folder.apps.length > 0 && (
                        <p class="t-caption m-0 mt-8">
                            {tr.folders.appsUse(
                                folder.apps
                                    .map((reach) => tr.folders.appReach(reach.title, reach.level === 'edit' ? tr.folders.levelEdit : reach.level === 'call' ? tr.folders.levelCall : tr.folders.levelList))
                                    .join(', '),
                            )}
                        </p>
                    )}
                </section>
            )}
            {folder.here && <Browser root={folder.address} />}
        </>
    );
}

function Tick({ label, on, disabled, amber, hint, onChange }: { label: string; on: boolean; disabled?: boolean; amber?: string; hint?: string; onChange: (on: boolean) => void }) {
    return (
        <div class="flex flex-col gap-4 mb-8">
            <div class="flex items-center gap-12">
                <span class="t-body-sm flex-1">{label}</span>
                <Switch on={on} label={label} disabled={disabled} onChange={onChange} />
            </div>
            {amber && <span class="t-caption folders-amber">{amber}</span>}
            {hint && <span class="t-caption">{hint}</span>}
        </div>
    );
}

/** Фото, видео, звук и 3D-модели — то, что открывает просмотрщик пульта. */
const MEDIA = new Set(['image', 'video', 'audio', 'model']);

/** Что в папке: страницами, папки первыми; фото и кадры видео — уменьшенными, у видео и звука — длительность. */
function Browser({ root }: { root: string }) {
    const version = useFoldersVersion();
    // Where inside the folder the person was — on any of their devices (shell/memory.ts).
    const [at, setAt] = useState(() => {
        const kept = recalled<FoldersMemory>(MEMORY);
        return kept?.opened === root && kept.at?.startsWith(root) ? kept.at : root;
    });
    const shownRoot = useRef(root);
    useEffect(() => {
        if (shownRoot.current === root) return;
        shownRoot.current = root;
        setAt(root);
    }, [root]);
    useEffect(() => remember(MEMORY, { opened: root, at }), [at, root]);
    const [page, setPage] = useState<FolderPage | null>(null);
    const [items, setItems] = useState<FolderItem[]>([]);
    const [error, setError] = useState<string | null>(null);
    // Ключи движка показа к фото, видео и звуку страницы: одним письмом шины на папку.
    const [links, setLinks] = useState<Record<string, MediaLink>>({});
    useEffect(() => {
        const wanted = items.filter((item) => !item.folder && MEDIA.has(item.kind) && !links[item.address]);
        if (!wanted.length) return;
        const folder = wanted[0].address.slice(0, wanted[0].address.length - wanted[0].name.length - 1);
        let alive = true;
        folderLinks(
            folder,
            wanted.filter((item) => item.address === `${folder}/${item.name}`).map((item) => item.name),
            { probe: true },
        )
            .then((got) => alive && setLinks((now) => ({ ...now, ...Object.fromEntries(got.map((link) => [link.address, link])) })))
            .catch(() => {});
        return () => {
            alive = false;
        };
    }, [items]);
    const shown = items.filter((item) => links[item.address]?.url);
    const open = (item: FolderItem): void => {
        void openMedia(
            shown.map((one) => ({ address: one.address, link: links[one.address] })),
            // «Поделиться» — общее окно пульта (frame/share.tsx): файл папки дома от лица вошедшего; адрес движка показа —
            // чтобы браузер сам взял файл для меню «Поделиться» телефона и «Скачать».
            {
                start: Math.max(0, shown.indexOf(item)),
                onShare: (link) => shareFrom({ address: link.address, url: mediaSrc(link), title: link.title }),
            },
        ).catch((e) => setError(problemOf(e)));
    };
    useEffect(() => {
        let alive = true;
        api.folderBrowse(at)
            .then((first) => {
                if (!alive) return;
                setPage(first);
                setItems(first.items);
                setError(null);
            })
            .catch((e) => alive && setError(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [at, version]);
    const more = () => {
        if (page?.next == null) return;
        api.folderBrowse(at, page.next)
            .then((next) => {
                setPage(next);
                setItems((shown) => [...shown, ...next.items]);
            })
            .catch((e) => setError(problemOf(e)));
    };
    const trail = at.slice(root.length).split('/').filter(Boolean);
    return (
        <section class="card glass" aria-label={tr.folders.browserLabel}>
            <div class="flex flex-wrap items-center gap-4 mb-8 t-caption">
                <button class="link-button" onClick={() => setAt(root)}>
                    {folderTitle(root)}
                </button>
                {trail.map((part, index) => (
                    <span key={`${index}-${part}`}>
                        {' › '}
                        <button class="link-button" onClick={() => setAt([root, ...trail.slice(0, index + 1)].join('/'))}>
                            {part}
                        </button>
                    </span>
                ))}
                {page && <span>{tr.folders.itemsTotal(page.total)}</span>}
            </div>
            {error && (
                <p class="t-caption c-dot-offline m-0" role="alert">
                    {error}
                </p>
            )}
            {page && page.total === 0 && <p class="t-caption m-0">{tr.folders.empty}</p>}
            <div class="folders-grid">
                {items.map((item) => {
                    const link = links[item.address];
                    const playable = !item.folder && !!link?.url;
                    return (
                        <button
                            key={item.address}
                            class="folders-item"
                            onClick={() => (item.folder ? setAt(item.address) : playable && open(item))}
                            disabled={!item.folder && !playable}
                            title={item.name}
                        >
                            <Tile item={item} link={link} />
                            <span class="folders-name">{item.name}</span>
                            {item.placeName && <span class="folders-name t-caption">{item.placeName}</span>}
                        </button>
                    );
                })}
            </div>
            {page?.next != null && <Action label={tr.folders.more} onClick={more} />}
        </section>
    );
}

/** Плитка файла: папка; фото и кадр видео — уменьшенные движком показа; у видео и звука — длительность. */
function Tile({ item, link }: { item: FolderItem; link?: MediaLink }) {
    const [broken, setBroken] = useState(false);
    useEffect(() => setBroken(false), [link?.url]);
    if (item.folder)
        return (
            <span class="folders-kind folders-kind-folder">
                <IconFolder size={28} />
            </span>
        );
    const length = link?.duration != null && link.kind !== 'image' ? clock(link.duration) : '';
    const pictured = link?.url && (link.kind === 'image' || link.kind === 'video') && !broken;
    return (
        <span class="folders-tile">
            {pictured ? (
                <img class="folders-thumb" src={mediaSrc(link!, 256)} alt="" loading="lazy" onError={() => setBroken(true)} />
            ) : (
                <span class={`folders-kind folders-kind-${item.kind}`}>
                    {item.kind === 'audio' ? <IconMusic size={26} /> : item.kind === 'video' ? <IconPlay size={22} /> : item.kind === 'image' ? tr.folders.photo : item.kind === 'model' ? '3D' : item.kind}
                </span>
            )}
            {link?.kind === 'video' && pictured && (
                <span class="folders-play" aria-hidden="true">
                    <IconPlay size={14} />
                </span>
            )}
            {length && <span class="folders-length">{length}</span>}
        </span>
    );
}

/** Открыть папку в разделе «Папки» из другого места пульта (плитка флешки на столе). */
export function useOpenFolder(): (address: string) => void {
    const panel = usePanel();
    return (address: string) => panel.go('folders', address);
}

export type { FolderRule };
