// «По расписанию» (docs/plans/task-threads.md, section 10): what is done by the clock, told in words. «Что делать и
// когда» is a usual phrase to the chat, and the assistant writes the timer; its answer stands under the line. An opened
// one says when it comes next and how it went: a run an agent took is a task with its own talk and results, and what the
// assistant did itself stands in the chat (the hub tells its last one).

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, problemOf, type ClockOffer, type ClockRun, type ClockSchedule, type ClockTimerView, type TaskRow } from '../api';
import { useOpenResult } from '../chat/open';
import { sendLine, usePending, type Pending } from '../chat/send';
import { goPlace, openProject, useTalkVersion } from '../chat/state';
import { taskTab } from '../chat/task';
import { Words } from '../chat/markdown-view';
import { tr } from '../i18n';
import { LineInput } from '../kit/frame';
import { KBackIcon, KClock, KPause, KPlay, KPlus, KSend } from '../kit/icons';
import { Button, Note, SkeletonRows } from '../kit/parts';
import { usePoll } from '../poll';
import { ResultCard } from '../results/parts';
import { usePanel } from '../shell/context';
import { runWords, useSlowTick } from '../shell/spans';
import { nextRun } from '../time';
import { ask } from '../ui/confirm';
import { MoreMenu, type SheetMenuItem } from '../ui/sheet';
import { TalkLine, useThreads } from './chat';
import { LiveLine } from './live-line';
import { Ring, TaskLine, momentOf } from './task-row';
import { TasksHead, useTasksProject } from './tasks-head';
import { gatewayNow } from './works';

/** The runs an opened one shows. */
const RUNS = 20;

/** An app's rhythm runs by its app and a delayed command by its device: neither is a task given by words. */
const given = (timer: ClockTimerView): boolean => timer.by !== 'app' && timer.by !== 'device';

function useSchedule(project: string | null): { schedule: ClockSchedule | null; problem: string | null; reread: () => void } {
    const panel = usePanel();
    const version = useTalkVersion();
    const [schedule, setSchedule] = useState<ClockSchedule | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => setSchedule(null), [project]);
    const reread = usePoll({
        version: panel.version + version,
        deps: [project],
        settle: 400,
        read: (signal) =>
            api
                .clockSchedule(signal, project ?? undefined)
                .then((found) => {
                    if (signal.aborted) return;
                    setSchedule(found);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    return { schedule, problem, reread };
}

export function TimedPage({ id }: { id: string | null }) {
    const t = tr.tasks;
    const panel = usePanel();
    const [project, setProject] = useTasksProject();
    const { schedule, problem, reread } = useSchedule(project);
    const timers = (schedule?.timers ?? []).filter(given);
    const offers = project ? [] : (schedule?.offers ?? []);
    const open = timers.find((timer) => timer.id === id);
    return (
        <div class="k-tk-page">
            <div class={`k-tk${id ? ' is-open' : ''}`}>
                <section class="k-tk-list" aria-label={t.timedList}>
                    <TasksHead at="timed" project={project} onProject={setProject} />
                    <NewTimed project={project} onDone={reread} />
                    <div class="k-tk-scroll">
                        {problem && (
                            <Note tone="warn">
                                {problem} <Button size="sm" onClick={reread}>{tr.chat.retry}</Button>
                            </Note>
                        )}
                        {!schedule && !problem && <SkeletonRows rows={4} label={tr.now.loading} />}
                        {timers.length > 0 && (
                            <ul class="k-tk-plain">
                                {timers.map((timer) => (
                                    <TimedRow key={timer.id} timer={timer} current={timer.id === id} onOpen={() => panel.openItem('tasks', 'timed', timer.id)} />
                                ))}
                            </ul>
                        )}
                        {schedule && timers.length === 0 && <p class="k-tk-none">{t.timedEmpty}</p>}
                        {offers.length > 0 && <Offered offers={offers} onDone={reread} />}
                    </div>
                </section>
                {open ? (
                    <TimedPane key={open.id} timer={open} onDone={reread} onClose={() => panel.openItem('tasks', 'timed', null)} />
                ) : (
                    <div class="k-tk-pane is-none">
                        <p>{id && schedule ? t.timedGone : timers.length > 0 ? t.timedChoose : ''}</p>
                    </div>
                )}
            </div>
        </div>
    );
}

function TimedRow({ timer, current, onOpen }: { timer: ClockTimerView; current: boolean; onOpen: () => void }) {
    return (
        <li class={`k-tk-row${current ? ' is-current' : ''}${timer.enabled ? '' : ' is-off'}`}>
            <span class="k-tk-ic">{timer.enabled ? <KClock size={18} /> : <KPause size={18} />}</span>
            <button type="button" class="k-tk-open" aria-current={current ? 'true' : undefined} onClick={onOpen}>
                <span class="k-tk-title">{timer.title || timer.task}</span>
                <span class="k-tk-line">{timer.rhythm}</span>
            </button>
            <span class="k-tk-end">
                <span class="k-tk-age">{timer.enabled ? timer.next && nextRun(timer.next) : tr.tasks.timedPaused}</span>
            </span>
        </li>
    );
}

/** Regular tasks DuoWave offers to take, with «Включить». */
function Offered({ offers, onDone }: { offers: ClockOffer[]; onDone: () => void }) {
    const t = tr.tasks;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const take = (id: string) => {
        setBusy(id);
        setProblem(null);
        api.takeClockOffer(id)
            .then(onDone)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    return (
        <section class="k-tk-group" aria-label={t.timedCan}>
            <h2 class="k-tk-cap">{t.timedCan}</h2>
            <ul>
                {offers.map((offer) => (
                    <li key={offer.id} class="k-tk-row has-go">
                        <span class="k-tk-ic">
                            <KClock size={18} />
                        </span>
                        <span class="k-tk-open">
                            <span class="k-tk-title">{offer.title}</span>
                            <span class="k-tk-line">{offer.rhythm}</span>
                        </span>
                        <span class="k-tk-end">
                            <button type="button" class="k-tk-go" aria-disabled={busy !== null || undefined} onClick={() => busy === null && take(offer.id)}>
                                {t.timedTake}
                            </button>
                        </span>
                    </li>
                ))}
            </ul>
            {problem && (
                <p class="k-small k-tk-add-said" role="alert">
                    {problem}
                </p>
            )}
        </section>
    );
}

// ─── Said here, answered here ────────────────────────────────────────────────────────────────

/** What came of a phrase sent from this page; the chat drops it once it is written there, here it stays. */
function useAnswer(thread: string | undefined, sent: number | null): Pending | null {
    const now = usePending({ thread }).find((item) => item.key === sent);
    const kept = useRef<Pending | null>(null);
    if (sent === null) kept.current = null;
    else if (now) kept.current = { ...now };
    return kept.current;
}

function Answer({ item }: { item: Pending | null }) {
    if (!item) return null;
    return (
        <div class="k-tk-heard" role="status">
            {item.error ? <p>{item.error}</p> : item.answer ? <Words text={item.answer} /> : <LiveLine doing={item.doing} since={item.at} />}
        </div>
    );
}

/** «Что делать и когда»: a phrase to the chat of the project chosen, or to the general one. */
function NewTimed({ project, onDone }: { project: string | null; onDone: () => void }) {
    const t = tr.tasks;
    const thread = project ?? undefined;
    const [text, setText] = useState('');
    const [sent, setSent] = useState<number | null>(null);
    const answer = useAnswer(thread, sent);
    const done = answer?.state === 'done';
    // The timer is there by the time the answer says so.
    useEffect(() => {
        if (done) onDone();
    }, [done]);
    const send = () => {
        const words = text.trim();
        if (!words) return;
        setSent(sendLine(words, { thread }, { typed: words }));
        setText('');
    };
    return (
        <form
            class="k-tk-add is-line"
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
        >
            <span class="k-tk-add-sign">
                <KPlus size={18} />
            </span>
            <LineInput value={text} onInput={setText} onEnter={send} placeholder={t.timedAdd} label={t.timedAddLabel} />
            <button type="submit" class="k-send" aria-label={tr.chat.send} aria-disabled={!text.trim() || undefined} onMouseDown={(event) => event.preventDefault()}>
                <KSend size={16} />
            </button>
            <Answer item={answer} />
        </form>
    );
}

/** The last run, when it is no task: what the assistant told in the chat, or why nothing came. */
function RunLine({ run, title, onOpen }: { run: ClockRun; title: string; onOpen: () => void }) {
    const told = run.how === 'told';
    const words = runWords(run);
    const lines = (
        <>
            <span class="k-tk-title">{run.at ? momentOf(run.at) : title}</span>
            <span class="k-tk-line">
                {told && <b>{tr.tasks.states.done}</b>}
                {told && words && ' · '}
                {words}
            </span>
        </>
    );
    return (
        <li class="k-tk-row">
            <Ring row={{ state: run.how === 'note' ? 'failed' : 'done', fresh: false }} />
            {told ? (
                <button type="button" class="k-tk-open" onClick={onOpen}>
                    {lines}
                </button>
            ) : (
                <span class="k-tk-open">{lines}</span>
            )}
        </li>
    );
}

// ─── An opened one ───────────────────────────────────────────────────────────────────────────

function TimedPane({ timer, onDone, onClose }: { timer: ClockTimerView; onDone: () => void; onClose: () => void }) {
    const t = tr.tasks;
    const panel = usePanel();
    const version = useTalkVersion();
    const { projects } = useThreads();
    const now = gatewayNow(panel.feed.skew, useSlowTick(true));
    const title = timer.title || timer.task;
    const openResult = useOpenResult(title);
    const [runs, setRuns] = useState<TaskRow[] | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<string | null>(null);
    const [sent, setSent] = useState<number | null>(null);
    const answer = useAnswer(timer.thread, sent);
    const changed = answer?.state === 'done';
    useEffect(() => {
        if (changed) onDone();
    }, [changed]);
    usePoll({
        version,
        deps: [timer.id],
        settle: 400,
        read: (signal) =>
            api
                .talkTasks({ timer: timer.id, limit: RUNS }, signal)
                .then((page) => !signal.aborted && setRuns(page.tasks))
                .catch(() => !signal.aborted && setRuns((known) => known ?? [])),
    });
    // The list of a project says who may change its timers; in the whole list they are the person's own.
    const may = timer.mayChange ?? true;
    const act = (what: string, does: () => Promise<unknown>, words: string | null = null) => {
        setBusy(what);
        setSaid(null);
        does()
            .then(() => {
                setSaid(words);
                onDone();
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const chat = projects?.find((one) => one.id === timer.thread);
    const items: SheetMenuItem[] = [];
    if (chat) items.push({ label: t.openChat(chat.title), act: () => openProject(chat.id) });
    if (may)
        items.push({
            label: t.delete,
            danger: true,
            act: () =>
                void ask({ title: t.timedDeleteTitle(title), text: t.timedDeleteAsk, ok: t.delete, danger: true }).then((yes) => {
                    if (yes) act('remove', () => api.removeClockTimer(timer.id).then(onClose));
                }),
        });
    const last = runs?.find((run) => run.results.length > 0);
    const ran = timer.ran && timer.ran.how !== 'task' ? timer.ran : null;
    return (
        <section class="k-tk-pane" aria-label={title}>
            <div class="k-tk-bar1">
                <button type="button" class="k-tk-back" onClick={onClose}>
                    <KBackIcon size={18} />
                    <span>{t.tabTimed}</span>
                </button>
                <span class="k-tk-gap" />
                {items.length > 0 && <MoreMenu title={title} items={items} />}
            </div>
            <div class="k-chat-scroll k-tk-in">
                <div class="k-tk-col">
                    <header class="k-tk-name">
                        <h2>{title}</h2>
                        <p>
                            <KClock size={16} />
                            <b>{timer.rhythm}</b>
                            <span>{timer.enabled ? timer.next && t.timedNext(nextRun(timer.next)) : t.timedPaused}</span>
                        </p>
                    </header>
                    {timer.task && timer.task !== title && <p class="k-tk-why">{timer.task}</p>}
                    {may && (
                        <div class="k-tk-verbs">
                            {timer.enabled && (
                                <Button icon={<KPlay size={16} />} busy={busy === 'run'} disabled={busy !== null} onClick={() => act('run', () => api.runClockTimer(timer.id), t.timedStarted)}>
                                    {t.timedRun}
                                </Button>
                            )}
                            <Button icon={timer.enabled ? <KPause size={16} /> : <KPlay size={16} />} busy={busy === 'switch'} disabled={busy !== null} onClick={() => act('switch', () => api.switchClockTimer(timer.id, !timer.enabled))}>
                                {timer.enabled ? t.timedOff : t.timedOn}
                            </Button>
                        </div>
                    )}
                    {said && (
                        <p class="k-small" role="status">
                            {said}
                        </p>
                    )}
                    {last && (
                        <>
                            <h3 class="k-tk-h">{t.timedLast}</h3>
                            <div class="k-tk-shelf">
                                {last.results.map((result) => (
                                    <ResultCard key={result.id} result={result} open={openResult} />
                                ))}
                            </div>
                        </>
                    )}
                    <h3 class="k-tk-h">{t.timedRuns}</h3>
                    {runs && runs.length === 0 && !ran && <p class="k-sub">{t.timedNever}</p>}
                    {runs && (runs.length > 0 || ran) && (
                        <ul class="k-tk-ul">
                            {ran && <RunLine run={ran} title={title} onOpen={() => (chat ? openProject(chat.id) : goPlace('chat'))} />}
                            {runs.map((run) => (
                                <TaskLine key={run.id} row={run} now={now} plain run project={false} onOpen={() => panel.openItem('tasks', taskTab(run.id), null)} />
                            ))}
                        </ul>
                    )}
                    <Answer item={answer} />
                </div>
            </div>
            {may && (
                <TalkLine thread={timer.thread} timer={timer.id} words={{ placeholder: t.timedSay, label: `${t.timedSay}: ${title}` }} wrap={(words) => t.timedAbout(title, words)} onSent={setSent} />
            )}
        </section>
    );
}
