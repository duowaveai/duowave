// «Задачи» (docs/plans/task-threads.md, section 10): every task in one list by what it needs now, what waits for the
// person first; the one chosen opens beside it with its question, its results and its talk. «Поручить задачу» begins
// one in place. The page's other tabs are «Результаты» (screens/results.tsx) and «По расписанию» (screens/timed.tsx).
//
// Addresses: `#/tasks`, `#/tasks?give` (the line «Поручить задачу» is open), `#/tasks/w-<task>`,
// `#/tasks/results[/<result>]`, `#/tasks/timed[/<timer>]`. A run's own page with its journal stays at `#/tasks/<work>`
// (screens/work.tsx), the work folders at `#/tasks/folders`.

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { api, can, type TaskRow } from '../api';
import { useTalkVersion } from '../chat/state';
import { groupsOf, heldGroups, offerOfTab, taskOfTab, taskTab, type TaskGroup } from '../chat/task';
import { tr } from '../i18n';
import { KDown } from '../kit/icons';
import { Button, Note, SkeletonRows } from '../kit/parts';
import { usePages } from '../pages';
import { usePanel } from '../shell/context';
import { useSlowTick } from '../shell/spans';
import { dayTitle } from '../time';
import { GiveTask } from './give-task';
import { TasksHints, useBesideTasks } from './now';
import { OfferLine, OfferPane, useOffers } from './offers';
import { ResultPlace } from './result-place';
import { ResultsPage } from './results';
import { TaskPane } from './task-pane';
import { TaskLine } from './task-row';
import { TasksHead, useTasksProject } from './tasks-head';
import { TimedPage } from './timed';
import { WorkPage } from './work';
import { WorkFoldersPage } from './work-folders';
import { gatewayNow } from './works';
import '../kit/areas/chat.css';
import '../kit/areas/projects.css';
import '../kit/areas/face.css';
import '../kit/areas/tasks.css';
import '../kit/areas/results.css';

export function TasksPlace() {
    const panel = usePanel();
    const tab = panel.link.section === 'tasks' ? panel.link.tab || '' : '';
    const task = taskOfTab(tab);
    if (tab === 'results') {
        const result = panel.link.item;
        return result ? <ResultPlace key={result} id={result} /> : <ResultsPage />;
    }
    if (tab === 'timed') return <TimedPage id={panel.link.item || null} />;
    const offer = offerOfTab(tab);
    if (tab && !task && !offer) {
        // A run's own page and the work folders are the home's admin's.
        if (!can('settings.edit')) return <Note>{tr.router.adminOnly}</Note>;
        return tab === 'folders' ? <WorkFoldersPage /> : <WorkPage key={tab} id={tab} />;
    }
    return <TasksPage task={task} offer={offer} />;
}

// ─── The rows ────────────────────────────────────────────────────────────────────────────────

const PAGE = 40;
const GOING_MS = 4_000;
/** How long the list stands still after the pointer moved over it. */
const STILL_MS = 4_000;
/** How long the row of a task just opened is waited for: one just given comes with the next read. */
const ROW_COMES_MS = 5_000;

/** The tasks of a project, or all of them: the open ones come first, whole. */
const useTasks = (project: string | null) =>
    usePages<TaskRow>({
        of: project ?? '',
        page: PAGE,
        version: useTalkVersion(),
        every: (rows) => (rows.some((row) => row.state === 'going' || row.state === 'queued') ? GOING_MS : 0),
        read: (asked, signal) => api.talkTasks({ project, ...asked }, signal).then((page) => ({ items: page.tasks, next: page.next })),
    });

/**
 * The pointer is on its way to something in the list: it moved over it a moment ago, or rests on a button that acts at
 * once. The rows must not move under it: «Стоп» would fall on another task.
 */
function useStill() {
    const [still, setStill] = useState(false);
    const timer = useRef(0);
    const rest = () => {
        window.clearTimeout(timer.current);
        setStill(false);
    };
    const move = (event: PointerEvent) => {
        window.clearTimeout(timer.current);
        setStill(true);
        const acts = event.target instanceof Element && event.target.closest('.k-tk-acts, .k-tk-go, .k-tk-tick');
        if (!acts) timer.current = window.setTimeout(() => setStill(false), STILL_MS);
    };
    useEffect(() => () => window.clearTimeout(timer.current), []);
    return { still, over: { onPointerMove: move, onPointerDown: move, onPointerLeave: rest } };
}

/**
 * Brings the row of a task into sight once, when the task is opened from elsewhere: a chat, a link, «‹ ›». On a phone the
 * open task stands in place of the list, so the list comes back at that row.
 */
function useRowInSight(task: string | null, rows: TaskRow[] | null) {
    const list = useRef<HTMLDivElement>(null);
    const wanted = useRef<{ id: string; until: number } | null>(null);
    useEffect(() => {
        if (task) wanted.current = { id: task, until: Date.now() + ROW_COMES_MS };
    }, [task]);
    useEffect(() => {
        const [box, want] = [list.current, wanted.current];
        if (!box || box.offsetParent === null || !want || !rows) return;
        const row = box.querySelector(`[data-task="${CSS.escape(want.id)}"]`);
        row?.scrollIntoView({ block: 'nearest' });
        if (row || Date.now() > want.until) wanted.current = null;
    }, [task, rows]);
    return list;
}

// ─── The page ────────────────────────────────────────────────────────────────────────────────

function TasksPage({ task, offer }: { task: string | null; offer: { line: number; at: number } | null }) {
    const t = tr.tasks;
    const panel = usePanel();
    const [project, setProject] = useTasksProject();
    const { items: rows, more, problem, reread } = useTasks(project);
    const besideNow = useBesideTasks(project === null);
    // Things to do from an app stand in the general chat, so they belong to no project's list.
    const day = useOffers(project === null);
    const offered = day.offers;
    const shown = offer && offered?.line === offer.line && offered.card.items[offer.at] ? offer.at : null;
    const now = gatewayNow(panel.feed.skew, useSlowTick(true));
    const groupsNow = useMemo(() => groupsOf(rows ?? [], now), [rows, new Date(now).toDateString()]);
    const { still, over } = useStill();
    const stood = useRef({ groups: groupsNow, beside: besideNow });
    if (!still) stood.current = { groups: groupsNow, beside: besideNow };
    const groups = still ? heldGroups(stood.current.groups, groupsNow) : groupsNow;
    const beside = stood.current.beside;
    const list = useRowInSight(task, rows);
    const order = groups.flatMap((group) => group.rows);
    const at = order.findIndex((row) => row.id === task);
    const open = (id: string) => panel.openItem('tasks', taskTab(id), null);
    const group = (id: 'waits' | 'check' | 'goes' | 'today', others: ComponentChildren[] = []) => {
        const found = groups.find((one) => one.id === id)?.rows ?? [];
        if (found.length + others.length === 0) return null;
        return (
            <Group key={id} id={id} title={t.groups[id]} count={found.length + others.length}>
                {others}
                {id === 'check' ? <Some rows={found} current={task} line={line} /> : found.map(line)}
            </Group>
        );
    };
    const line = (row: TaskRow) => <TaskLine key={row.id} row={row} now={now} current={row.id === task} project={project === null} onOpen={() => open(row.id)} />;
    const days = groups.filter((one): one is Extract<TaskGroup, { id: 'day' }> => one.id === 'day');
    const nothing = !!rows && rows.length === 0 && beside.waits.length + beside.goes.length + beside.done.length === 0 && !offered;
    const may = can('settings.edit');
    return (
        <div class="k-tk-page">
            <div class={`k-tk${task || shown !== null ? ' is-open' : ''}`}>
                <section class="k-tk-list" aria-label={t.list}>
                    <TasksHead at="" project={project} onProject={setProject} />
                    {may && <GiveTask project={project} asked={'give' in panel.link.query} onBegun={open} />}
                    <div class="k-tk-scroll" ref={list} {...over}>
                        {besideNow.said && <Note>{besideNow.said}</Note>}
                        {day.said && <Note>{day.said}</Note>}
                        {problem && (
                            <Note tone="warn">
                                {problem} <Button size="sm" onClick={reread}>{tr.chat.retry}</Button>
                            </Note>
                        )}
                        {!rows && !problem && <SkeletonRows rows={5} label={tr.now.loading} />}
                        {rows && (
                            <>
                                {group('waits', beside.waits)}
                                {group('check')}
                                {group('goes', beside.goes)}
                                {group('today', beside.done)}
                                {offered && (
                                    <Group id="can" title={t.canDo} count={offered.card.items.filter((item) => !item.closed).length}>
                                        {offered.card.items.map(
                                            (item, at) =>
                                                !item.closed && <OfferLine key={at} item={item} line={offered.line} at={at} current={shown === at} busy={day.busy} onStart={() => day.start(at)} />,
                                        )}
                                    </Group>
                                )}
                                {days.map((day) => (
                                    <Group key={dayTitle(day.at)} id={dayTitle(day.at)} title={dayTitle(day.at)} count={day.rows.length}>
                                        {day.rows.map(line)}
                                    </Group>
                                ))}
                            </>
                        )}
                        {nothing && (
                            <div class="k-tk-none">
                                <p>{project ? t.emptyProject : may ? t.empty : t.emptyPlain}</p>
                                {!project && may && <TasksHints />}
                            </div>
                        )}
                        {more && (
                            <Button size="sm" class="k-tk-later" onClick={more}>
                                {t.later}
                            </Button>
                        )}
                    </div>
                </section>
                {task ? (
                    <TaskPane
                        key={task}
                        id={task}
                        nth={at < 0 ? undefined : { at, of: order.length, go: (step) => order[at + step] && open(order[at + step].id) }}
                        onClose={() => panel.openItem('tasks', '', null)}
                    />
                ) : offered && shown !== null ? (
                    <OfferPane offers={offered} at={shown} busy={day.busy} onStart={() => day.start(shown)} onDecline={day.decline} onClose={() => panel.openItem('tasks', '', null)} />
                ) : (
                    <div class="k-tk-pane is-none">{!nothing && <p>{t.choose}</p>}</div>
                )}
            </div>
        </div>
    );
}

/** How many tasks wait for a check in sight: what goes now stands under them. */
const CHECK_SHOWN = 5;

/** The first of the rows, and the rest at a press. The open task is in sight wherever it stands. */
function Some({ rows, current, line }: { rows: TaskRow[]; current: string | null; line: (row: TaskRow) => ComponentChildren }) {
    const [all, setAll] = useState(false);
    const shown = all ? rows : rows.filter((row, at) => at < CHECK_SHOWN || row.id === current);
    return (
        <>
            {shown.map(line)}
            {shown.length < rows.length && (
                <li>
                    <button type="button" class="k-tk-fold is-more" onClick={() => setAll(true)}>
                        <KDown size={14} />
                        {tr.tasks.moreToCheck(rows.length - shown.length)}
                    </button>
                </li>
            )}
        </>
    );
}

/** The groups folded by the person, till the panel is closed. */
const shutGroups = new Set<string>();

export function Group({ id, title, count, children }: { id: string; title: string; count: number; children: ComponentChildren }) {
    const [shut, setShut] = useState(shutGroups.has(id));
    const turn = () => {
        if (shut) shutGroups.delete(id);
        else shutGroups.add(id);
        setShut(!shut);
    };
    return (
        <section class="k-tk-group" aria-label={title}>
            <h2 class="k-tk-caps">
                <button type="button" class="k-tk-cap" aria-expanded={!shut} onClick={turn}>
                    {title}
                    <em class="k-num">{count}</em>
                    <KDown size={14} />
                </button>
            </h2>
            {!shut && <ul>{children}</ul>}
        </section>
    );
}
