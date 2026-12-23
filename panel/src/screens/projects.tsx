// «Чат» with the projects (docs/plans/simpler-hub.md, decisions 2, 3 and 5; earlier docs/plans/projects-board.md): a big
// theme has its own chat and its own folder `Projects/<name>` in DuoWave's home folder. The general chat and a
// project's chat open in one place (`#/chat`, `#/chat/<id>`); the ☰ list holds «Найти», «Общий чат» and the projects,
// and the pin keeps it at the chat's side. A project's name in the top bar is its menu; «План и результаты» stands at
// the bar's right. Over the talk stands the strip of the current work, and it unfolds into the card in the talk's place
// (screens/project-card.tsx). A task, a work begun outside any project, is a page of «Задачи» (`#/tasks/w-<work>`).

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { type BoardCard, type BoardRow, FolderItem, ThreadView, api, problemOf } from '../api';
import { noteTalkChange, openProject, useNarrow, useProjectFocus, useTalkVersion } from '../chat/state';
import { closeQuick } from '../face/state';
import { foldersChanged, useFoldersVersion } from '../folders/state';
import { tr } from '../i18n';
import { Drawer, Line, LineInput, Mark, OnTopBar, OnTopBarEnd } from '../kit/frame';
import { openSearch } from '../shell/search-open';
import { KArchive, KBackIcon, KChat, KChevron, KClose, KDown, KFile, KList, KPin, KPlus, KSearch, KSend } from '../kit/icons';
import { Button, Field, IconButton, Input, StatusDot, Toggle } from '../kit/parts';
import { ScreenOrb } from '../kit/screen-orb';
import { useHomeDevices } from '../home-devices';
import { usePoll } from '../poll';
import { PIN_WIDTH, SIDE_MAX, SIDE_MIN, closeChatsList, dragSideWidth, setChatsPinned, stepSideWidth, useChatsList, useSideWidth } from '../shell/chats-list';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { MoreMenu, Sheet, type SheetMenuItem } from '../ui/sheet';
import { VIA } from '../via';
import { useAppVoice } from '../voice/app-voice';
import { ENOUGH_AFTER_MS, SCREEN_NAME, askTouchSetup, touchReady, useTouch, useTouchOffered } from '../voice/touch';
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
 * The place «Чат» (docs/plans/simpler-hub.md, decisions 2, 3 and 5): the general chat, or a project's chat in the very
 * same place (`#/chat/<id>`). The talk keeps the chat's column of 760 points in the middle. The ☰ list stands at its
 * left when pinned (from 900 points); «План и результаты» or the try-on of a widget at its right. With neither, the talk
 * is the place's only column.
 */
export function ChatsPlace() {
    const panel = usePanel();
    const { main, projects, problem, reread } = useThreads();
    const board = useBoard();
    const small = useNarrow();
    const pinRoom = useWide(PIN_WIDTH);
    const list = useChatsList();
    // The side panel stands at the talk's side only where the talk keeps the chat's 760 points: 760 + two sides.
    const roomy = useWide('(min-width: 1360px)');
    const paneWide = useWide();
    const [fitting, setFitting] = useState<Fitting | null>(null);
    const [planOpen, setPlanOpen] = useState(false);
    const asked = panel.link.section === 'chat' ? panel.link.tab || null : null;
    // A project not in the list (deleted on another device, or a new one not read yet): the general chat shows, and the
    // address stays: a new project opens as soon as the list sees it.
    const open = projects?.find((thread) => thread.id === asked) ?? null;
    useProjectFocus(open?.id ?? null);
    useEffect(() => {
        setFitting(null);
        setPlanOpen(false);
    }, [open?.id]);
    const rows = board.rows ?? (board.problem && projects ? projects.map(rowOf) : null);
    // The pinned list stands at the side of every place now (shell/one-shell.tsx), not as the chat's column.
    const pinned = false;
    const fit =
        paneWide && !small
            ? (next: Fitting) => {
                  closeQuick();
                  setPlanOpen(false);
                  setFitting(next);
              }
            : undefined;
    const changed = () => {
        reread();
        board.reread();
    };
    const fittingPane = fitting && fit ? <FittingPane fitting={fitting} onClose={() => setFitting(null)} /> : null;
    const beside = roomy && !small;
    // Three columns when something stands at a side; the empty side keeps the talk in the middle.
    const three = pinned || !!fittingPane || (!!open && planOpen && beside);
    const empty = <span aria-hidden="true" />;
    let talk: preact.ComponentChildren;
    if (open) {
        const row = rows?.find((entry) => entry.id === open.id) ?? rowOf(open);
        talk = (
            <ProjectTalk
                key={open.id}
                thread={open}
                row={row}
                planOpen={planOpen}
                onPlan={(next) => {
                    setFitting(null);
                    setPlanOpen(next);
                }}
                beside={beside}
                three={three}
                fitting={fittingPane}
                onChanged={changed}
                onFit={fit}
            />
        );
    } else {
        talk = (
            <>
                {main ? (
                    <section class="k-chat-project" aria-label={tr.one.generalChat}>
                        <Conversation thread={main.id} onFit={fit} />
                        <TalkLine />
                    </section>
                ) : (
                    <div class="k-chat-project">
                        {problem ? <Problem text={problem} onRetry={reread} /> : <p class="k-chat-quiet k-sub">{tr.chat.loading}</p>}
                    </div>
                )}
                {three && (fittingPane ?? empty)}
            </>
        );
    }
    return (
        <div class={`k-chat-projects${three ? ' is-three' : ''}`}>
            {three && empty}
            {talk}
        </div>
    );
}

// ─── The ☰ list ──────────────────────────────────────────────

/** A project's letter on a colour of the theme's data series, the same colour for the same project every time. */
function ProjectTile({ id, title }: { id: string; title: string }) {
    let hash = 0;
    for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) | 0;
    const series = `var(--k-series-${(Math.abs(hash) % 6) + 1})`;
    const letter = [...title.trim()][0]?.toLocaleUpperCase() ?? '·';
    return (
        <span class="k-side-tile" style={{ '--tile': series }} aria-hidden="true">
            {letter}
        </span>
    );
}

/**
 * A row of the list (owner 18.12, as in the sketch): the project's letter, its name in one line, and at the right the
 * state that needs the person: «ждёт» in amber, a violet dot while a work goes. The whole state is the row's name.
 */
function BoardRowButton({ row, open, onDesk, onPick }: { row: BoardRow; open: boolean; onDesk: boolean; onPick: () => void }) {
    const panel = usePanel();
    const t = tr.chat;
    const words = rowWords(row);
    const asking = row.state === 'asking';
    const going = row.state === 'working' || row.state === 'queued';
    return (
        <button
            type="button"
            class="k-side-item"
            aria-current={open ? 'page' : undefined}
            aria-label={asking && row.mayAnswer ? t.projectWaits(row.title) : `${row.title}. ${words}`}
            title={row.sub ? `${row.sub} · ${words}` : words}
            onClick={() => {
                // On the desk a project switches the desk, in the chat the chat (owner, 19.12).
                if (onDesk) panel.go('desk', row.id);
                else openProject(row.id);
                onPick();
            }}
        >
            <ProjectTile id={row.id} title={row.title} />
            <span class="k-side-l">{row.title}</span>
            {asking ? <span class="k-side-cnt is-warn">{tr.hub.waitsShort}</span> : going ? <StatusDot tone="run" /> : null}
        </button>
    );
}

/**
 * ScreenWave's round button over the list's foot, where it is offered (docs/plans/screenwave-look.md, decision 9; moved
 * out of the dock by the owner on 22.12): ready, it begins the mode as the key's tap does, and a second press ends it;
 * not yet, its window of first steps. Its voice words are the talk packs' («ScreenWave …»).
 */
function ScreenButton({ onPick }: { onPick: () => void }) {
    const panel = usePanel();
    const touch = useTouch();
    const shown = useTouchOffered();
    const session = useAppVoice()?.state.session === 'touch';
    const since = useRef(0);
    useEffect(() => {
        since.current = session ? Date.now() : 0;
    }, [session]);
    if (!shown) return null;
    const press = (): void => {
        if (session) {
            // The first moments of a session: a double press is not its end (voice/touch.ts).
            if (Date.now() - since.current >= ENOUGH_AFTER_MS) void api.touchListenStop().catch(() => undefined);
            return;
        }
        onPick();
        if (touchReady()) return void api.touchListen().catch(() => undefined);
        askTouchSetup();
        panel.go('settings', 'touch');
    };
    const label = session ? tr.touch.listenStop : SCREEN_NAME;
    return (
        <button type="button" class={`k-orb-btn${session || touch?.acting ? ' is-on' : ''}`} aria-label={label} aria-pressed={session} data-tip onClick={press}>
            <ScreenOrb size={52} />
            <span class="k-orb-tip" aria-hidden="true">
                {label}
            </span>
        </button>
    );
}

/** The list's foot: the home, where its hub runs and how many devices are with it. A tap opens «Дом». */
function HomeFoot({ onPick }: { onPick: () => void }) {
    const panel = usePanel();
    const devices = useHomeDevices();
    const list = devices.view?.devices ?? [];
    const near = list.filter((device) => device.state === 'online').length;
    const where = panel.health?.placement?.role === 'station' ? tr.hub.footSpeaker : tr.hub.footHere;
    return (
        <div class="k-side-foot">
            <ScreenButton onPick={onPick} />
            <button
                type="button"
                class="k-side-home"
                aria-current={panel.section === 'home' ? 'page' : undefined}
                onClick={() => {
                    onPick();
                    panel.go('home');
                }}
            >
                <StatusDot tone={panel.offline ? 'off' : 'ok'} />
                <span class="k-side-home-main">
                    <b>{tr.hub.footHome(where)}</b>
                    <small>{panel.offline ? tr.hub.footAway : tr.hub.footNear(near)}</small>
                </span>
            </button>
        </div>
    );
}

/**
 * The ☰ list (decision 2; owner 18.12, as in the sketch): DuoWave on top with the pin, «Общий чат», the projects with
 * what waits, «Новый проект» and the archive, the home at the foot. It slides in from the left over any place, or stands
 * pinned at the side of every place (shell/one-shell.tsx); its right edge drags its width.
 */
export function ChatsList({ rows, many, open, pinned, onChanged, onPick }: { rows: BoardRow[] | null; many: boolean; open: string | null; pinned?: boolean; onChanged: () => void; onPick?: () => void }) {
    const t = tr.chat;
    const h = tr.hub;
    const panel = usePanel();
    const pinRoom = useWide(PIN_WIDTH);
    const small = useNarrow();
    const width = useSideWidth();
    const [making, setMaking] = useState(false);
    const [archived, setArchived] = useState(false);
    const picked = () => onPick?.();
    const live = (rows ?? []).filter((row) => row.kind === 'project' && !row.archived);
    const old = (rows ?? []).filter((row) => row.kind === 'project' && row.archived);
    // An archived project that is open keeps its row in sight.
    const oldShown = archived || old.some((row) => row.id === open);
    const onDesk = panel.section === 'desk' && panel.role.role === 'gateway' && !VIA;
    const row = (item: BoardRow) => <BoardRowButton key={item.id} row={item} open={open === item.id} onDesk={onDesk} onPick={picked} />;
    const general = panel.section === 'chat' && !open;
    return (
        <nav class={`k-side${pinned ? ' is-pinned' : ''}`} aria-label={h.chatsList}>
            <div class="k-side-top">
                <Mark size={26} />
                <b class="k-side-brand">DuoWave</b>
                {pinRoom && !small && (
                    <IconButton
                        kind="plain"
                        class={`k-side-ib${pinned ? ' is-on' : ''}`}
                        icon={KPin}
                        size={18}
                        label={pinned ? h.unpin : h.pin}
                        aria-pressed={!!pinned}
                        onClick={() => setChatsPinned(!pinned)}
                    />
                )}
                {/* On a phone the top bar has no room for search: it stands here, where the pin would. */}
                {small && (
                    <IconButton
                        kind="plain"
                        class="k-side-ib"
                        icon={KSearch}
                        size={18}
                        label={h.search}
                        onClick={() => {
                            closeChatsList();
                            openSearch();
                        }}
                    />
                )}
                {!pinned && <IconButton kind="plain" class="k-side-ib" icon={KClose} size={18} label={h.closeList} onClick={closeChatsList} />}
            </div>
            <div class="k-side-scroll">
                <button
                    type="button"
                    class="k-side-item"
                    aria-current={general ? 'page' : undefined}
                    onClick={() => {
                        picked();
                        panel.go('chat', '');
                    }}
                >
                    <KChat size={18} />
                    <span class="k-side-l">{tr.one.generalChat}</span>
                </button>
                <div class="k-side-cap">{t.projects}</div>
                {!rows && <p class="k-side-note">{tr.chat.loading}</p>}
                {rows && live.length === 0 && <p class="k-side-note">{t.noProjects}</p>}
                {live.map(row)}
                <button type="button" class="k-side-item is-mute" onClick={() => setMaking(true)}>
                    <KPlus size={16} />
                    <span class="k-side-l">{t.newProject}</span>
                </button>
                {old.length > 0 && (
                    <button type="button" class="k-side-item is-mute" aria-expanded={oldShown} onClick={() => setArchived(!oldShown)}>
                        <KArchive size={16} />
                        <span class="k-side-l">{t.archive(old.length)}</span>
                    </button>
                )}
                {oldShown && old.map(row)}
            </div>
            <HomeFoot onPick={picked} />
            {!small && (
                <div
                    class="k-side-grip"
                    role="separator"
                    aria-orientation="vertical"
                    aria-label={h.listWidth}
                    aria-valuemin={SIDE_MIN}
                    aria-valuemax={SIDE_MAX}
                    aria-valuenow={width}
                    tabIndex={0}
                    onPointerDown={(event) => dragSideWidth(event, width)}
                    onKeyDown={(event) => {
                        if (event.key === 'ArrowLeft') stepSideWidth(width, -16);
                        if (event.key === 'ArrowRight') stepSideWidth(width, 16);
                    }}
                />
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
                            picked();
                        })
                    }
                />
            )}
        </nav>
    );
}

/** The list with its rows read: in the drawer or pinned at the side of every place. */
export function ChatsSide({ pinned, onPick }: { pinned?: boolean; onPick?: () => void }) {
    const panel = usePanel();
    const { projects, reread } = useThreads();
    const board = useBoard();
    const rows = board.rows ?? (board.problem && projects ? projects.map(rowOf) : null);
    // The row of the chat or the desk on screen.
    const open = panel.section === 'chat' || panel.section === 'desk' ? panel.link.tab || null : null;
    return (
        <ChatsList
            rows={rows}
            many={board.many}
            open={open}
            pinned={pinned}
            onPick={onPick}
            onChanged={() => {
                reread();
                board.reread();
            }}
        />
    );
}

/** The ☰ list sliding in from the left over the page, the whole height, when it is not pinned (app.tsx). */
export function ChatsDrawer() {
    return (
        <Drawer side="left" label={tr.hub.chatsList} onClose={closeChatsList}>
            <ChatsSide onPick={closeChatsList} />
        </Drawer>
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
    return { card, panel, open, unfold: () => card && setUnfolded(true) };
}

/**
 * «План и результаты» (decision 5): one panel on the button at the top bar's right, only in a project or a task. At
 * the talk's side from 1360 points, a sheet where there is no room. Its plan row unfolds the band over the talk, where
 * the plan stands with its question and its rule; the results stand here.
 */
function PlanPanel({ card, onPlan }: { card: BoardCard; onPlan?: () => void }) {
    const t = tr.projects;
    return (
        <>
            {card.plan && onPlan && (
                <button type="button" class="k-board-folder" onClick={onPlan}>
                    <KList size={18} />
                    <span>{tr.hub.planOpen}</span>
                    <KChevron size={16} />
                </button>
            )}
            <Results card={card} />
            {card.results.length === 0 && !card.plan && <p class="k-sub">{t.resultsCount(0)}</p>}
        </>
    );
}

/** The button of «План и результаты» in the top bar, with the number of results; pressed while its panel is open. */
function PlanButton({ card, open, onToggle }: { card: BoardCard | null; open: boolean; onToggle: () => void }) {
    const count = card?.results.length ?? 0;
    return (
        <button type="button" class="k-plan-btn" aria-pressed={open} aria-label={tr.hub.planLabel(count)} onClick={onToggle}>
            <KFile size={16} />
            <span class="k-plan-btn-words">{tr.hub.plan}</span>
            {count > 0 && <span class="k-num">{count}</span>}
        </button>
    );
}

/**
 * A page's head (decision 5): in the top bar's left, its name with the line under it is one button that opens the
 * menu; `end` («План и результаты») at the bar's right. On a phone the bar has no room: one row under it, the name and
 * the same menu, `end` at its right.
 */
function PageHead({ title, sub, menu, back, end }: { title: string; sub?: string; menu: SheetMenuItem[]; back?: { label: string; go: () => void }; end?: ComponentChildren }) {
    const small = useNarrow();
    const words = (top: boolean) => (
        <>
            <span class="k-proj-words">
                {top ? <span class="k-proj-title" role="heading" aria-level={1}>{title}</span> : <span class="k-proj-title" role="heading" aria-level={2}>{title}</span>}
                {sub && <span class="k-proj-sub">{sub}</span>}
            </span>
            {menu.length > 0 && <KDown size={14} class="k-proj-chev" />}
        </>
    );
    const backButton = back && <IconButton label={tr.kit.backTo(back.label)} icon={KBackIcon} kind="plain" onClick={back.go} />;
    const head = (top: boolean) =>
        menu.length > 0 ? (
            <MoreMenu title={title} items={menu} face={words(top)} faceLabel={tr.hub.projectMenu(title)} />
        ) : (
            words(top)
        );
    if (small)
        return (
            <div class="k-proj-phone-head">
                {backButton}
                {head(false)}
                {end}
            </div>
        );
    return (
        <>
            <OnTopBar>
                <div class="k-proj-top">
                    {backButton}
                    {head(true)}
                </div>
            </OnTopBar>
            {end && <OnTopBarEnd>{end}</OnTopBarEnd>}
        </>
    );
}

/** A project's talk: its head, the band or the card, the talk and the line under it, as in the chat; its side. */
function ProjectTalk({
    thread,
    row,
    planOpen,
    onPlan,
    beside,
    three,
    fitting,
    onChanged,
    onFit,
}: {
    thread: ThreadView;
    row: BoardRow;
    planOpen: boolean;
    onPlan: (open: boolean) => void;
    beside: boolean;
    three: boolean;
    fitting: preact.ComponentChildren;
    onChanged: () => void;
    onFit?: (fitting: Fitting) => void;
}) {
    const p = tr.projects;
    const band = useBand(row);
    const acts = useProjectActs(thread, band.card, onChanged);
    // The line under the name is the board's, as in the list: the person's own, the current plan's, or the project's
    // rhythm (the hand check of 11.12, finding 30).
    const sub = [band.card ? band.card.row.sub : thread.sub, thread.shared ? p.shared : undefined].filter(Boolean).join(' · ') || undefined;
    const card = band.card;
    const unfold = () => {
        band.unfold();
        if (!beside) onPlan(false);
    };
    const side = !fitting && planOpen && beside && card ? (
        <aside class="k-chat-folder k-board-side" aria-label={tr.hub.plan}>
            <PlanPanel card={card} onPlan={unfold} />
        </aside>
    ) : null;
    return (
        <>
            <section class="k-chat-project" aria-label={thread.title}>
                <PageHead title={thread.title} sub={sub} menu={acts.items} end={card && <PlanButton card={card} open={planOpen} onToggle={() => onPlan(!planOpen)} />} />
                {band.panel}
                {!band.open && <Conversation thread={thread.id} onFit={onFit} empty={<p class="k-sub k-chat-empty">{tr.chat.projectEmpty(thread.title)}</p>} />}
                <TalkLine thread={thread.id} title={thread.title} folder={folderOf(thread)} />
                {planOpen && !beside && card && (
                    <Sheet title={tr.hub.plan} onClose={() => onPlan(false)}>
                        <PlanPanel card={card} onPlan={unfold} />
                    </Sheet>
                )}
                {acts.sheets}
            </section>
            {three && (fitting || side || <span aria-hidden="true" />)}
        </>
    );
}

/**
 * A project's menu on its name (decision 5): rename, the line under the name, the folder, the work folder, shared,
 * pause, the project's desk, archive, delete — with their sheets.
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
    // Pause and resume are the board's own actions on the project's row.
    const pause = (action: 'pause' | 'resume') =>
        void api
            .boardDo(thread.id, { action })
            .then(changed)
            .catch(() => undefined);
    const desk = panel.role.role === 'gateway' ? () => panel.go('desk', thread.id) : null;
    const items: SheetMenuItem[] = [
        { label: t.rename, act: () => setEditing('title') },
        { label: p.sub, act: () => setEditing('sub') },
        ...(address ? [{ label: t.folderChip(total), act: () => panel.go('folders', address) }] : []),
        { label: p.workFolder, act: () => setEditing('folder') },
        ...(card?.can.share ? [{ label: p.makeShared, act: () => void share(true) }] : []),
        ...(card?.can.unshare ? [{ label: p.makeOwn, act: () => void share(false) }] : []),
        ...(card?.can.pause ? [{ label: tr.hub.pause, act: () => pause('pause') }] : []),
        ...(card?.can.resume ? [{ label: tr.hub.resume, act: () => pause('resume') }] : []),
        ...(desk ? [{ label: tr.desk.projectDesk, act: desk }] : []),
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
    return { items, sheets };
}

// ─── Задача ──────────────────────────────────────────────────

/**
 * A task's page in «Задачи» (`#/tasks/w-<work>`; docs/plans/projects-board.md, T1–T3): the work's own lines of the chat
 * it was begun in, the band over them, and «Сказать по задаче…», which goes to the work as words after it. Its head
 * is a page's: «‹ Задачи», the name, and «Сделать проектом» in its menu; «План и результаты» as in a project.
 */
export function TaskTalk({ row, onChanged }: { row: BoardRow; onChanged: () => void }) {
    const t = tr.projects;
    const panel = usePanel();
    const band = useBand(row);
    const small = useNarrow();
    const beside = useWide('(min-width: 1360px)') && !small;
    const [planOpen, setPlanOpen] = useState(false);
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
    const card = band.card;
    const menu = card?.can.promote ? [{ label: t.promote, act: promote }] : [];
    const unfold = () => {
        band.unfold();
        if (!beside) setPlanOpen(false);
    };
    const side = planOpen && beside && card;
    return (
        <div class={`k-chat-projects${side ? ' is-three' : ''}`}>
            {side && <span aria-hidden="true" />}
            <section class="k-chat-project" aria-label={row.title}>
                <PageHead
                    title={row.title}
                    sub={row.sub}
                    menu={menu}
                    back={{ label: tr.hub.tasks, go: () => panel.go('tasks', '') }}
                    end={card && <PlanButton card={card} open={planOpen} onToggle={() => setPlanOpen(!planOpen)} />}
                />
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
                {planOpen && !beside && card && (
                    <Sheet title={tr.hub.plan} onClose={() => setPlanOpen(false)}>
                        <PlanPanel card={card} onPlan={unfold} />
                    </Sheet>
                )}
            </section>
            {side && (
                <aside class="k-chat-folder k-board-side" aria-label={tr.hub.plan}>
                    <PlanPanel card={card} onPlan={unfold} />
                </aside>
            )}
        </div>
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
