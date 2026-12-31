// «Подробности» of a task (docs/plans/task-threads.md, section 10) — `#/tasks/<work>`: what came of it, how it went, and
// at the side the few facts people ask for: who did it, how it was asked, what it cost. It tells of the whole task,
// every run of it, whichever run the address names (screens/work-read.ts reads them, chat/story.ts makes the story).
// What is needed only to look into something (the copy, the session, each call of a model, the log's records) is folded
// at the end (screens/work-tech.tsx). A work that is no task (an app's, a tool's) has the same page, of itself alone.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks';

import { api, can, problemOf, type AppTaskLog, type FolderWorkView, type ModelDeal, type TaskRow, type TaskRun, type TaskState, type TaskView, type WorkTaker, type WorkView } from '../api';
import { Answers, useWorkCard } from '../cards/answers';
import { answerOf, answerable, answersOf } from '../cards/answers-model';
import { Words } from '../chat/markdown-view';
import { useOpenResult } from '../chat/open';
import { storyOf } from '../chat/story';
import { goingFor, isOver, taskTab, tookInAll } from '../chat/task';
import { agentCalled } from '../chat/who';
import { tr } from '../i18n';
import { KBackIcon, KChat, KStop } from '../kit/icons';
import { Button, Card, CardHead, IconButton, Note, Row, RowGroup, SkeletonRows, TextArea } from '../kit/parts';
import { usePoll } from '../poll';
import { ResultCard } from '../results/parts';
import { usePanel } from '../shell/context';
import { ProjectTile } from '../shell/project-tile';
import { ranFor, useSlowTick, whenOf } from '../shell/spans';
import { ask } from '../ui/confirm';
import { MoreMenu, type SheetMenuItem } from '../ui/sheet';
import { AskSheet, sheetCardOf } from './ask-sheet';
import { OpenSignin } from './connectors';
import { LeaderMark } from './project-card';
import { GoButton, HaltButtons, Ring, useTaskActs } from './task-row';
import { useFolderRuns } from './work-journal';
import { goes, useDeals, useSteps, useTask, useVersions, useWork } from './work-read';
import { Story } from './work-story';
import { Tech, techPart } from './work-tech';
import { dollars, endLine, endWord, gatewayNow, kindWord, progressLine, systemTitle, takeThemeOn, useSystems, waitLine } from './works';
import '../kit/areas/chat.css';
import '../kit/areas/face.css';
import '../kit/areas/tasks.css';
import '../kit/areas/results.css';
import '../kit/areas/work-page.css';

export function WorkPage({ id }: { id: string }) {
    const panel = usePanel();
    const named = useWork(id);
    const live = goes(named.work);
    const { task, reread: rereadTask } = useTask(named.work && (named.work.task ?? named.work.id), live);
    // The address may name an earlier run: what came of the task is said by its newest.
    const next = task && task.row.work !== id ? task.row.work : null;
    const newest = useWork(next);
    const work = next ? newest.work : named.work;
    const problem = named.problem ?? newest.problem;
    const reread = () => {
        named.reread();
        newest.reread();
        rereadTask();
    };
    if (!work || !named.work || task === undefined || named.gone)
        return (
            <div class="k-page k-run">
                <Back />
                {named.gone ? <Note>{tr.tasks.gone}</Note> : problem ? <Note tone="warn">{problem}</Note> : <SkeletonRows rows={4} label={tr.router.reading} />}
            </div>
        );
    return <Run named={named.work} work={work} task={task} part={techPart(panel.link.item)} onChanged={reread} />;
}

function Back({ row }: { row?: TaskRow }) {
    const panel = usePanel();
    return (
        <button type="button" class="k-work-back" onClick={() => panel.go('tasks', row ? taskTab(row.id) : '')}>
            <KBackIcon size={16} />
            {row ? tr.run.toTask : tr.hub.tasks}
        </button>
    );
}

/** The state of a work that is no task, as a task's. */
function stateOf(work: WorkView): TaskState {
    if (work.group === 'asking') return 'asking';
    switch (work.state) {
        case 'working':
            return 'going';
        case 'ready':
            return 'done';
        case 'interrupted':
            return 'stopped';
        default:
            return work.state;
    }
}

/** What was asked: the person's words, else the words the executor got; an app's or a tool's work is its name. */
const askedOf = (work: WorkView): string => work.said ?? (['app', 'folder', 'system'].includes(work.kind) ? work.brief : work.title);

const ownRun = (work: WorkView): TaskRun => ({ work: work.id, at: work.startedAt, endedAt: work.endedAt, state: stateOf(work), agent: work.system ?? '', words: askedOf(work) });

function Run({ named, work, task, part, onChanged }: { named: WorkView; work: WorkView; task: TaskView | null; part: ReturnType<typeof techPart>; onChanged: () => void }) {
    const t = tr.run;
    const live = goes(work);
    const row = task?.row;
    const runs = useMemo(() => task?.runs ?? [ownRun(work)], [task, work]);
    const title = row?.title ?? work.title;
    const state = row?.state ?? stateOf(work);
    const over = isOver({ state });
    const steps = useSteps(work.task ?? work.id, live);
    const deals = useDeals(work.id);
    const { folder } = useFolderRuns(work);
    const story = useMemo(() => (steps ? storyOf(runs, steps.events) : null), [runs, steps]);
    const openResult = useOpenResult(title);
    const acts = useRunActs(work, row, onChanged);
    const results = task?.results ?? [];
    const versions = useVersions(results);
    return (
        <div class="k-page k-run">
            <div class="k-run-bar">
                <Back row={row} />
                <span class="k-tk-gap" />
                {acts.buttons}
                {acts.items.length > 0 && <MoreMenu title={title} items={acts.items} />}
            </div>
            <div class="k-run-cols">
                <Head work={work} row={row} runs={runs} state={state} title={title} onChanged={onChanged}>
                    {acts.below}
                </Head>
                <Got work={work} state={state} folder={folder}>
                    {results.length > 0 && (
                        <div class="k-tk-shelf" role="group" aria-label={tr.tasks.results}>
                            {results.map((result) => (
                                <ResultCard key={result.id} result={result} open={openResult} />
                            ))}
                        </div>
                    )}
                </Got>
                <Facts work={work} row={row} runs={runs} deals={deals} folder={folder} />
                <section class="k-run-how" aria-label={t.steps}>
                    <h3 class="k-run-cap">{t.steps}</h3>
                    {!story ? (
                        <SkeletonRows rows={3} label={tr.router.reading} />
                    ) : (
                        <Story
                            entries={story}
                            title={title}
                            results={results}
                            versions={versions}
                            open={openResult}
                            names={steps?.names ?? {}}
                            unread={work.notes.filter((note) => !note.readAt).map((note) => note.text)}
                            now={state === 'going' || state === 'queued' ? { state, line: nowLine(work, row) } : undefined}
                            ahead={over ? [] : (work.plan?.entries ?? []).filter((entry) => entry.state === 'pending').map((entry) => entry.text)}
                        />
                    )}
                    {work.kind === 'task' && work.target && <AppSteps id={work.target} going={work.state === 'working'} />}
                </section>
                <Tech named={named} runs={runs} deals={deals} part={part} />
            </div>
        </div>
    );
}

/** What the run is at now, in its own words; one in the queue says what it waits for. */
function nowLine(work: WorkView, row: TaskRow | undefined): string {
    if (work.state === 'queued') return waitLine(work.wait, 0);
    return progressLine(work) || row?.line || '';
}

// ─── The head ───────────────────────────────────────────────────────────────────────────────

interface HeadProps {
    work: WorkView;
    row?: TaskRow;
    runs: TaskRun[];
    state: TaskState;
    title: string;
    /** What a button of the page opened or answered. */
    children?: ComponentChildren;
    onChanged: () => void;
}

/** What the task is, how it stands, and what it waits for. */
function Head({ work, row, runs, state, title, children, onChanged }: HeadProps) {
    const panel = usePanel();
    const over = isOver({ state });
    const tick = useSlowTick(!over);
    const [said, setSaid] = useState<string | null>(null);
    const time = over ? tr.tasks.tookFor(ranFor(tookInAll(runs))) : state === 'going' ? ranFor(goingFor({ at: row?.at ?? work.startedAt }, gatewayNow(panel.feed.skew, tick))) : null;
    const ended = over ? (row?.endedAt ?? work.endedAt) : undefined;
    // What went wrong is the first thing to know of a task that did not come out.
    const why = state === 'failed' || state === 'unfinished' || state === 'stopped' ? (row?.line ?? endLine(work)) : undefined;
    const sheet = work.question ? sheetCardOf(work, work.question) : null;
    return (
        <header class="k-run-head">
            <div class="k-tk-name">
                <h2>{title}</h2>
                <p>
                    <span class="k-tk-now">
                        <Ring row={{ state, fresh: state === 'done', plan: row?.plan }} size={16} />
                        <b class={TONES[state]}>{row ? tr.tasks.states[state] : endWord(work)}</b>
                    </span>
                    {time && <span class="k-num">{time}</span>}
                    {ended && <span class="k-num">{whenOf(ended, panel.feed.skew)}</span>}
                </p>
                {why && <p class="k-run-why">{why}</p>}
            </div>
            {children}
            {/* A step that matters is asked by its sheet here too: nobody allows a command unseen. */}
            {work.group === 'asking' && (
                <div class="k-run-ask">
                    {sheet ? (
                        <AskSheet card={sheet} task={work.task} />
                    ) : (
                        <Card>
                            <p class="k-text">{work.question?.text ?? work.result?.line}</p>
                            <WorkAnswers
                                work={work}
                                onAnswered={(text) => {
                                    setSaid(text || null);
                                    onChanged();
                                }}
                            />
                        </Card>
                    )}
                </div>
            )}
            {said && (
                <Note>
                    <span role="status">{said}</span>
                </Note>
            )}
        </header>
    );
}

const TONES: Partial<Record<TaskState, string>> = { asking: 'warn', done: 'ok', failed: 'danger', unfinished: 'danger' };

/**
 * The answers of the work's question: the hub's, as everywhere. Its card comes from the hub's feed; one with no answers
 * says how it is answered (by voice). A yes to a theme takes it onto the panel once installed.
 */
function WorkAnswers({ work, onAnswered }: { work: WorkView; onAnswered: (said: string) => void }) {
    const item = useWorkCard(work.id);
    if (!item) return null;
    if (!answerable(answersOf(item.card))) return typeof item.card.empty === 'string' && item.card.empty ? <p class="k-sub">{item.card.empty}</p> : null;
    return (
        <Answers
            item={item}
            onSaid={(said) => onAnswered(said ? tr.router.answered(said) : '')}
            onAnswer={(button) => {
                if (answerOf(button) === 'yes') takeThemeOn(work);
                return false;
            }}
        />
    );
}

/** The system a work goes in, as the registry has it: its name, and what it can do. */
const useSystem = (id: string | undefined) => useSystems(id ?? '')?.find((entry) => entry.id === id);

/**
 * What can be done with the run: the task's own buttons, and in the menu what is seldom needed. A work that is no task
 * keeps its stop, and words to it are written here, for it has no talk of its own.
 */
function useRunActs(work: WorkView, row: TaskRow | undefined, onChanged: () => void): { items: SheetMenuItem[]; buttons: ComponentChildren; below: ComponentChildren } {
    const t = tr.router;
    const panel = usePanel();
    const system = useSystem(work.system);
    const acts = useTaskActs(row ?? { id: work.id, work: work.id });
    const [open, setOpen] = useState<'hand' | 'note' | null>(null);
    const [busy, setBusy] = useState(false);
    const signedOut = useSignedOut(work);
    const [said, setSaid] = useState<{ text: string; failed: boolean } | null>(null);
    const act = (job: () => Promise<{ said: string }>) => {
        setBusy(true);
        setSaid(null);
        job()
            .then((reply) => setSaid({ text: reply.said, failed: false }))
            .catch((error) => setSaid({ text: problemOf(error), failed: true }))
            .finally(() => {
                setBusy(false);
                setOpen(null);
                onChanged();
            });
    };
    const folder = work.kind === 'folder';
    const stop = async () => {
        const text = work.state === 'queued' ? t.stopQueuedText(work.title) : t.stopText(work.title);
        if (await ask({ title: t.stopTitle, text, ok: t.stop, danger: true })) act(() => api.workDo(work.id, 'stop'));
    };
    // A folder's run that did not come to its end goes on in the agent's own session, with all it knew.
    const goesOn = folder && ['interrupted', 'stopped', 'unfinished', 'failed'].includes(work.state);
    // Words are said in the task's own talk; a work that has none takes them here, when its executor hears them.
    const hears = !row && ((work.kind === 'app' && (goes(work) || work.group === 'asking')) || folder || (work.kind === 'system' && !!system?.can.tellAfter));
    // A session of a program, its turn over: more words go on in the same session (docs/plans/agent-sessions.md).
    const over = !goes(work) && work.group !== 'asking';
    const sessionGoesOn = work.kind === 'system' && over && !!system?.can.goesOn;
    const items: SheetMenuItem[] = [
        ...(hears && !sessionGoesOn ? [{ label: t.addNote, act: () => setOpen('note') }] : []),
        // To another agent or system, any time: the new run gets the brief and what is done. A build is the Workshop's own.
        ...(folder || work.kind === 'system' ? [{ label: t.hand, act: () => setOpen('hand') }] : []),
        ...(system?.can.open ? [{ label: t.openIn(system.title), act: () => act(() => api.workDo(work.id, 'show')) }] : []),
    ];
    const buttons = (
        <>
            {row && <HaltButtons row={row} acts={acts} size={18} />}
            {!row && (goes(work) || work.group === 'asking') && system?.can.stop !== false && <IconButton label={t.stop} icon={KStop} kind="plain" size={18} disabled={busy} onClick={() => void stop()} />}
            {sessionGoesOn && (
                <button type="button" class="k-tk-go is-seen" aria-expanded={open === 'note'} disabled={busy} onClick={() => setOpen(open === 'note' ? null : 'note')}>
                    {t.goOn}
                </button>
            )}
            {goesOn ? (
                <button type="button" class="k-tk-go is-seen" aria-busy={busy} disabled={busy} onClick={() => act(() => goOn(work, (id) => panel.go('works', id)))}>
                    {t.goOn}
                </button>
            ) : (
                row && !sessionGoesOn && <GoButton row={row} acts={acts} seen />
            )}
        </>
    );
    const problem = acts.problem ?? (said?.failed ? said.text : null);
    const below = (
        <>
            {open === 'hand' && <HandPicker work={work} busy={busy} onPick={(to) => act(() => handTo(work.id, to))} onCancel={() => setOpen(null)} />}
            {signedOut.needed && work.system && <OpenSignin id={work.system} done={false} onSigned={signedOut.signed} />}
            {open === 'note' && <NoteForm busy={busy} goesOn={sessionGoesOn} onSend={(text) => act(() => api.workNotes(work.id, text))} onCancel={() => setOpen(null)} />}
            {problem ? (
                <Note tone="warn">
                    <span role="alert">{problem}</span>
                </Note>
            ) : (
                said && (
                    <Note>
                        <span role="status">{said.text}</span>
                    </Note>
                )
            )}
        </>
    );
    return { items, buttons, below };
}

/** A session of a program cut short: whether the program has to be signed in to again (docs/plans/agent-sessions.md). */
function useSignedOut(work: WorkView): { needed: boolean; signed: () => void } {
    const [needed, setNeeded] = useState(false);
    const system = work.kind === 'system' && work.outside && work.state === 'unfinished' ? work.system : undefined;
    useEffect(() => {
        setNeeded(false);
        if (!system || !can('settings.edit')) return;
        const abort = new AbortController();
        api.signinNow(system, abort.signal).then(
            (now) => !abort.signal.aborted && setNeeded(now.needed),
            () => undefined,
        );
        return () => abort.abort();
    }, [system, work.id]);
    return { needed, signed: () => setNeeded(false) };
}

/** Words to a work. `goesOn`: its session's turn is over, and the words begin the next one. */
function NoteForm({ busy, goesOn = false, onSend, onCancel }: { busy: boolean; goesOn?: boolean; onSend: (text: string) => void; onCancel: () => void }) {
    const t = tr.router;
    const [note, setNote] = useState('');
    const send = () => note.trim() && onSend(note.trim());
    const asks = goesOn ? t.goOnWith : t.notePlaceholder;
    return (
        <form
            class="k-face-work-note"
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
        >
            <TextArea
                rows={2}
                maxLength={1000}
                placeholder={asks}
                aria-label={asks}
                value={note}
                autoFocus
                onInput={(event) => setNote((event.currentTarget as HTMLTextAreaElement).value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && !event.shiftKey) {
                        event.preventDefault();
                        send();
                    }
                }}
            />
            <div class="k-card-actions">
                <Button type="submit" kind="dark" busy={busy} disabled={!note.trim()}>
                    {goesOn ? t.goOn : t.noteSend}
                </Button>
                <Button disabled={busy} onClick={onCancel}>
                    {t.noteCancel}
                </Button>
            </div>
        </form>
    );
}

/** «Продолжить» a folder's work: the hub begins a new run in the same agent's session, and the page goes to it. */
async function goOn(work: WorkView, open: (id: string) => void): Promise<{ said: string }> {
    const reply = await api.workDo(work.id, 'continue');
    const fresh = (await api.worksIn([]).catch(() => [] as WorkView[]))
        .filter((other) => other.id !== work.id && other.target === work.target && other.executor === work.executor)
        .sort((a, b) => b.startedAt - a.startedAt)[0];
    if (fresh) open(fresh.id);
    return reply;
}

/** «Передать…»: who can take the work now (systems of works that take a brief, the panel's agents), one button each. */
function HandPicker({ work, busy, onPick, onCancel }: { work: WorkView; busy: boolean; onPick: (to: string) => void; onCancel: () => void }) {
    const [takers, setTakers] = useState<WorkTaker[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        const abort = new AbortController();
        api.workTakers(work.id, abort.signal)
            .then((answer) => !abort.signal.aborted && setTakers(answer.takers))
            .catch((e) => !abort.signal.aborted && setProblem(problemOf(e)));
        return () => abort.abort();
    }, [work.id]);
    return (
        <Card label={tr.router.handTitle}>
            <CardHead title={tr.router.handTitle} sub={tr.router.handAbout} />
            {problem && <Note tone="warn">{problem}</Note>}
            {!takers ? !problem && <SkeletonRows rows={2} label={tr.router.reading} /> : takers.length === 0 ? <Note>{tr.router.handNone}</Note> : null}
            <div class="k-card-actions">
                {(takers ?? []).map((taker, at) => (
                    <Button key={taker.id} kind={at === 0 ? 'dark' : 'outline'} disabled={busy} onClick={() => onPick(taker.id)}>
                        {taker.title}
                    </Button>
                ))}
                <Button disabled={busy} onClick={onCancel}>
                    {tr.router.handCancel}
                </Button>
            </div>
        </Card>
    );
}

/** Hands a work over; a system in the cloud asks first, and «Отдать» sends the same with `cloud`. */
async function handTo(id: string, to: string): Promise<{ said: string }> {
    const reply = await api.workHand(id, to);
    if (reply.asks !== 'cloud') return reply;
    const sure = await ask({ title: reply.said, ok: tr.router.handCloudOk });
    if (!sure) return { said: tr.router.handKept };
    return api.workHand(id, to, true);
}

// ─── What came of it ────────────────────────────────────────────────────────────────────────

/** The answer in the doer's own words; none while it goes, and none that the head has said already. */
function answerOfWork(work: WorkView, state: TaskState, folder: FolderWorkView | null): string | null {
    if (work.kind === 'folder') return folder?.last ?? null;
    const { data, summary, line } = work.result ?? {};
    // An agent's answer comes whole; what an app or a tool brought is data, and its retelling is the words.
    if (work.kind === 'system' && data) return data;
    return summary ?? (state === 'done' ? (line ?? null) : null);
}

function Got({ work, state, folder, children }: { work: WorkView; state: TaskState; folder: FolderWorkView | null; children?: ComponentChildren }) {
    const t = tr.run;
    const words = answerOfWork(work, state, folder);
    const failed = (folder?.checks ?? []).filter((check) => !check.ok);
    if (!children && !words && failed.length === 0) return null;
    return (
        <section class="k-run-got" aria-label={t.got}>
            <h3 class="k-run-cap">{t.got}</h3>
            {children}
            {words && (
                <Long key={work.id}>
                    <Words text={words} />
                </Long>
            )}
            {failed.map((check) => (
                <details key={check.command} class="k-run-failed">
                    <summary>
                        {t.failed} <code>{check.command}</code>
                    </summary>
                    {check.tail && <pre class="k-face-code">{check.tail}</pre>}
                </details>
            ))}
        </section>
    );
}

/** Words that may be long: their beginning, and all of them on a press. */
function Long({ children }: { children: ComponentChildren }) {
    const [open, setOpen] = useState(false);
    const [cut, setCut] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const words = box.current;
        if (!words || open) return;
        const measure = () => setCut(words.scrollHeight > words.clientHeight + 1);
        measure();
        const watch = new ResizeObserver(measure);
        watch.observe(words);
        return () => watch.disconnect();
    }, [children, open]);
    return (
        <>
            <div ref={box} class={`k-run-long${open ? ' is-open' : cut ? ' is-cut' : ''}`}>
                {children}
            </div>
            {(cut || open) && (
                <button type="button" class="k-tk-go is-seen k-run-whole" aria-expanded={open} onClick={() => setOpen(!open)}>
                    {open ? tr.run.fold : tr.run.whole}
                </button>
            )}
        </>
    );
}

/** What an app told of its own work on the way: per cents and words by time. */
function AppSteps({ id, going }: { id: string; going: boolean }) {
    const panel = usePanel();
    const [task, setTask] = useState<AppTaskLog | null>(null);
    usePoll({
        every: going ? 2000 : 0,
        version: panel.version,
        deps: [id],
        read: (signal) =>
            api
                .task(id)
                .then((fresh) => !signal.aborted && setTask(fresh))
                .catch(() => undefined),
    });
    if (!task || task.log.length === 0) return null;
    return (
        <>
            <RowGroup>
                {task.log.map((step, index) => (
                    <Row key={index} compact title={step.percent !== undefined ? `${step.percent}% ${step.text}` : step.text} value={whenOf(step.at, panel.feed.skew)} />
                ))}
            </RowGroup>
            {task.error && <Note tone="warn">{task.error}</Note>}
        </>
    );
}

// ─── The facts at the side ──────────────────────────────────────────────────────────────────

/** What the task cost, in words: at home nothing, by a plan nothing more, by a key about so many dollars. */
function costOf(deals: ModelDeal[]): string | null {
    const t = tr.run;
    if (deals.length === 0) return null;
    const usd = deals.reduce((sum, deal) => sum + (deal.usdMicro ?? 0), 0);
    if (deals.every((deal) => deal.billing === 'local')) return t.costHome;
    if (deals.every((deal) => deal.billing === 'plan')) return usd > 0 ? t.costPlanUsd(dollars(usd)) : t.costPlan;
    if (usd > 0) return t.costUsd(dollars(usd));
    return deals.every((deal) => deal.usdMicro !== null) ? t.costFree : t.costUnknown;
}

function Facts({ work, row, runs, deals, folder }: { work: WorkView; row?: TaskRow; runs: TaskRun[]; deals: ModelDeal[] | null; folder: FolderWorkView | null }) {
    const t = tr.run;
    const panel = usePanel();
    const systems = useSystems(work.kind === 'system' ? (work.system ?? '') : '');
    const { origin } = work;
    const doer = row ? agentCalled(row.agent) : (work.kind === 'system' ? systemTitle(work.system, systems) : kindWord(work.kind));
    const model = folder?.model ?? work.model?.model;
    const station = panel.stations?.find((entry) => entry.device === origin.device);
    const voice = origin.activator !== 'text' && origin.via === 'voice';
    const how = row?.timer ? t.byTimer : origin.activator === 'text' ? t.byText : voice ? t.byVoice : t.byButton;
    const where = voice && !row?.timer ? (station ? t.atStation(station.name) : origin.device === 'computer' ? t.here : null) : null;
    const cost = deals && costOf(deals);
    const project = row?.project;
    const checks = folder?.checksSkipped ? t.checksSkipped : folder?.checks?.length ? (folder.checks.every((check) => check.ok) ? t.checksPassed : t.checksFailed) : null;
    return (
        <aside class="k-run-facts" aria-label={t.about}>
            <dl>
                <Fact name={t.doer} sub={model && t.model(model)}>
                    {row && <LeaderMark leader={row.agent} size={20} />}
                    {doer}
                </Fact>
                <Fact name={t.asked} sub={[whenOf(runs[0]?.at ?? work.startedAt, panel.feed.skew), work.outside ? tr.router.beganOutside : null].filter(Boolean).join(', ')}>
                    {row?.timer ? (
                        <button type="button" class="k-tk-from" onClick={() => panel.openItem('tasks', 'timed', row.timer!)}>
                            {how}
                        </button>
                    ) : (
                        [origin.who, how, where].filter(Boolean).join(', ')
                    )}
                </Fact>
                {row && (
                    <Fact name={project ? t.project : t.chat}>
                        <button type="button" class="k-tk-from" onClick={() => panel.go('chat', project?.id ?? '')}>
                            {project ? <ProjectTile id={project.id} title={project.title} size={16} /> : <KChat size={14} />}
                            {project?.title ?? tr.one.generalChat}
                        </button>
                    </Fact>
                )}
                {folder && (
                    <Fact name={t.folder} sub={<code>{folder.branch}</code>}>
                        {folder.folderName}
                    </Fact>
                )}
                {checks && <Fact name={t.checks}>{checks}</Fact>}
                {cost && <Fact name={t.cost}>{cost}</Fact>}
            </dl>
        </aside>
    );
}

function Fact({ name, sub, children }: { name: string; sub?: ComponentChildren; children: ComponentChildren }) {
    return (
        <div>
            <dt>{name}</dt>
            <dd>
                <span>{children}</span>
                {sub && <small>{sub}</small>}
            </dd>
        </div>
    );
}
