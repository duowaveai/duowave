// An open task (docs/plans/task-threads.md, section 10), from the top: its name and how it stands, its plan folded into a
// count, what it waits for, what it made, its own talk, and the line for words to it. The same pane stands beside the
// list of «Задачи» and at the right of the chat the task was asked for in.

import type { ComponentChildren, RefObject } from 'preact';
import { useRef, useState } from 'preact/hooks';

import { ApiError, api, can, problemOf, sessionStore, type BoardCard, type TaskView } from '../api';
import { useOpenResult } from '../chat/open';
import { useLiveRow } from '../chat/live-row';
import { noteTalkChange, openProject, taskLooked, useTalkVersion } from '../chat/state';
import { goingFor, isOver, tookInAll } from '../chat/task';
import { agentCalled } from '../chat/who';
import { foldersChanged } from '../folders/state';
import { tr } from '../i18n';
import { KBackIcon, KChat, KCheck, KChevron, KClose, KDown } from '../kit/icons';
import { Button, IconButton, Plan, Row, RowGroup, Tile } from '../kit/parts';
import { usePoll } from '../poll';
import { ResultCard } from '../results/parts';
import { usePanel } from '../shell/context';
import { useLooked } from '../shell/looked';
import { ProjectTile } from '../shell/project-tile';
import { ranFor, useSlowTick } from '../shell/spans';
import { ask } from '../ui/confirm';
import { NameSheet } from '../ui/name-sheet';
import { MoreMenu, Sheet, type SheetMenuItem } from '../ui/sheet';
import { Conversation, TalkLine, useThreads } from './chat';
import { Leaders, LeaderMark, RuleLine, SoFar, heldEntry } from './project-card';
import { CheckStrip, GoButton, HaltButtons, Ring, TaskWords, useTaskActs } from './task-row';
import { gatewayNow } from './works';

/** While a task goes its page is read this often besides the live channel's word: the agent's steps come with none. */
const GOING_MS = 4_000;

/** The task's place in the list it was opened from: «3 из 12» and the way to its neighbours. */
export interface Nth {
    at: number;
    of: number;
    go: (step: 1 | -1) => void;
}

export function TaskPane({ id, side = false, nth, edge, onClose }: { id: string; side?: boolean; nth?: Nth; edge?: ComponentChildren; onClose: () => void }) {
    const t = tr.tasks;
    const version = useTalkVersion();
    const [view, setView] = useState<TaskView | null>(null);
    const [problem, setProblem] = useState<{ text: string; gone: boolean } | null>(null);
    const open = !!view && !isOver(view.row);
    const reread = usePoll({
        version,
        deps: [id],
        every: open ? GOING_MS : 0,
        settle: 400,
        read: (signal) =>
            api
                .talkTask(id, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setView(next);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem({ text: problemOf(error), gone: error instanceof ApiError && error.status === 404 })),
    });
    const bar = (acts?: ComponentChildren) => (
        <div class="k-tk-bar1">
            {!side && (
                <button type="button" class="k-tk-back" onClick={onClose}>
                    <KBackIcon size={18} />
                    <span>{t.tabTasks}</span>
                </button>
            )}
            <span class="k-tk-gap" />
            {acts}
            {nth && nth.of > 1 && (
                <span class="k-tk-step">
                    <span class="k-tk-nth">{t.nth(nth.at + 1, nth.of)}</span>
                    <IconButton label={t.previous} icon={KBackIcon} kind="plain" size={16} disabled={nth.at === 0} onClick={() => nth.go(-1)} />
                    <IconButton label={t.next} icon={KChevron} kind="plain" size={16} disabled={nth.at === nth.of - 1} onClick={() => nth.go(1)} />
                </span>
            )}
            {side && <IconButton label={t.close} icon={KClose} kind="plain" size={18} onClick={onClose} />}
        </div>
    );
    if (!view || problem?.gone)
        return (
            <section class={`k-tk-pane${side ? ' is-side' : ''}`} aria-label={t.pane}>
                {edge}
                {bar()}
                <div class="k-tk-blank" role={problem ? 'alert' : undefined}>
                    <p>{problem?.gone ? t.gone : (problem?.text ?? tr.chat.loading)}</p>
                    {problem && !problem.gone && <Button onClick={reread}>{tr.chat.retry}</Button>}
                </div>
            </section>
        );
    return (
        <section class={`k-tk-pane${side ? ' is-side' : ''}`} aria-label={view.row.title}>
            {edge}
            <OpenTask view={view} side={side} bar={bar} onClose={onClose} onCard={(card) => setView({ ...view, card })} />
        </section>
    );
}

function OpenTask({
    view,
    side,
    bar,
    onClose,
    onCard,
}: {
    view: TaskView;
    side: boolean;
    bar: (acts?: ComponentChildren) => ComponentChildren;
    onClose: () => void;
    onCard: (card: BoardCard) => void;
}) {
    const t = tr.tasks;
    const { results } = view;
    const row = useLiveRow(view.row);
    const acts = useTaskActs(row);
    const openResult = useOpenResult(row.title);
    const menu = useTaskMenu(view, onClose);
    const [opened, setOpened] = useState<string | null>(null);
    const problem = acts.problem ?? menu.problem;
    const said = useRef<HTMLDivElement>(null);
    const fresh = useSeen(view, said);
    const top = (question?: ComponentChildren) => (
        <>
            <TaskHead view={view} row={row} side={side} onCard={onCard} />
            {problem && (
                <p class="k-small k-board-problem" role="alert">
                    {problem}
                </p>
            )}
            {question}
            {results.length > 0 && (
                <div class="k-tk-shelf" role="group" aria-label={t.results}>
                    {results.map((result) => (
                        <ResultCard key={result.id} result={fresh.has(result.id) ? { ...result, fresh: true } : result} open={openResult} />
                    ))}
                </div>
            )}
        </>
    );
    return (
        <>
            {bar(
                <>
                    <HaltButtons row={row} acts={acts} size={18} />
                    <GoButton row={row} acts={acts} seen />
                    {view.opens && <OpenThere opens={view.opens} onSaid={setOpened} />}
                    {menu.items.length > 0 && <MoreMenu title={row.title} items={menu.items} />}
                </>,
            )}
            {/* Under the button, not over the talk: a long talk stands at its end, its top is out of sight. */}
            {opened && (
                <p class="k-tk-opened" role="status">
                    {opened}
                </p>
            )}
            {row.talk ? (
                <div class="k-tk-said" ref={said}>
                    <Conversation
                        thread={row.project?.id ?? 'main'}
                        task={row.id}
                        title={row.title}
                        top={top}
                        empty={<p class="k-chat-system">{t.noLines}</p>}
                    />
                    <CheckStrip row={row} />
                    <TalkLine thread={row.project?.id} task={row.id} title={row.title} words={{ placeholder: t.say, label: t.sayLabel(row.title) }} />
                </div>
            ) : (
                <div class="k-chat-scroll k-tk-in">
                    <div class="k-tk-col">
                        {top()}
                        <p class="k-chat-system k-tk-alone">{t.noTalk}</p>
                    </div>
                </div>
            )}
            {menu.sheets}
        </>
    );
}

/** «Открыть в «Claude Code»»: the task's session in its own program (hand check 4 of 27.12: it stood only behind «Подробнее»). */
function OpenThere({ opens, onSaid }: { opens: NonNullable<TaskView['opens']>; onSaid: (said: string | null) => void }) {
    const [busy, setBusy] = useState(false);
    const open = () => {
        setBusy(true);
        onSaid(null);
        // A refusal comes as words too («Сессия ещё открыта…»): shown, or the button does nothing to the eye (27.12).
        api.workDo(opens.work, 'show')
            .then((reply) => onSaid(reply.said))
            .catch((error) => onSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <button type="button" class="k-tk-go is-seen" aria-busy={busy} disabled={busy} onClick={open}>
            {tr.router.openIn(opens.title)}
        </button>
    );
}

/**
 * The task and what it made are seen once the person looks at the page: opened after it ended, at once; one that stood
 * open meanwhile, by their next act in its talk (`said`), its bar only leads away. The dot leaves the lists and stays on
 * the things of this page until it is left.
 */
function useSeen({ row, results }: TaskView, said: RefObject<HTMLElement>): Set<string> {
    const fresh = useRef(new Set<string>());
    for (const result of results) if (result.fresh) fresh.current.add(result.id);
    useLooked(row.fresh, `${row.id}/${row.at}`, () => void taskLooked(row.id), said);
    return fresh.current;
}

/**
 * The name, the state in one line, and under «3 из 5» who leads and what is asked before sending. While the task goes its
 * plan stands open; ended, the plan is under the same press.
 */
function TaskHead({ view, row, side, onCard }: { view: TaskView; row: TaskView['row']; side: boolean; onCard: (card: BoardCard) => void }) {
    const t = tr.tasks;
    const p = tr.projects;
    const panel = usePanel();
    const { card, runs } = view;
    const [unfolded, setUnfolded] = useState(false);
    const over = isOver(row);
    const tick = useSlowTick(!over);
    const plan = card.plan;
    const count = row.plan?.total ? row.plan : null;
    const time = over ? t.tookFor(ranFor(tookInAll(runs))) : row.state === 'going' ? t.goesFor(ranFor(goingFor(row, gatewayNow(panel.feed.skew, tick)))) : null;
    return (
        <header class="k-tk-name">
            <h2>{row.title}</h2>
            <p>
                <span class="k-tk-now">
                    <Ring row={row} size={16} />
                    <span>
                        <TaskWords row={row} />
                    </span>
                </span>
                <button type="button" class="k-tk-chip" aria-expanded={unfolded} aria-label={count ? t.planLabel(count.done, count.total) : p.whoLeads} onClick={() => setUnfolded(!unfolded)}>
                    {count ? (
                        <>
                            <span class="k-tk-bar">
                                <i style={{ width: `${(100 * count.done) / count.total}%` }} />
                            </span>
                            {t.planOf(count.done, count.total)}
                        </>
                    ) : (
                        <>
                            <LeaderMark leader={row.agent} size={16} />
                            {agentCalled(row.agent)}
                        </>
                    )}
                    <KDown size={14} />
                </button>
                {time && <span class="k-num">{time}</span>}
                {!side && (
                    <button type="button" class="k-tk-from" aria-label={t.openChat(row.project?.title ?? tr.one.generalChat)} onClick={() => panel.go('chat', row.project?.id ?? '')}>
                        {row.project ? <ProjectTile id={row.project.id} title={row.project.title} size={16} /> : <KChat size={14} />}
                        {row.project?.title ?? tr.one.generalChat}
                    </button>
                )}
            </p>
            {(unfolded || (plan && !over)) && (
                <div class="k-tk-steps1">
                    {plan && (
                        <Plan
                            entries={plan.entries}
                            waits={heldEntry(card)}
                            label={t.plan}
                            words={{ working: p.entryWorking, waits: p.entryWaits, skipped: p.entrySkipped, yours: p.entryYours }}
                        />
                    )}
                    {unfolded && (
                        <>
                            <SoFar card={card} />
                            <Leaders card={card} onCard={onCard} />
                            <RuleLine card={card} onCard={onCard} />
                        </>
                    )}
                </div>
            )}
        </header>
    );
}

/** What can be done with the whole task: its name, its chat, a project out of it, how it went (its steps and the owner's journal are one page), its end. */
function useTaskMenu(view: TaskView, onGone: () => void): { items: SheetMenuItem[]; sheets: ComponentChildren; problem: string | null } {
    const t = tr.tasks;
    const panel = usePanel();
    const { row, card } = view;
    const [asked, setAsked] = useState<'name' | 'place' | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const done = () => {
        setAsked(null);
        noteTalkChange('talk.changed');
    };
    const run = (what: Promise<unknown>, then: () => void) => {
        setProblem(null);
        what.then(then).catch((error) => {
            setAsked(null);
            setProblem(problemOf(error));
        });
    };
    const promote = () => {
        setProblem(null);
        api.boardDo(card.row.id, { action: 'promote' })
            .then((next) => {
                foldersChanged();
                done();
                openProject(next.row.id);
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    const remove = async () => {
        if (!(await ask({ title: t.deleteTitle(row.title), text: t.deleteAsk(row.made), ok: t.delete, danger: true }))) return;
        run(api.taskDelete(row.id), () => {
            done();
            onGone();
        });
    };
    const admin = can('settings.edit');
    const lead = card.can.lead;
    const items: SheetMenuItem[] = [
        ...(lead
            ? [
                  { label: t.rename, act: () => setAsked('name') },
                  { label: t.move, act: () => setAsked('place') },
              ]
            : []),
        ...(row.check === 'passed' && row.can.check ? [{ label: t.uncheck, act: () => run(api.taskCheck(row.id, false), done) }] : []),
        ...(card.can.promote ? [{ label: t.promote, act: promote }] : []),
        ...(admin ? [{ label: t.details, act: () => panel.go('works', row.work) }] : []),
        ...(lead ? [{ label: t.delete, act: () => void remove(), danger: true }] : []),
    ];
    const sheets = (
        <>
            {asked === 'name' && (
                <NameSheet title={t.rename} ok={tr.chat.save} label={t.name} placeholder="" initial={row.title} onClose={() => setAsked(null)} onName={(title) => api.taskRename(row.id, title).then(done)} />
            )}
            {asked === 'place' && <PlaceSheet now={row.project?.id ?? null} onPick={(thread) => run(api.taskMove(row.id, thread), done)} onClose={() => setAsked(null)} />}
        </>
    );
    return { items, sheets, problem };
}

/** «Куда перенести задачу»: the general chat and the projects. */
function PlaceSheet({ now, onPick, onClose }: { now: string | null; onPick: (thread: string | null) => void; onClose: () => void }) {
    const { projects } = useThreads();
    const row = (id: string | null, title: string, icon: ComponentChildren) => (
        <Row key={id ?? ''} icon={icon} title={title} end={id === now ? <KCheck size={18} /> : undefined} chevron={false} onClick={() => (id === now ? onClose() : onPick(id))} />
    );
    return (
        <Sheet title={tr.tasks.moveTitle} onClose={onClose}>
            <RowGroup>
                {row(
                    null,
                    tr.one.generalChat,
                    <Tile>
                        <KChat size={18} />
                    </Tile>,
                )}
                {(projects ?? []).filter((project) => !project.archived).map((project) => row(project.id, project.title, <ProjectTile id={project.id} title={project.title} />))}
            </RowGroup>
        </Sheet>
    );
}
