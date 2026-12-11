// «Проекты» (docs/plans/own-agent/home-agent.md, этап 8; docs/plans/one-interface.md, stage 3; board `PcProjects`;
// docs/plans/projects-board.md): у большой темы свой разговор и своя папка `Projects/<имя>` в домашней папке DuoWave.
// На широком экране — список слева, разговор проекта посередине, «Результаты» справа; на телефоне — список, а проект
// открывается своим экраном. The list is the board's (`GET /api/v1/board`): projects, then «Задачи», the works begun
// outside any project, each a card with its leader's mark and its state. Over the talk stands the strip of the current
// work, and it unfolds into the card in the talk's place (screens/project-card.tsx). The address is `#/projects/<id>`, a
// task's `#/projects/w-<work>`.

import { useEffect, useRef, useState } from 'preact/hooks';

import { type BoardCard, type BoardRow, FolderItem, ThreadView, api, problemOf } from '../api';
import { noteTalkChange, openProject, useNarrow, useProjectFocus, useTalkVersion } from '../chat/state';
import { closeFace } from '../face/state';
import { foldersChanged, useFoldersVersion } from '../folders/state';
import { tr } from '../i18n';
import { Line, LineInput, OnTopBar } from '../kit/frame';
import { KApps, KBackIcon, KChevron, KFile, KFolder, KPlus, KSend } from '../kit/icons';
import { Button, Field, IconButton, Input, Section, StatusDot, Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { MoreMenu, Sheet, type SheetMenuItem } from '../ui/sheet';
import { Conversation, FittingPane, Problem, TalkLine, useThreads, useWide, type Fitting } from './chat';
import { LeaderMark, Results, WorkPanel, rowWords, toneOf, useBoard, useCard } from './project-card';
import '../kit/areas/chat.css';
import '../kit/areas/projects.css';

/** Имя папки проекта на диске: `Projects/<имя>` → `<имя>`. */
export function folderOf(thread: ThreadView): string | undefined {
    return thread.folder?.split('/').slice(1).join('/') || undefined;
}

/** A row of an older hub that has no board: the project as the threads give it. */
function rowOf(thread: ThreadView): BoardRow {
    return {
        id: thread.id,
        kind: 'project',
        title: thread.title,
        sub: thread.sub,
        state: thread.waiting > 0 ? 'asking' : 'quiet',
        last: thread.last ?? undefined,
        mayAnswer: true,
        more: 0,
        shared: !!thread.shared,
        archived: !!thread.archived,
        paused: !!thread.paused,
        thread: thread.id,
        at: thread.updatedAt,
    };
}

/**
 * The place «Проекты». On a wide screen the list, the project's talk and «Результаты» (board `PcProjects`), thin lines
 * between them (owner 01.12: an empty project read as one white field). The talk stands in the very column of the chat,
 * in the middle and as wide, the list and the results at its sides: going from the chat to a project and back nothing
 * moves (owner 01.12). In a narrow window the list and a project take turns, a project has «‹ Проекты». The character's
 * panel slides in over it (the shell draws it).
 */
export function ProjectsPlace() {
    const panel = usePanel();
    const { projects, problem, reread } = useThreads();
    const board = useBoard();
    const small = useNarrow();
    const listBeside = useWide('(min-width: 900px)');
    // «Результаты» stand at the talk's side only where the talk keeps the chat's 760 points: 760 + two sides.
    const roomy = useWide('(min-width: 1360px)');
    const paneWide = useWide();
    const [fitting, setFitting] = useState<Fitting | null>(null);
    const asked = panel.link.section === 'projects' ? panel.link.tab || null : null;
    // Проекта нет в списке (его удалили на другом устройстве, или новый ещё не перечитан): пульт показывает список, а
    // выбор не сбрасывает — новый проект откроется, как только список его увидит.
    const open = projects?.find((thread) => thread.id === asked) ?? null;
    const task = !open && asked?.startsWith('w-') ? board.rows?.find((row) => row.id === asked) ?? null : null;
    useProjectFocus(open?.id ?? null);
    useEffect(() => setFitting(null), [open?.id, task?.id]);
    const rows = board.rows ?? (board.problem && projects ? projects.map(rowOf) : null);
    if (!projects || !rows) {
        const said = problem ?? (projects ? board.problem : null);
        return <div class="k-chat-place">{said ? <Problem text={said} onRetry={problem ? reread : board.reread} /> : <p class="k-chat-quiet k-sub">{tr.chat.loading}</p>}</div>;
    }
    const fit = (next: Fitting) => {
        closeFace();
        setFitting(next);
    };
    const changed = () => {
        reread();
        board.reread();
    };
    const shown = open ?? task;
    // The list stands beside the talk when there is room; else the list and a project take turns.
    const listRoom = !small && listBeside;
    const showList = !shown || listRoom;
    const resultsBeside = !small && roomy;
    return (
        <div class={`k-chat-projects${listRoom ? ' is-three' : ''}`}>
            {showList && <ProjectsList rows={rows} many={board.many} open={shown?.id ?? null} onChanged={changed} />}
            {open ? (
                <ProjectTalk
                    key={open.id}
                    thread={open}
                    row={rows.find((row) => row.id === open.id) ?? rowOf(open)}
                    back={!showList}
                    beside={resultsBeside && !fitting}
                    fitting={fitting && paneWide && !small ? <FittingPane fitting={fitting} onClose={() => setFitting(null)} /> : null}
                    onChanged={changed}
                    onFit={paneWide && !small ? fit : undefined}
                />
            ) : task ? (
                <TaskTalk key={task.id} row={task} back={!showList} beside={resultsBeside} onChanged={changed} />
            ) : (
                listRoom && (
                    <div class="k-chat-project">
                        <p class="k-chat-pick k-sub">{rows.length > 0 ? tr.chat.chooseProject : tr.projects.boardEmpty}</p>
                    </div>
                )
            )}
        </div>
    );
}

// ─── Список ──────────────────────────────────────────────────

/**
 * A row of the list (L2; the drawing's frames 20–29): the leader's mark (DuoWave's own while no one leads), the title
 * in two lines at most, the line under it as the board gives it (`sub`: the person's own, the current plan's, or the
 * project's rhythm — the same line as the project's head; the hand check of 11.12, finding 30), then the state with
 * its dot and count. A quiet row with its own line says only that line.
 */
function BoardRowButton({ row, open }: { row: BoardRow; open: boolean }) {
    const t = tr.chat;
    const words = rowWords(row);
    const quiet = row.state === 'quiet';
    return (
        <button
            type="button"
            class="k-proj-row"
            aria-current={open ? 'page' : undefined}
            aria-label={row.state === 'asking' && row.mayAnswer ? t.projectWaits(row.title) : `${row.title}. ${words}`}
            onClick={() => openProject(row.id)}
        >
            <LeaderMark leader={row.leader} size={26} />
            <span class="k-proj-row-main">
                <span class="k-proj-row-title">{row.title}</span>
                {row.sub && <span class="k-proj-row-sub">{row.sub}</span>}
                {!(quiet && row.sub) && (
                    <span class="k-proj-row-state">
                        {!quiet && <StatusDot tone={toneOf(row.state)} />}
                        <span class="k-proj-row-words">{words}</span>
                    </span>
                )}
            </span>
        </button>
    );
}

function ProjectsList({ rows, many, open, onChanged }: { rows: BoardRow[]; many: boolean; open: string | null; onChanged: () => void }) {
    const t = tr.chat;
    const [making, setMaking] = useState(false);
    const [archived, setArchived] = useState(false);
    const live = rows.filter((row) => row.kind === 'project' && !row.archived);
    const tasks = rows.filter((row) => row.kind === 'task');
    const old = rows.filter((row) => row.kind === 'project' && row.archived);
    // An archived project that is open keeps its row in sight.
    const oldShown = archived || old.some((row) => row.id === open);
    const row = (item: BoardRow) => <BoardRowButton key={item.id} row={item} open={open === item.id} />;
    return (
        <nav class="k-chat-list k-proj-list" aria-label={t.yourProjects}>
            <div class="k-proj-cap">
                <h3 class="k-proj-caption">{t.projects}</h3>
                {live.length > 0 && <IconButton kind="plain" icon={KPlus} size={18} label={t.newProject} onClick={() => setMaking(true)} />}
            </div>
            {live.length === 0 && <p class="k-sub k-chat-list-note">{t.noProjects}</p>}
            {live.map(row)}
            {live.length === 0 && (
                <Button class="k-chat-list-new" icon={<KPlus size={16} />} onClick={() => setMaking(true)}>
                    {t.newProject}
                </Button>
            )}
            {live.length === 0 && <p class="k-small k-chat-list-note">{t.voiceHint}</p>}
            {tasks.length > 0 && (
                <>
                    <div class="k-proj-cap is-tasks">
                        <h3 class="k-proj-caption">{tr.projects.tasks}</h3>
                    </div>
                    {tasks.map(row)}
                </>
            )}
            {old.length > 0 && (
                <>
                    <button type="button" class="k-proj-archive" aria-expanded={oldShown} onClick={() => setArchived(!oldShown)}>
                        {t.archive(old.length)}
                    </button>
                    {oldShown && old.map(row)}
                </>
            )}
            {making && (
                <NameSheet
                    title={t.newProject}
                    ok={t.create}
                    shared={many ? { label: tr.projects.shared, hint: tr.projects.sharedAsk } : undefined}
                    onClose={() => setMaking(false)}
                    onName={(name, shared) =>
                        api.createProject(name, shared).then((thread) => {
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
function NameSheet({
    title,
    ok,
    initial = '',
    label,
    placeholder,
    blank,
    shared: sharing,
    onName,
    onClose,
}: {
    title: string;
    ok: string;
    initial?: string;
    label?: string;
    placeholder?: string;
    /** An empty field is an answer too: it clears the line under the title or the work folder. */
    blank?: boolean;
    /** «Общий проект» under the name (§10): only in a home of several people. */
    shared?: { label: string; hint: string };
    onName: (name: string, shared: boolean) => Promise<void>;
    onClose: () => void;
}) {
    const t = tr.chat;
    const [name, setName] = useState(initial);
    const [isShared, setShared] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const submit = () => {
        const value = name.trim();
        if (!value && !blank) return;
        setBusy(true);
        setProblem(null);
        onName(value, isShared)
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
                    <Button kind="dark" busy={busy} disabled={!blank && !name.trim()} onClick={submit}>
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
                <Field label={label ?? t.projectName} error={problem}>
                    {(id) => (
                        <Input
                            id={id}
                            // The window puts the focus here (ui/sheet.tsx `useDialogFocus`): Preact does not apply
                            // autoFocus to a field that appears later (known from own-agent-v1).
                            data-autofocus
                            value={name}
                            maxLength={blank ? 200 : 60}
                            placeholder={placeholder ?? t.namePlaceholder}
                            aria-invalid={problem ? true : undefined}
                            onInput={(event) => setName((event.target as HTMLInputElement).value)}
                        />
                    )}
                </Field>
                {sharing && (
                    <div class="k-board-rule">
                        <span class="k-board-rule-words">
                            {sharing.label}
                            <span class="k-small">{sharing.hint}</span>
                        </span>
                        <Toggle checked={isShared} label={sharing.label} onChange={setShared} />
                    </div>
                )}
            </form>
        </Sheet>
    );
}

// ─── Проект ──────────────────────────────────────────────────

/**
 * Over the talk: the work of the row (screens/project-card.tsx `WorkPanel`), folded a strip, unfolded the card in the
 * talk's place. A tap on its line, «Свернуть» or Esc folds it; the focus stays on (or goes back to) its line.
 */
function useBand(row: BoardRow) {
    const { card, put } = useCard(row.id);
    const [unfolded, setUnfolded] = useState(false);
    const line = useRef<HTMLButtonElement>(null);
    const fold = (open: boolean) => {
        setUnfolded(open);
        if (!open) line.current?.focus();
    };
    // Esc folds the card wherever the focus is (a pressed button may be gone), but not under an open window or menu.
    useEffect(() => {
        if (!unfolded) return;
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('[role="dialog"], [role="menu"]')) return;
            fold(false);
        };
        document.addEventListener('keydown', key);
        return () => document.removeEventListener('keydown', key);
    }, [unfolded]);
    const open = !!card && unfolded;
    const panel = card ? <WorkPanel card={card} open={open} unfold={line} onFold={fold} onCard={put} /> : null;
    return { card, panel, open };
}

/** «Результаты» at the talk's right (from 1360 points), under the page's own block. */
function ResultsSide({ card, children }: { card: BoardCard; children?: preact.ComponentChildren }) {
    return (
        <aside class="k-chat-folder k-board-side" aria-label={tr.projects.results}>
            {children}
            <Results card={card} />
        </aside>
    );
}

/** «Результаты» as a sheet, where there is no room for them at the talk's side. */
function useResultsSheet(card: BoardCard | null) {
    const [open, setOpen] = useState(false);
    const sheet = open && card && (
        <Sheet title={tr.projects.results} onClose={() => setOpen(false)}>
            <Results card={card} />
        </Sheet>
    );
    return { show: () => setOpen(true), sheet };
}

/** A small button of the head: an icon and a count («Папка, 4 файла» it says aloud), or an icon and short words. */
function Mini({ icon, count, words, label, onClick }: { icon: preact.ComponentChildren; count?: number; words?: string; label: string; onClick: () => void }) {
    return (
        <button type="button" class="k-proj-mini" aria-label={label} title={label} onClick={onClick}>
            {icon}
            {count !== undefined && <span class="k-num">{count}</span>}
            {words && <span>{words}</span>}
        </button>
    );
}

/**
 * A page's head (docs/plans/projects-board-look.md, «The head»; owner 11.12, variant Б: the talk gets the head's room).
 * On a computer it stands in the top bar in place of «Проекты»: «‹» where the list is not beside, the name, the line
 * under it, then the small buttons and «⋯» unless they stand at the talk's side. On a phone the bar has no room: one row
 * under it, «‹», the name and «⋯» with all the rest.
 */
function PageHead({
    back,
    title,
    sub,
    minis,
    menu,
    phoneMenu,
}: {
    back: boolean;
    title: string;
    sub?: string;
    minis?: preact.ComponentChildren;
    menu: SheetMenuItem[];
    phoneMenu: SheetMenuItem[];
}) {
    const small = useNarrow();
    const backButton = back && <IconButton label={tr.kit.backTo(tr.chat.projects)} icon={KBackIcon} kind="plain" onClick={() => openProject(null)} />;
    const words = (top: boolean) => (
        <div class="k-proj-words">
            {top ? <h1 class="k-proj-title">{title}</h1> : <h2 class="k-proj-title">{title}</h2>}
            {sub && <span class="k-proj-sub">{sub}</span>}
        </div>
    );
    if (small) {
        return (
            <div class="k-proj-phone-head">
                {backButton}
                {words(false)}
                <MoreMenu title={title} items={phoneMenu} />
            </div>
        );
    }
    return (
        <OnTopBar>
            <div class="k-proj-top">
                {backButton}
                {words(true)}
                {(minis || menu.length > 0) && (
                    <div class="k-proj-top-acts">
                        {minis}
                        <MoreMenu title={title} items={menu} />
                    </div>
                )}
            </div>
        </OnTopBar>
    );
}

/** The page's block at the talk's side, over «Результаты» (variant Б): its caption, «⋯», and rows that lead on. */
function SideBlock({ cap, title, menu, rows }: { cap: string; title: string; menu: SheetMenuItem[]; rows: { icon: preact.ComponentChildren; label: string; act: () => void }[] }) {
    return (
        <div class="k-proj-side">
            <Section title={cap} aside={menu.length > 0 ? <MoreMenu title={title} items={menu} /> : undefined}>
                <div class="k-proj-side-rows">
                    {rows.map((row) => (
                        <button key={row.label} type="button" class="k-board-folder" onClick={row.act}>
                            {row.icon}
                            <span>{row.label}</span>
                            <KChevron size={16} />
                        </button>
                    ))}
                </div>
            </Section>
        </div>
    );
}

/** A project's talk: its head, the strip or the card, the talk and the line under it, as in the chat. */
function ProjectTalk({
    thread,
    row,
    back,
    beside,
    fitting,
    onChanged,
    onFit,
}: {
    thread: ThreadView;
    row: BoardRow;
    back: boolean;
    beside: boolean;
    fitting: preact.ComponentChildren;
    onChanged: () => void;
    onFit?: (fitting: Fitting) => void;
}) {
    const t = tr.chat;
    const p = tr.projects;
    const band = useBand(row);
    const acts = useProjectActs(thread, band.card, onChanged);
    const results = useResultsSheet(band.card);
    // Where «Результаты» stand at the talk's side, the project's block stands over them, and the top bar keeps only the name.
    const side = beside && !!band.card;
    // The line under the name is the board's, as in the list: the person's own, the current plan's, or the project's
    // rhythm (the hand check of 11.12, finding 30).
    const sub = [band.card ? band.card.row.sub : thread.sub, thread.shared ? p.shared : undefined].filter(Boolean).join(' · ') || undefined;
    const folder = acts.folder;
    const goes = [
        ...(folder ? [{ label: t.folderChip(folder.count), act: folder.go }] : []),
        ...(band.card ? [{ label: p.resultsCount(band.card.results.length), act: results.show }] : []),
        ...(acts.desk ? [{ label: tr.desk.projectDesk, act: acts.desk }] : []),
    ];
    const minis = !side && (
        <>
            {folder && <Mini icon={<KFolder size={16} />} count={folder.count} label={t.folderChip(folder.count)} onClick={folder.go} />}
            {band.card && <Mini icon={<KFile size={16} />} count={band.card.results.length} label={p.resultsCount(band.card.results.length)} onClick={results.show} />}
            {/* The project's own desk (docs/plans/widgets-apps.md, stage 2): its cards and widgets, one for all who see it. */}
            {acts.desk && <IconButton label={tr.desk.projectDesk} icon={KApps} kind="plain" size={16} onClick={acts.desk} />}
        </>
    );
    return (
        <>
            <section class="k-chat-project" aria-label={thread.title}>
                <PageHead back={back} title={thread.title} sub={sub} minis={minis} menu={side ? [] : acts.items} phoneMenu={[...goes, ...acts.items]} />
                {band.panel}
                {!band.open && <Conversation thread={thread.id} onFit={onFit} empty={<p class="k-sub k-chat-empty">{tr.chat.projectEmpty(thread.title)}</p>} />}
                <TalkLine thread={thread.id} title={thread.title} folder={folderOf(thread)} />
                {results.sheet}
                {acts.sheets}
            </section>
            {fitting ||
                (side && band.card ? (
                    <ResultsSide card={band.card}>
                        <SideBlock
                            cap={p.projectCap}
                            title={thread.title}
                            menu={acts.items}
                            rows={[
                                ...(folder ? [{ icon: <KFolder size={18} />, label: t.folderChip(folder.count), act: folder.go }] : []),
                                ...(acts.desk ? [{ icon: <KApps size={18} />, label: tr.desk.projectDesk, act: acts.desk }] : []),
                            ]}
                        />
                    </ResultsSide>
                ) : null)}
        </>
    );
}

/**
 * A project's rare actions behind «⋯» (rename, the line under the name, the work folder, shared, archive, delete) with
 * their sheets, and where its folder and its desk are.
 */
function useProjectActs(thread: ThreadView, card: BoardCard | null, onChanged: () => void) {
    const t = tr.chat;
    const p = tr.projects;
    const panel = usePanel();
    const [editing, setEditing] = useState<'title' | 'sub' | 'folder' | null>(null);
    const { total, address } = useFolder(thread);
    const changed = () => {
        noteTalkChange('talk.changed');
        onChanged();
    };
    const update = (change: Parameters<typeof api.updateProject>[1]) =>
        api.updateProject(thread.id, change).then(() => {
            setEditing(null);
            changed();
        });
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
    const share = async (shared: boolean) => {
        if (!(await ask({ title: shared ? p.makeShared : p.makeOwn, text: shared ? p.sharedAsk : p.ownAsk, ok: shared ? p.makeShared : p.makeOwn }))) return;
        await update({ shared }).catch(() => undefined);
    };
    const items: SheetMenuItem[] = [
        { label: t.rename, act: () => setEditing('title') },
        { label: p.sub, act: () => setEditing('sub') },
        { label: p.workFolder, act: () => setEditing('folder') },
        ...(card?.can.share ? [{ label: p.makeShared, act: () => void share(true) }] : []),
        ...(card?.can.unshare ? [{ label: p.makeOwn, act: () => void share(false) }] : []),
        { label: thread.archived ? t.fromArchive : t.toArchive, act: archive },
        { label: t.delete, act: () => void remove(), danger: true },
    ];
    const sheets = (
        <>
            {editing === 'title' && <NameSheet title={t.rename} ok={t.save} initial={thread.title} onClose={() => setEditing(null)} onName={(title) => update({ title })} />}
            {editing === 'sub' && (
                <NameSheet title={p.sub} ok={t.save} label={p.sub} placeholder={p.subPlaceholder} initial={thread.sub ?? ''} blank onClose={() => setEditing(null)} onName={(sub) => update({ sub })} />
            )}
            {editing === 'folder' && (
                <NameSheet
                    title={p.workFolder}
                    ok={t.save}
                    label={p.workFolderLabel}
                    placeholder={p.workFolderPlaceholder}
                    initial={thread.workFolder ?? ''}
                    blank
                    onClose={() => setEditing(null)}
                    onName={(workFolder) => update({ workFolder })}
                />
            )}
        </>
    );
    return {
        items,
        sheets,
        folder: address ? { count: total, go: () => panel.go('folders', address) } : null,
        desk: panel.role.role === 'gateway' ? () => panel.go('apps', 'desk', thread.id) : null,
    };
}

// ─── Задача ──────────────────────────────────────────────────

/**
 * A task's page (docs/plans/projects-board.md, T1–T3): the work's own lines of the chat it was begun in, the strip over
 * them, and «Сказать по задаче…», which goes to the work as words after it. Its head is a project's (`PageHead`):
 * «Результаты» and «Сделать проектом» stand at the side from 1360 points, else small buttons in the top bar.
 */
function TaskTalk({ row, back, beside, onChanged }: { row: BoardRow; back: boolean; beside: boolean; onChanged: () => void }) {
    const t = tr.projects;
    const band = useBand(row);
    const results = useResultsSheet(band.card);
    const work = row.work ?? row.id.slice(2);
    const [problem, setProblem] = useState<string | null>(null);
    const promote = () => {
        setProblem(null);
        api.boardDo(row.id, { action: 'promote' })
            .then((card) => {
                foldersChanged();
                noteTalkChange('talk.changed');
                onChanged();
                openProject(card.row.id);
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    const side = beside && !!band.card;
    const canPromote = !!band.card?.can.promote;
    const minis = !side && (
        <>
            {band.card && <Mini icon={<KFile size={16} />} count={band.card.results.length} label={t.resultsCount(band.card.results.length)} onClick={results.show} />}
            {canPromote && <Mini icon={<KPlus size={16} />} words={t.promote} label={t.promote} onClick={promote} />}
        </>
    );
    const phoneMenu = [
        ...(band.card ? [{ label: t.resultsCount(band.card.results.length), act: results.show }] : []),
        ...(canPromote ? [{ label: t.promote, act: promote }] : []),
    ];
    return (
        <>
            <section class="k-chat-project" aria-label={row.title}>
                <PageHead back={back} title={row.title} sub={row.sub} minis={minis} menu={[]} phoneMenu={phoneMenu} />
                {problem && (
                    <p class="k-small k-board-problem" role="alert">
                        {problem}
                    </p>
                )}
                {band.panel}
                {!band.open &&
                    (row.thread ? (
                        <Conversation thread={row.thread} work={work} empty={<p class="k-sub k-chat-empty">{t.taskEmpty}</p>} />
                    ) : (
                        // No chat behind the task: the same place as a talk's, so the line stays at the foot (the hand check of 11.12).
                        <div class="k-chat-scroll">
                            <div class="k-chat-lines is-bubbles">
                                <p class="k-sub k-chat-empty">{t.taskEmpty}</p>
                            </div>
                        </div>
                    ))}
                <TaskLine work={work} />
                {results.sheet}
            </section>
            {side && band.card ? (
                <ResultsSide card={band.card}>
                    {canPromote && <SideBlock cap={t.taskCap} title={row.title} menu={[]} rows={[{ icon: <KPlus size={18} />, label: t.promote, act: promote }]} />}
                </ResultsSide>
            ) : null}
        </>
    );
}

/**
 * «Сказать по задаче…», the chat's own line (the kit's `Line`): the words go to the work, as words after it; what the hub
 * said stands under the line.
 */
function TaskLine({ work }: { work: string }) {
    const t = tr.projects;
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const send = () => {
        const value = text.trim();
        if (!value || busy) return;
        setBusy(true);
        setSaid(null);
        api.workNotes(work, value)
            .then((answer) => {
                setText('');
                setSaid(answer.said);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <Line
            shape="pill"
            label={t.taskLine}
            files={
                said && (
                    <p class="k-small k-chat-line-note" role="status">
                        {said}
                    </p>
                )
            }
        >
            <LineInput value={text} onInput={setText} onEnter={send} placeholder={t.taskLine} label={t.taskLine} disabled={busy} />
            <button type="button" class="k-send" aria-label={t.send} aria-disabled={!text.trim() || busy || undefined} onClick={send}>
                <KSend size={18} />
            </button>
        </Line>
    );
}

// ─── Папка ───────────────────────────────────────────────────

/** Файлы папки проекта: первые и сколько всего. */
/**
 * The project's folder: its first files and how many. Read again when the talk or the works change — a work of the
 * project ends, its files become its things — and when the home's folders do (the hand check of 11.12: «Папка, 0
 * файлов» until a reload).
 */
function useFolder(thread: ThreadView, on = true): { items: FolderItem[] | null; total: number; address: string | null } {
    const name = folderOf(thread);
    const address = name ? `files/project/${name}` : null;
    const [items, setItems] = useState<FolderItem[] | null>(null);
    const [total, setTotal] = useState(0);
    const version = useTalkVersion() + useFoldersVersion();
    usePoll({
        on: !!address && on,
        deps: [address, thread.updatedAt],
        version,
        settle: 500,
        read: (signal) =>
            api
                .folderBrowse(address!, 0, 8)
                .then((page) => {
                    if (signal.aborted) return;
                    setItems(page.items);
                    setTotal(page.total);
                })
                .catch(() => !signal.aborted && setItems([])),
    });
    return { items, total, address };
}
