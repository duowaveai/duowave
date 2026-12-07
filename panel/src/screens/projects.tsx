// «Проекты» (docs/plans/own-agent/home-agent.md, этап 8; docs/plans/one-interface.md, stage 3; board `PcProjects`): у
// большой темы свой разговор и своя папка `Projects/<имя>` в домашней папке DuoWave. На широком экране — список
// слева, разговор проекта посередине, папка справа; на телефоне — список, а проект открывается своим экраном.
// Разговор — тот же, что «Чат» (screens/chat.tsx): дела, начатые в проекте, отчитываются в нём, и точка у названия
// значит, что проект ждёт вашего ответа. Завести проект можно и словами: «Заведи проект „Переезд“». The address is
// `#/projects/<id>`. «Регулярные дела» of the board are not built yet (docs/plans/one-interface-later.md, item 9).

import { useEffect, useState } from 'preact/hooks';

import { FolderItem, ThreadView, api, problemOf } from '../api';
import { noteTalkChange, openProject, useNarrow, useProjectFocus } from '../chat/state';
import { closeFace } from '../face/state';
import { foldersChanged } from '../folders/state';
import { tr } from '../i18n';
import { Back } from '../kit/frame';
import { KApps, KFile, KFolder, KPlus, type KIconProps } from '../kit/icons';
import { Button, Field, Input, RowGroup, Section, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { MoreMenu, Sheet } from '../ui/sheet';
import { Conversation, FittingPane, Problem, TalkLine, useThreads, useWide, type Fitting } from './chat';
import '../kit/areas/chat.css';

/** Имя папки проекта на диске: `Projects/<имя>` → `<имя>`. */
export function folderOf(thread: ThreadView): string | undefined {
    return thread.folder?.split('/').slice(1).join('/') || undefined;
}

/**
 * The place «Проекты». On a wide screen the list, the project's talk and its folder (board `PcProjects`), thin lines
 * between them (owner 01.12: an empty project read as one white field). The talk stands in the very column of the chat,
 * in the middle and as wide, the list and the folder at its sides: going from the chat to a project and back nothing
 * moves (owner 01.12). In a narrow window the list and a project take turns, a project has «‹ Проекты». The character's
 * panel slides in over it (the shell draws it).
 */
export function ProjectsPlace() {
    const panel = usePanel();
    const { projects, problem, reread } = useThreads();
    const small = useNarrow();
    const listBeside = useWide('(min-width: 900px)');
    // The folder stands at the talk's side only where the talk keeps the chat's 760 points: 760 + two sides of 300.
    const roomy = useWide('(min-width: 1360px)');
    const paneWide = useWide();
    const [fitting, setFitting] = useState<Fitting | null>(null);
    const asked = panel.link.section === 'projects' ? panel.link.tab || null : null;
    // Проекта нет в списке (его удалили на другом устройстве, или новый ещё не перечитан): пульт показывает список, а
    // выбор не сбрасывает — новый проект откроется, как только список его увидит.
    const open = projects?.find((thread) => thread.id === asked) ?? null;
    useProjectFocus(open?.id ?? null);
    useEffect(() => setFitting(null), [open?.id]);
    if (!projects)
        return <div class="k-chat-place">{problem ? <Problem text={problem} onRetry={reread} /> : <p class="k-chat-quiet k-sub">{tr.chat.loading}</p>}</div>;
    const fit = (next: Fitting) => {
        closeFace();
        setFitting(next);
    };
    // The list stands beside the talk when there is room; else the list and a project take turns.
    const listRoom = !small && listBeside;
    const showList = !open || listRoom;
    // The right pane: the try-on of a widget, else the folder.
    const side = !small && open ? (fitting && paneWide ? <FittingPane fitting={fitting} onClose={() => setFitting(null)} /> : roomy ? <FolderPane thread={open} /> : null) : null;
    return (
        <div class={`k-chat-projects${listRoom ? ' is-three' : ''}`}>
            {showList && <ProjectsList projects={projects} open={open?.id ?? null} onChanged={reread} />}
            {open ? (
                <ProjectTalk thread={open} back={!showList} chip={!side} onChanged={reread} onFit={paneWide && !small ? fit : undefined} />
            ) : (
                listRoom && (
                    <div class="k-chat-project">
                        <p class="k-chat-pick k-sub">{tr.chat.chooseProject}</p>
                    </div>
                )
            )}
            {side}
        </div>
    );
}

// ─── Список ──────────────────────────────────────────────────

function ProjectsList({ projects, open, onChanged }: { projects: ThreadView[]; open: string | null; onChanged: () => void }) {
    const t = tr.chat;
    const [making, setMaking] = useState(false);
    const [archived, setArchived] = useState(false);
    const live = projects.filter((thread) => !thread.archived);
    const old = projects.filter((thread) => thread.archived);
    // An archived project that is open keeps its row in sight.
    const oldShown = archived || old.some((thread) => thread.id === open);
    const row = (thread: ThreadView) => (
        <button
            key={thread.id}
            type="button"
            class="k-chat-proj"
            aria-current={open === thread.id ? 'page' : undefined}
            aria-label={thread.waiting > 0 ? t.projectWaits(thread.title) : undefined}
            onClick={() => openProject(thread.id)}
        >
            <span class="k-chat-proj-title">
                <span class="k-chat-proj-name">{thread.title}</span>
                {thread.waiting > 0 && <span class="k-chat-proj-dot" aria-hidden="true" />}
            </span>
            {(thread.waiting > 0 || thread.last) && <span class="k-chat-proj-sub">{thread.waiting > 0 ? t.stateAsking : thread.last}</span>}
        </button>
    );
    return (
        <nav class="k-chat-list" aria-label={t.yourProjects}>
            {live.length === 0 && <p class="k-sub k-chat-list-note">{t.noProjects}</p>}
            {live.map(row)}
            {old.length > 0 && (
                <>
                    <button type="button" class="k-chat-proj is-archive" aria-expanded={oldShown} onClick={() => setArchived(!oldShown)}>
                        <span class="k-chat-proj-title">{t.archive(old.length)}</span>
                    </button>
                    {oldShown && old.map(row)}
                </>
            )}
            <Button class="k-chat-list-new" icon={<KPlus size={16} />} onClick={() => setMaking(true)}>
                {t.newProject}
            </Button>
            {live.length === 0 && <p class="k-small k-chat-list-note">{t.voiceHint}</p>}
            {making && (
                <NameSheet
                    title={t.newProject}
                    ok={t.create}
                    onClose={() => setMaking(false)}
                    onName={(name) =>
                        api.createProject(name).then((thread) => {
                            setMaking(false);
                            foldersChanged();
                            noteTalkChange('talk.changed');
                            onChanged();
                            openProject(thread.id);
                        })
                    }
                />
            )}
        </nav>
    );
}

/** Название проекта: новое или другое. A small window: the field, «Отмена» and the dark button. */
function NameSheet({ title, ok, initial = '', onName, onClose }: { title: string; ok: string; initial?: string; onName: (name: string) => Promise<void>; onClose: () => void }) {
    const t = tr.chat;
    const [name, setName] = useState(initial);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const submit = () => {
        const value = name.trim();
        if (!value) return;
        setBusy(true);
        setProblem(null);
        onName(value)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={title}
            shape="dialog"
            onClose={onClose}
            footer={
                <>
                    <Button onClick={onClose}>{t.cancel}</Button>
                    <Button kind="dark" busy={busy} disabled={!name.trim()} onClick={submit}>
                        {ok}
                    </Button>
                </>
            }
        >
            <form
                onSubmit={(event) => {
                    event.preventDefault();
                    submit();
                }}
            >
                <Field label={t.projectName} error={problem}>
                    {(id) => (
                        <Input
                            id={id}
                            // The window puts the focus here (ui/sheet.tsx `useDialogFocus`): Preact does not apply
                            // autoFocus to a field that appears later (known from own-agent-v1).
                            data-autofocus
                            value={name}
                            maxLength={60}
                            placeholder={t.namePlaceholder}
                            aria-invalid={problem ? true : undefined}
                            onInput={(event) => setName((event.target as HTMLInputElement).value)}
                        />
                    )}
                </Field>
            </form>
        </Sheet>
    );
}

// ─── Проект ──────────────────────────────────────────────────

/** A project's talk: its name and actions, the talk and the line under it, as in the chat. */
function ProjectTalk({ thread, back, chip, onChanged, onFit }: { thread: ThreadView; back: boolean; chip: boolean; onChanged: () => void; onFit?: (fitting: Fitting) => void }) {
    return (
        <section class="k-chat-project" aria-label={thread.title}>
            {back && (
                <div class="k-chat-project-back">
                    <Back label={tr.chat.projects} onClick={() => openProject(null)} />
                </div>
            )}
            <ProjectHead thread={thread} chip={chip} onChanged={onChanged} />
            <Conversation key={thread.id} thread={thread.id} onFit={onFit} empty={<p class="k-sub k-chat-empty">{tr.chat.projectEmpty(thread.title)}</p>} />
            <TalkLine thread={thread.id} title={thread.title} folder={folderOf(thread)} />
        </section>
    );
}

/** The project's name as on the board, its rare actions behind «⋯»: rename, archive, delete. */
function ProjectHead({ thread, chip, onChanged }: { thread: ThreadView; chip: boolean; onChanged: () => void }) {
    const t = tr.chat;
    const panel = usePanel();
    const [renaming, setRenaming] = useState(false);
    const { total, address } = useFolder(thread, chip);
    const changed = () => {
        noteTalkChange('talk.changed');
        onChanged();
    };
    const archive = () =>
        void api
            .updateProject(thread.id, { archived: !thread.archived })
            .then(changed)
            .catch(() => undefined);
    const remove = async () => {
        if (!(await ask({ title: t.deleteTitle(thread.title), text: t.deleteAsk, ok: t.delete, danger: true }))) return;
        await api.deleteProject(thread.id).catch(() => undefined);
        openProject(null);
        changed();
    };
    return (
        <div class="k-chat-project-head">
            <div class="k-chat-project-words">
                <h2 class="k-chat-project-title">{thread.title}</h2>
                <span class="k-sub">{t.projectLead}</span>
                {chip && address && (
                    <Button size="sm" icon={<KFolder size={16} />} onClick={() => panel.go('folders', address)}>
                        {t.folderChip(total)}
                    </Button>
                )}
                {/* The project's own desk (docs/plans/widgets-apps.md, stage 2): its cards and widgets, one for all who see it. */}
                {panel.role.role === 'gateway' && (
                    <Button size="sm" icon={<KApps size={16} />} onClick={() => panel.go('apps', 'desk', thread.id)}>
                        {tr.desk.projectDesk}
                    </Button>
                )}
            </div>
            <MoreMenu
                title={thread.title}
                items={[
                    { label: t.rename, act: () => setRenaming(true) },
                    { label: thread.archived ? t.fromArchive : t.toArchive, act: archive },
                    { label: t.delete, act: () => void remove(), danger: true },
                ]}
            />
            {renaming && (
                <NameSheet
                    title={t.rename}
                    ok={t.save}
                    initial={thread.title}
                    onClose={() => setRenaming(false)}
                    onName={(name) =>
                        api.updateProject(thread.id, { title: name }).then(() => {
                            setRenaming(false);
                            changed();
                        })
                    }
                />
            )}
        </div>
    );
}

// ─── Папка ───────────────────────────────────────────────────

/** Файлы папки проекта: первые и сколько всего. */
function useFolder(thread: ThreadView, on = true): { items: FolderItem[] | null; total: number; address: string | null } {
    const name = folderOf(thread);
    const address = name ? `files/project/${name}` : null;
    const [items, setItems] = useState<FolderItem[] | null>(null);
    const [total, setTotal] = useState(0);
    useEffect(() => {
        if (!address || !on) return;
        let alive = true;
        api.folderBrowse(address, 0, 8)
            .then((page) => {
                if (!alive) return;
                setItems(page.items);
                setTotal(page.total);
            })
            .catch(() => alive && setItems([]));
        return () => {
            alive = false;
        };
    }, [address, thread.updatedAt, on]);
    return { items, total, address };
}

const icon =
    (children: preact.ComponentChildren) =>
    ({ size = 16, class: cls }: KIconProps) => (
        <svg aria-hidden="true" class={cls} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            {children}
        </svg>
    );

/** The kinds of files of the board `PcProjects`, drawn as the kit's icons: a table, a note, a picture. */
const KTable = icon(
    <>
        <rect x="4" y="4" width="16" height="16" rx="2" />
        <path d="M4 10h16M10 4v16" />
    </>,
);
const KNote = icon(
    <>
        <path d="M7 3h7l4 4v14H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" />
        <path d="M14 3v4h4M9 12h6M9 16h6" />
    </>,
);
const KPicture = icon(
    <>
        <rect x="3.5" y="5" width="17" height="14" rx="2" />
        <circle cx="9" cy="10" r="1.5" />
        <path d="M5 17l4.5-4 3.5 3 2.5-2 3.5 3" />
    </>,
);

const TABLES = /\.(xlsx?|csv|ods|numbers|tsv)$/i;

/** What a file is, in a word and an icon: «таблица», «заметка», «картинка». */
function kindOf(item: FolderItem): { word: string; Icon: (props: KIconProps) => preact.JSX.Element } {
    const t = tr.chat;
    if (item.folder || item.kind === 'folder') return { word: t.kindFolder, Icon: KFolder };
    if (TABLES.test(item.name)) return { word: t.kindTable, Icon: KTable };
    switch (item.kind) {
        case 'image':
            return { word: t.kindPicture, Icon: KPicture };
        case 'text':
            return { word: t.kindNote, Icon: KNote };
        case 'pdf':
            return { word: t.kindPdf, Icon: KFile };
        case 'doc':
            return { word: t.kindDoc, Icon: KFile };
        case 'audio':
            return { word: t.kindAudio, Icon: KFile };
        case 'video':
            return { word: t.kindVideo, Icon: KFile };
        default:
            return { word: t.kindFile, Icon: KFile };
    }
}

/** «Смета на материалы.xlsx» → «Смета на материалы»: the kind is said under the name. */
const nameOf = (item: FolderItem): string => (item.folder ? item.name : item.name.replace(/\.[^./]{1,8}$/, '') || item.name);

/** Справа на широком экране: папка проекта (board `PcProjects`). */
function FolderPane({ thread }: { thread: ThreadView }) {
    const t = tr.chat;
    const panel = usePanel();
    const { items, total, address } = useFolder(thread);
    const openFolder = () => address && panel.go('folders', address);
    return (
        <aside class="k-chat-folder" aria-label={t.folderOf(thread.title)}>
            {/* The count only when the pane does not show every file. */}
            <Section title={t.folder} aside={items && total > items.length ? t.files(total) : undefined}>
                <RowGroup>
                    {!address ? (
                        <p class="k-sub k-chat-folder-note">{t.noFolder}</p>
                    ) : items === null ? (
                        <p class="k-sub k-chat-folder-note">{t.loading}</p>
                    ) : items.length === 0 ? (
                        <p class="k-sub k-chat-folder-note">{t.folderEmpty}</p>
                    ) : (
                        items.map((item) => {
                            const { word, Icon } = kindOf(item);
                            return (
                                <button key={item.address} type="button" class="k-chat-file" aria-label={t.fileLabel(item.name, word)} onClick={openFolder}>
                                    <Tile>
                                        <Icon size={16} />
                                    </Tile>
                                    <span class="k-chat-file-main">
                                        <span class="k-chat-file-name">{nameOf(item)}</span>
                                        <span class="k-chat-file-kind">{word}</span>
                                    </span>
                                </button>
                            );
                        })
                    )}
                    {address && (
                        <button type="button" class="k-chat-file-open" onClick={openFolder}>
                            {t.openFolder}
                        </button>
                    )}
                </RowGroup>
            </Section>
        </aside>
    );
}
