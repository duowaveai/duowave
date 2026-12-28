// A task as a row (docs/plans/task-threads.md, sections 3 and 10): its state as a ring and a word, its name, one line,
// and what can be done with it. The same parts stand in the list of «Задачи», in the chat and at a project's side. A
// press on a row opens the task and never leads away from the page. Pause and stop show under the pointer; on a phone
// they are inside the task.

import { useState } from 'preact/hooks';

import { api, problemOf, type TaskRow } from '../api';
import { LONG_MS } from '../chat/doing';
import { useLiveRow } from '../chat/live-row';
import { goingFor, isOver, ringOf, shareOf, taskTab, toneOfTask, wordOf } from '../chat/task';
import { noteTalkChange } from '../chat/state';
import { locale, tr } from '../i18n';
import { KChat, KCheck, KChevron, KPause, KStop } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { Small, hasLook } from '../results/small';
import { usePanel } from '../shell/context';
import { ProjectTile } from '../shell/project-tile';
import { ranFor, tookFor } from '../shell/spans';
import { dayTitle } from '../time';
import { Swap, doingWords, usePassed } from './live-line';

const TURN = 2 * Math.PI * 8;

const TICK = 'M6.6 10.3l2.3 2.3 4.5-5';
/** The tick of `check` shows under the pointer, where the ring is a button (`CheckRing`). */
const MARKS: Partial<Record<ReturnType<typeof ringOf>, string>> = {
    paused: 'M8 7.2v5.6M12 7.2v5.6',
    failed: 'M10 6v5M10 13.6v.2',
    check: TICK,
    done: TICK,
    fresh: TICK,
    queued: 'M10 6.4V10l2.3 1.5',
    stopped: 'M7.8 7.8h4.4v4.4H7.8z',
};

/** The state as a ring: the arc is the part of the plan that is done; with no plan a short one goes round. */
export function Ring({ row, size = 20 }: { row: Pick<TaskRow, 'state' | 'fresh' | 'check' | 'plan'>; size?: number }) {
    const look = ringOf(row);
    const goes = look === 'going' || look === 'paused';
    const free = look === 'going' && !row.plan?.total;
    const part = free ? 0.25 : goes ? Math.max(shareOf(row), 0.08) : 1;
    const mark = MARKS[look];
    return (
        <svg class={`k-tk-ring is-${look}${free ? ' is-free' : ''}`} width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
            {look === 'fresh' ? <circle class="full" cx="10" cy="10" r="8" /> : look !== 'asks' && look !== 'failed' && <circle class="track" cx="10" cy="10" r="8" />}
            {(goes || look === 'asks' || look === 'failed') && (
                <circle class="arc" cx="10" cy="10" r="8" stroke-dasharray={`${(TURN * part).toFixed(2)} ${TURN.toFixed(2)}`} transform="rotate(-90 10 10)" />
            )}
            {look === 'asks' && <circle class="dot" cx="10" cy="10" r="3" />}
            {mark && <path class="mark" d={mark} />}
        </svg>
    );
}

/**
 * What a task that goes does now, in one line that changes in place (docs/plans/chat-flow.md, section 1): «Читаю
 * thomann.de · 2 мин · 1 из 3». With no line to the hub it is what the row says: what was done then is not done now.
 * Marks it was given are counted wherever it stands (docs/plans/file-marks.md, section 4): «Делаю правки · 3 из 24».
 */
function GoesWords({ row, time, count }: { row: TaskRow; time: boolean; count: boolean }) {
    const { connected, skew } = usePanel().feed;
    const passed = usePassed(row.at - skew);
    const doing = connected ? row.doing : undefined;
    const { marks } = row;
    // What says nothing by itself gives its place to «Делаю правки»; a site or a file it is at stays.
    const plain = marks && ['think', 'other', 'write'].includes(doing?.kind ?? 'other');
    const words = plain ? tr.marks.doing : !doing && row.line ? row.line : doingWords(doing, passed);
    const plan = count && row.plan?.total ? row.plan : undefined;
    const part = marks ? tr.tasks.planOf(marks.done, marks.of) : plan ? tr.tasks.planOf(plan.done, plan.total) : '';
    const ends = [time && passed >= LONG_MS ? tookFor(passed) : '', part].filter(Boolean);
    return (
        <span class="k-live-row">
            <Swap class="k-live-w" id={words}>
                {words}
            </Swap>
            {ends.length > 0 && <span class="k-live-t">{ends.map((end) => ` · ${end}`).join('')}</span>}
        </span>
    );
}

/**
 * «Ждёт вас · Какой отель взять?»: the state's word in its colour, then what the row says. `brief`: its group's heading
 * says the word. One that goes says what it does now; `time` and `count` are for a place that shows them nowhere else.
 */
export function TaskWords({ row, brief = false, time = false, count = false }: { row: TaskRow; brief?: boolean; time?: boolean; count?: boolean }) {
    if (row.state === 'going') return <GoesWords row={row} time={time} count={count} />;
    if (brief && row.line) return <>{row.line}</>;
    return (
        <>
            <b class={toneOfTask(row) ?? undefined}>{tr.tasks.states[wordOf(row)]}</b>
            {row.line && ` · ${row.line}`}
        </>
    );
}

// ─── What can be done with it ────────────────────────────────────────────────────────────────

export type TaskAct = 'pause' | 'resume' | 'stop' | 'again' | 'check' | 'uncheck';

export interface TaskActsView {
    busy: TaskAct | null;
    problem: string | null;
    act: (what: TaskAct) => void;
}

export function useTaskActs(row: Pick<TaskRow, 'id' | 'work'>): TaskActsView {
    const [busy, setBusy] = useState<TaskAct | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const act = (what: TaskAct) => {
        setBusy(what);
        setProblem(null);
        const asked: Promise<unknown> =
            what === 'stop'
                ? api.workDo(row.work, 'stop')
                : what === 'again'
                  ? api.taskAgain(row.id)
                  : what === 'check' || what === 'uncheck'
                    ? api.taskCheck(row.id, what === 'check')
                    : api.boardDo(taskTab(row.id), { action: what });
        asked
            .then(() => noteTalkChange('talk.changed'))
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    return { busy, problem, act };
}

/** The ring of a row: of a task that made something it is the box its person ticks off, and ticks back. */
export function CheckRing({ row, acts }: { row: TaskRow; acts: TaskActsView }) {
    if (!row.can.check) return <Ring row={row} />;
    const passed = row.check === 'passed';
    const label = passed ? tr.tasks.uncheck : tr.tasks.check;
    return (
        <button
            type="button"
            class="k-tk-tick"
            role="checkbox"
            aria-checked={passed}
            aria-label={`${tr.tasks.check}: ${row.title}`}
            title={label}
            aria-busy={acts.busy !== null}
            disabled={acts.busy !== null}
            onClick={() => acts.act(passed ? 'uncheck' : 'check')}
        >
            <Ring row={row} />
        </button>
    );
}

/** Over the line of a task that made something: it waits for a look and for «Выполнено». None once it was said. */
export function CheckStrip({ row }: { row: TaskRow }) {
    const acts = useTaskActs(row);
    if (row.check !== 'waits' || !row.can.check) return null;
    return (
        <p class="k-tk-strip">
            <Ring row={row} size={16} />
            <span role={acts.problem ? 'alert' : undefined}>{acts.problem ?? tr.tasks.states.toCheck}</span>
            <button type="button" class="k-tk-go is-seen" aria-busy={acts.busy !== null} disabled={acts.busy !== null} onClick={() => acts.act('check')}>
                <KCheck size={14} />
                {tr.tasks.check}
            </button>
        </p>
    );
}

/** A task with a pause or a stop of its own: it goes, or it asks and the person may not need it any more. */
export const haltsOf = (row: TaskRow): boolean => (row.state === 'going' && (row.can.pause || row.can.stop)) || (row.state === 'asking' && row.can.stop);

/** Pause and stop of a task that goes; «Отменить» of one that waits for an answer. */
export function HaltButtons({ row, acts, size = 16 }: { row: TaskRow; acts: TaskActsView; size?: number }) {
    const t = tr.tasks;
    return (
        <>
            {row.can.pause && <IconButton label={t.pause} icon={KPause} kind="plain" size={size} disabled={acts.busy !== null} onClick={() => acts.act('pause')} />}
            {row.can.stop && <IconButton label={row.state === 'asking' ? t.cancel : t.stop} icon={KStop} kind="plain" size={size} disabled={acts.busy !== null} onClick={() => acts.act('stop')} />}
        </>
    );
}

/** «Продолжить» of a paused task, «Ещё раз» of one that did not come out; none for the rest. */
export function GoButton({ row, acts, seen }: { row: TaskRow; acts: TaskActsView; seen?: boolean }) {
    const what = row.can.resume ? 'resume' : row.can.again ? 'again' : null;
    if (!what) return null;
    return (
        <button type="button" class={`k-tk-go${seen ? ' is-seen' : ''}`} aria-busy={acts.busy === what} disabled={acts.busy !== null} onClick={() => acts.act(what)}>
            {tr.tasks[what]}
        </button>
    );
}

// ─── The rows ────────────────────────────────────────────────────────────────────────────────

/** «08:00». */
export const timeOf = (at: number): string => new Date(at).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

/** «Сегодня, 08:00»: a run's own name in the list of one schedule, where every task is called the same. */
export const momentOf = (at: number): string => `${dayTitle(at)}, ${timeOf(at)}`;

/** At a row's end: how long an open task goes, when an ended one ended. `now` is the gateway's moment. */
export const ageOf = (row: TaskRow, now: number): string => (isOver(row) ? timeOf(row.endedAt ?? row.at) : ranFor(goingFor(row, now)));

/**
 * A row of a list. What it made and nobody opened yet stands large under it, an opened thing small at its end, and so
 * does one with nothing to look at but its mark.
 * `plain`: a project's side, where its things stand on their own. `run`: one run of a schedule, named by its moment.
 */
export function TaskLine({ row: read, now, current = false, plain = false, run = false, project = true, onOpen }: { row: TaskRow; now: number; current?: boolean; plain?: boolean; run?: boolean; project?: boolean; onOpen: () => void }) {
    const row = useLiveRow(read);
    const acts = useTaskActs(row);
    const first = plain ? undefined : row.results[0];
    const large = row.fresh && !!first && hasLook(first);
    const halts = haltsOf(row);
    const go = !halts && (row.can.resume || row.can.again);
    return (
        <li class={`k-tk-row${current ? ' is-current' : ''}${halts ? ' has-halt' : ''}${go ? ' has-go' : ''}`} data-task={row.id}>
            <CheckRing row={row} acts={acts} />
            <button type="button" class="k-tk-open" aria-current={current ? 'true' : undefined} onClick={onOpen}>
                <span class="k-tk-title">
                    {row.fresh && <i class="k-tk-new" role="img" aria-label={tr.tasks.fresh} title={tr.tasks.fresh} />}
                    {run ? momentOf(row.startedAt) : row.title}
                </span>
                <span class="k-tk-line">
                    {acts.problem ? (
                        <b class="danger" role="alert">
                            {acts.problem}
                        </b>
                    ) : (
                        <TaskWords row={row} brief={!plain && row.check === 'waits'} count />
                    )}
                </span>
            </button>
            <span class="k-tk-end">
                {first && !large ? (
                    <span class="k-tk-thumb" aria-hidden="true">
                        <Small result={first} place="thumb" />
                    </span>
                ) : (
                    <span class="k-tk-age">
                        {project && row.project && <ProjectTile id={row.project.id} title={row.project.title} size={16} />}
                        {!(run && isOver(row)) && ageOf(row, now)}
                    </span>
                )}
                {halts && (
                    <span class="k-tk-acts">
                        <HaltButtons row={row} acts={acts} />
                    </span>
                )}
                {go && <GoButton row={row} acts={acts} />}
            </span>
            {large && first && (
                <span class="k-tk-view" aria-hidden="true">
                    <Small result={first} place="large" />
                </span>
            )}
        </li>
    );
}

/** A task in the talk it was asked for in: how it is now, and how much was said inside it. */
export function TaskInChat({ row: read, current, onOpen }: { row: TaskRow; current: boolean; onOpen: () => void }) {
    const t = tr.tasks;
    const row = useLiveRow(read);
    const acts = useTaskActs(row);
    const halts = haltsOf(row);
    return (
        <div class={`k-tk-inchat${current ? ' is-current' : ''}${halts ? ' has-halt' : ''}`}>
            <CheckRing row={row} acts={acts} />
            <button type="button" class="k-tk-open" aria-current={current ? 'true' : undefined} onClick={onOpen}>
                <span class="k-tk-title">{row.title}</span>
                <span class="k-tk-line">
                    {acts.problem ? (
                        <b class="danger" role="alert">
                            {acts.problem}
                        </b>
                    ) : (
                        <TaskWords row={row} time count />
                    )}
                </span>
            </button>
            {halts && (
                <span class="k-tk-acts">
                    <HaltButtons row={row} acts={acts} />
                </span>
            )}
            <GoButton row={row} acts={acts} />
            {row.said > 0 && (
                <span class="k-tk-count" role="img" aria-label={t.said(row.said)} title={t.said(row.said)}>
                    <KChat size={14} />
                    {row.said}
                </span>
            )}
            <KChevron size={16} />
        </div>
    );
}
