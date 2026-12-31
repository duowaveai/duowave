// «Папки» (docs/plans/shared-folders.md): DuoWave's home folder, `~/DuoWave`, a plain folder in Finder. The voice, the
// agent and the apps see only it: Photos, Documents, Videos, Downloads, Pictures; the home's music and stories; the
// projects; and Connected, a drive or a folder of the disk tied in at the person's wish (by a link: all stays in place).
//
// The page of 24.12 (the owner's word: friendlier, and a way back to the project one came from): the list is rows by
// groups, a folder's page is its files first, and who sees it and what may be done with it stand in the window «Доступ».
// Photos, video and sound open in the panel's viewer (gateway/media, media/viewer.tsx), any other file goes to the
// device's own program (cards/file-part.tsx `openHomeFile`). The projects an agent works in are not here but on «Рабочие
// папки» (screens/work-folders.tsx): a line under the head says so and leads there.

import { useEffect, useRef, useState } from 'preact/hooks';

import { recalled, remember } from '../shell/memory';

import { FolderItem, FolderPage, FolderRole, FolderRule, FolderView, FoldersView, MediaLink, api, can, problemOf } from '../api';
import { openHomeFile } from '../cards/file-part';
import { formatList, tr } from '../i18n';
import { cameToFolder, forgetWayBack } from '../folders/open';
import { foldersChanged, useFoldersVersion } from '../folders/state';
import { folderNamed } from '../folders/title';
import { extensionOf, sizeWords } from '../kit/file-thumb';
import { KAgent, KBackIcon, KChat, KChevron, KDownload, KFile, KFolder, type KIcon, KLetter, KPicture, KPlay, KPlus, KShield, KWave } from '../kit/icons';
import { Button, Empty, Note, PageHead, Row, Section, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { clock, folderLinks, mediaSrc } from '../media/links';
import { openMedia } from '../media/viewer';
import { useMarkFile } from '../chat/open';
import { shareFrom } from '../frame/share';
import { usePanel, useSectionTab } from '../shell/context';
import { ask } from '../ui/confirm';
import { NameSheet } from '../ui/name-sheet';
import { MoreMenu, Sheet, WinSection } from '../ui/sheet';
import { FolderOffers } from './folder-offers';
import '../kit/areas/work-page.css';
import './folders.css';

const groups = (): Array<{ kind: FolderView['kind']; title: string }> => [
    { kind: 'home', title: tr.folders.groupHome },
    { kind: 'project', title: tr.folders.groupProject },
    { kind: 'content', title: tr.folders.groupContent },
    { kind: 'attached', title: tr.folders.groupAttached },
];

const roleTitles = (): Record<FolderRole, string> => ({ admin: tr.folders.roleAdmin, member: tr.folders.roleMember, guest: tr.folders.roleGuest });

/** The signs of the folders the gateway makes itself, by their names on the disk. */
const SIGNS: Record<string, KIcon> = {
    Photos: KPicture,
    Pictures: KPicture,
    Documents: KFile,
    Downloads: KDownload,
    Videos: KPlay,
    Chat: KChat,
    Agent: KAgent,
    Music: KWave,
    Stories: KLetter,
};

function signOf(folder: FolderView): KIcon {
    return (folder.address.startsWith('files/home/') && SIGNS[folder.address.slice('files/home/'.length)]) || KFolder;
}

/** The section's tab while no folder is open (a folder's tab is its address, files/…). */
const LIST = 'list';

/** Who sees a folder, in words: «видят вы и семья». */
function rolesWords(roles: FolderRole[]): string {
    const titles = roleTitles();
    if (!roles.some((role) => role !== 'admin')) return tr.folders.onlyYou;
    return tr.folders.seenBy(formatList((['admin', 'member', 'guest'] as FolderRole[]).filter((role) => role === 'admin' || roles.includes(role)).map((role) => titles[role])));
}

/** The panel's memory of «Папки»: the open folder and the path inside it. */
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
    if (!view)
        return (
            <div class="k-page k-folders">
                <PageHead title={tr.folders.back} lead={tr.folders.lead} />
                {error ? <Note tone="warn">{tr.folders.loadError(error)}</Note> : <SkeletonRows rows={5} icon label={tr.ui.loading} />}
            </div>
        );
    // A folder inside one of the list's (a task's of a project) opens in it, at that place.
    const folder = view.folders.find((entry) => entry.address === opened) ?? view.folders.find((entry) => opened.startsWith(`${entry.address}/`));
    if (folder) return <FolderPlace key={opened} view={view} folder={folder} opened={opened} onList={() => setOpened(LIST)} />;
    return <FoldersList view={view} onOpen={setOpened} />;
}

function FoldersList({ view, onOpen }: { view: FoldersView; onOpen: (address: string) => void }) {
    const t = tr.folders;
    const panel = usePanel();
    const admin = can('plugins.manage');
    // «Рабочие папки» are the admin's, and a hub on a speaker has none.
    const projects = can('settings.edit') && panel.health?.placement?.role !== 'station';
    useEffect(forgetWayBack, []);
    return (
        <div class="k-page k-folders">
            <PageHead
                title={t.back}
                // The home's folders are on the Turbo too: on a speaker that is the hub its files show inside them.
                lead={[view.visible ? t.lead : t.homeHidden, view.turbo && t.alsoAtTurbo(view.turbo)].filter(Boolean).join(' ')}
                end={
                    view.local &&
                    view.folders[0] && (
                        <Button size="sm" onClick={() => void api.folderReveal(view.folders[0].address).catch(() => {})}>
                            {t.revealInFinder}
                        </Button>
                    )
                }
            />
            {projects && (
                <p class="k-sub">
                    {t.agentProjects}{' '}
                    <button type="button" class="k-link k-link-button" onClick={() => panel.go('tasks', 'folders', undefined, { from: 'files' })}>
                        {tr.router.foldersTitle}
                    </button>
                </p>
            )}
            <FolderOffers offers={view.offers} />
            {admin && view.notes?.map((note) => <Note key={note}>{note}</Note>)}
            {groups().map((group) => {
                const folders = view.folders.filter((entry) => entry.kind === group.kind);
                const connects = group.kind === 'attached' && admin && view.attach;
                if (folders.length === 0 && !connects) return null;
                return (
                    <Section key={group.kind} title={group.title} group>
                        {folders.map((folder) => {
                            const Sign = signOf(folder);
                            return (
                                <Row
                                    key={folder.address}
                                    icon={
                                        <Tile>
                                            <Sign size={18} />
                                        </Tile>
                                    }
                                    title={folderNamed(folder)}
                                    sub={folder.here ? undefined : t.notHere}
                                    value={<span class="k-fd-who">{rolesWords(folder.rule.roles)}</span>}
                                    onClick={() => onOpen(folder.address)}
                                />
                            );
                        })}
                        {connects && <Connect view={view} />}
                    </Section>
                );
            })}
        </div>
    );
}

/** «Подключить папку с диска»: the choosing window of the app; in a browser on this computer, the path in words. */
function Connect({ view }: { view: FoldersView }) {
    const t = tr.folders;
    const [busy, setBusy] = useState(false);
    const [typing, setTyping] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const pick = () => {
        setBusy(true);
        setError(null);
        api.folderPick()
            .then(foldersChanged)
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <>
            <Row
                icon={
                    <Tile>
                        <KPlus size={18} />
                    </Tile>
                }
                title={t.attachTitle}
                sub={error ? <span role="alert">{error}</span> : view.local ? t.attachNote : t.attachOnlyOnComputer}
                onClick={view.local ? () => (view.pick ? pick() : setTyping(true)) : undefined}
                chevron={false}
                disabled={busy}
            />
            {typing && (
                <NameSheet
                    title={t.attachTitle}
                    ok={t.attach}
                    label={t.pathLabel}
                    placeholder={t.pathPlaceholder}
                    max={1000}
                    onClose={() => setTyping(false)}
                    onName={(path) =>
                        api.folderAttach(path).then(() => {
                            setTyping(false);
                            foldersChanged();
                        })
                    }
                />
            )}
        </>
    );
}

/** A folder's page: its name and size, then what is in it. */
function FolderPlace({ view, folder, opened, onList }: { view: FoldersView; folder: FolderView; opened: string; onList: () => void }) {
    const t = tr.folders;
    const panel = usePanel();
    const admin = can('plugins.manage');
    const [size, setSize] = useState<{ files: number; bytes: number; partial: boolean } | null>(null);
    const [access, setAccess] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [from] = useState(() => cameToFolder(opened));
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
    const back = () => {
        if (from) panel.openItem(from.place.section, from.place.tab ?? '', from.place.item ?? null, from.place.query);
        else onList();
    };
    const detach = async () => {
        if (!(await ask({ title: t.detachTitle(folder.name), text: t.detachText, ok: t.detach }))) return;
        try {
            await api.folderDetach(folder.name);
            foldersChanged();
            onList();
        } catch (e) {
            setError(problemOf(e));
        }
    };
    const reveal = () => void api.folderReveal(folder.address).catch((e) => setError(problemOf(e)));
    const more = [
        ...(from ? [{ label: t.allFolders, act: onList }] : []),
        ...(admin && folder.kind === 'attached' ? [{ label: t.detach, act: () => void detach(), danger: true }] : []),
    ];
    return (
        <div class="k-page k-folders">
            <button ref={top} type="button" class="k-work-back" onClick={back}>
                <KBackIcon size={16} />
                <span class="k-fd-back">{from?.title ?? t.allFolders}</span>
            </button>
            <PageHead
                title={folderNamed(folder)}
                lead={!folder.here ? t.folderGone : size ? t.sizeLine(size.files, sizeWords(size.bytes), size.partial) : undefined}
                end={
                    <>
                        {view.local && folder.here && (
                            <Button size="sm" onClick={reveal}>
                                {t.revealInFinder}
                            </Button>
                        )}
                        {admin && (
                            <Button size="sm" icon={<KShield size={16} />} onClick={() => setAccess(true)}>
                                {t.access}
                            </Button>
                        )}
                        <MoreMenu title={folderNamed(folder)} items={more} />
                    </>
                }
            />
            {error && <Note tone="warn">{error}</Note>}
            {folder.here && <Browser root={folder.address} start={opened} name={folderNamed(folder)} />}
            {access && <Access view={view} folder={folder} onClose={() => setAccess(false)} />}
        </div>
    );
}

/** The window «Доступ»: who sees the folder, what may be done with its files, which apps use it. */
function Access({ view, folder, onClose }: { view: FoldersView; folder: FolderView; onClose: () => void }) {
    const t = tr.folders;
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const rule = folder.rule;
    const change = async (patch: Partial<Pick<FolderRule, 'roles' | 'write' | 'model' | 'speak' | 'remote' | 'remember'>>): Promise<void> => {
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
    const role = (one: FolderRole, on: boolean) => void change({ roles: on ? [...new Set([...rule.roles, one])] : rule.roles.filter((had) => had !== one) });
    const tick = (title: string, on: boolean, set: (on: boolean) => void, sub?: string) => <Row title={title} sub={sub} end={<Toggle checked={on} label={title} disabled={busy} onChange={set} />} />;
    const levels = { edit: t.levelEdit, call: t.levelCall, list: t.levelList };
    return (
        <Sheet title={t.access} about={folderNamed(folder)} onClose={onClose}>
            {error && <Note tone="warn">{error}</Note>}
            <WinSection title={t.whoSees} group>
                {tick(t.tickFamily, rule.roles.includes('member'), (on) => role('member', on))}
                {tick(t.tickGuests, rule.roles.includes('guest'), (on) => role('guest', on))}
            </WinSection>
            <WinSection title={t.allowed} group>
                {tick(t.tickModel, rule.model, (model) => void change({ model }), view.cloudModel ? t.modelCloud : t.modelLocal)}
                {tick(t.tickSpeak, rule.speak, (speak) => void change({ speak }), view.yandexVoice ? t.speakYandex : t.speakLocal)}
                {tick(t.tickRemote, rule.remote, (remote) => void change({ remote }), t.remoteHint)}
                {folder.kind === 'attached' && tick(t.tickWrite, rule.write, (write) => void change({ write }))}
                {folder.kind === 'attached' && rule.how === 'drive' && tick(t.tickRemember, rule.remember, (remember) => void change({ remember }))}
            </WinSection>
            {!!folder.apps?.length && (
                <div class="k-section">
                    <WinSection title={t.usedBy} group>
                        {folder.apps.map((app) => (
                            <Row key={app.id} title={app.title} value={levels[app.level as keyof typeof levels] ?? t.levelList} />
                        ))}
                    </WinSection>
                    <p class="k-field-note">{t.usedNote}</p>
                </div>
            )}
            {folder.path && <p class="k-field-note k-fd-path">{folder.path}</p>}
        </Sheet>
    );
}

/** What the panel's viewer opens. */
const MEDIA = new Set(['image', 'video', 'audio', 'model']);

/** What is in the folder: by pages, folders first; a photo and a video's frame made small. */
function Browser({ root, start, name }: { root: string; start: string; name: string }) {
    const version = useFoldersVersion();
    // Where inside the folder the person was — on any of their devices (shell/memory.ts).
    const [at, setAt] = useState(() => {
        const kept = recalled<FoldersMemory>(MEMORY);
        return start === root && kept?.opened === root && kept.at?.startsWith(root) ? kept.at : start;
    });
    useEffect(() => remember(MEMORY, { opened: root, at }), [at, root]);
    const [page, setPage] = useState<FolderPage | null>(null);
    const [items, setItems] = useState<FolderItem[]>([]);
    const [error, setError] = useState<string | null>(null);
    // The show engine's keys to the page's photos, video and sound: one letter of the bus for a folder.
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
    const markFile = useMarkFile(name);
    const [said, setSaid] = useState<string | null>(null);
    useEffect(() => setSaid(null), [at]);
    const open = (item: FolderItem): void => {
        setSaid(null);
        if (!shown.includes(item)) {
            openHomeFile(item.address, item.name)
                .then(setSaid)
                .catch((e) => setSaid(problemOf(e)));
            return;
        }
        void openMedia(
            shown.map((one) => ({ address: one.address, link: links[one.address] })),
            // «Поделиться» is the panel's own window (frame/share.tsx); the engine's address lets the browser take the
            // file itself for a phone's «Поделиться» and for «Скачать».
            {
                start: Math.max(0, shown.indexOf(item)),
                onShare: (link) => shareFrom({ address: link.address, url: mediaSrc(link), title: link.title }),
                onMark: markFile,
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
    // The folder's own count stands in its head; inside it, each place says its own. Of a list that fits one page how many folders and files there are is known; of a longer one, only the whole.
    const folders = items.filter((item) => item.folder).length;
    const whole = page !== null && items.length >= page.total;
    const count = !whole || trail.length === 0 ? null : [folders && tr.folders.foldersTotal(folders), items.length > folders && tr.folders.filesTotal(items.length - folders)].filter(Boolean).join(', ');
    return (
        <section class="k-section" aria-label={tr.folders.browserLabel}>
            {trail.length > 0 && (
                <nav class="k-fd-trail" aria-label={tr.folders.browserLabel}>
                    <button type="button" onClick={() => setAt(root)}>
                        {name}
                    </button>
                    {trail.map((part, index) => {
                        const last = index === trail.length - 1;
                        return (
                            <>
                                <KChevron size={14} />
                                <button type="button" aria-current={last ? 'page' : undefined} onClick={() => setAt([root, ...trail.slice(0, index + 1)].join('/'))}>
                                    {part}
                                </button>
                            </>
                        );
                    })}
                </nav>
            )}
            {count && <p class="k-small k-fd-count">{count}</p>}
            {error && <Note tone="warn">{error}</Note>}
            {!page && !error && <SkeletonRows rows={3} icon label={tr.ui.loading} />}
            {page?.total === 0 && <Empty title={tr.folders.empty} />}
            {items.length > 0 && (
                <ul class="k-fd-grid">
                    {items.map((item) => (
                        <li key={item.address}>
                            <button type="button" class="k-fd-item" title={item.name} onClick={() => (item.folder ? setAt(item.address) : open(item))}>
                                <Face item={item} link={links[item.address]} />
                                <span class="k-fd-name">{item.name}</span>
                                <span class="k-fd-sub">{[!item.folder && sizeWords(item.size), item.placeName].filter(Boolean).join(' · ')}</span>
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            <p class="k-small k-fd-said" role="status">
                {said}
            </p>
            {page?.next != null && (
                <Button size="sm" class="k-fd-more" onClick={more}>
                    {tr.folders.more}
                </Button>
            )}
        </section>
    );
}

/** A file's face: a folder's sign; a photo and a video's frame; a sheet with the file's extension for the rest. */
function Face({ item, link }: { item: FolderItem; link?: MediaLink }) {
    const [broken, setBroken] = useState(false);
    useEffect(() => setBroken(false), [link?.url]);
    if (item.folder)
        return (
            <span class="k-fd-face is-folder" aria-hidden="true">
                <KFolder size={30} />
            </span>
        );
    const length = link?.duration != null && link.kind !== 'image' ? clock(link.duration) : '';
    const pictured = link?.url && (link.kind === 'image' || link.kind === 'video') && !broken;
    return (
        <span class="k-fd-face">
            {pictured ? (
                <img src={mediaSrc(link!, 256)} alt="" loading="lazy" onError={() => setBroken(true)} />
            ) : (
                <span class="k-fd-sheet" aria-hidden="true">
                    {item.kind === 'audio' ? <KWave size={20} /> : item.kind === 'video' ? <KPlay size={18} /> : item.kind === 'image' ? <KPicture size={20} /> : <b>{extensionOf(item.name) ?? ''}</b>}
                </span>
            )}
            {link?.kind === 'video' && pictured && (
                <span class="k-fd-play" aria-hidden="true">
                    <KPlay size={14} />
                </span>
            )}
            {length && <span class="k-fd-length">{length}</span>}
        </span>
    );
}
