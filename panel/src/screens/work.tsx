// Одна работа (docs/plans/router-and-works.md, «Устройство: пульт», «Работа»; этап 6а) — `#/works/<работа>/<вкладка>`.
// Сверху — что это и где она: вид, состояние, сколько идёт или чем кончилась, модель и расход; «Остановить» и
// «Добавить вдогонку»; открытый вопрос — с кнопками ответа. Ниже вкладки:
// - «Ход» — заявка и заметки вдогонку; у приложения мастерской — шаги агента (`/api/v1/workshop/drafts/{id}/activity`,
//   тот же «Ход работы», что в мастерской); у задачи приложения — её шаги (`/api/v1/tasks/{id}`); у инструмента — где
//   он сейчас; у всех — итог.
// - «Сделки» — сделки роутера этой работы: место, модель, причина, токены, доллары (`/api/v1/works/{id}/deals`).
// - «Где» — что известно о месте работы: шлюз, где попросили, кто делает, черновик и его папка, сервис или
//   приложение, модель и где она думает.
// Работа в рабочей папке (этап 3): в «Ходе» — агент, модель, строка хода, проверки папки и последнее сообщение агента;
// вкладка «Журнал» (screens/work-journal.tsx) — запуски и журнал выбранного; в «Где» — папка, ветка, рабочая копия,
// сессия агента и команда, которой она открывается в терминале; у кнопок — «Продолжить» и «Добавить вдогонку» (новый
// запуск в той же сессии).
// In the one interface (docs/plans/one-interface.md, stage 4) the page opens from the character's panel and is laid out
// with the kit; «‹ Работы» goes back to the panel's tab it came from.

import { useEffect, useState } from 'preact/hooks';

import { AppTaskLog, ApiError, DraftView, FolderWorkView, ModelDeal, WorkTaker, WorkView, api, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { KBackIcon, KCheck, KCopy } from '../kit/icons';
import { Button, Card, CardHead, Chip, Chips, Note, PageHead, Plan, Row, RowGroup, Section, Segments, SkeletonRows, StatusDot, TextArea, type SegmentItem } from '../kit/parts';
import { Answers, useWorkCard } from '../cards/answers';
import { answerOf, answerable, answersOf } from '../cards/answers-model';
import { usePoll } from '../poll';
import { elapsed, useSecondTick } from '../shell/agent-plaque';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { dealsMoney, moneyOf, outcomeWord, reasonWord, seatWord } from './spend';
import { AgentLog } from './workshop';
import { CourseStory } from './work-course';
import { Journal, useFolderRuns } from './work-journal';
import {
    ModelChip,
    WORKS_POLL_MS,
    dollars,
    endWord,
    gatewayNow,
    kindWord,
    placeWord,
    progressLine,
    spentLine,
    systemTitle,
    takeThemeOn,
    tokensShort,
    toneOf,
    useSystems,
    waitLine,
} from './works';
import '../kit/areas/face.css';
import '../kit/areas/work-page.css';

/** Вкладки работы: у работы в рабочей папке между «Ходом» и «Сделками» — «Журнал» её запусков. */
type WorkTab = 'progress' | 'journal' | 'deals' | 'where';
const TABS: WorkTab[] = ['progress', 'deals', 'where'];
const FOLDER_TABS: WorkTab[] = ['progress', 'journal', 'deals', 'where'];

/** Время шлюза (мс) — по часам этого браузера: «14:05». */
function at(ms: number, skew: number): string {
    return formatDate(ms - skew, { hour: '2-digit', minute: '2-digit' });
}

/** День и время по часам браузера: «15 нояб., 14:05». */
function dayAt(ms: number, skew: number): string {
    return formatDate(ms - skew, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
}

/** «‹ Задачи»: back to the list of «Задачи» (docs/plans/simpler-hub.md, decision 4). */
function useBack(): () => void {
    const panel = usePanel();
    return () => panel.go('tasks', '');
}

export function WorkPage({ id }: { id: string }) {
    const panel = usePanel();
    const back = useBack();
    const picked = panel.link.item as WorkTab | undefined;
    const [work, setWork] = useState<WorkView | null>(null);
    const tabs = work?.kind === 'folder' ? FOLDER_TABS : TABS;
    const tab: WorkTab = picked && tabs.includes(picked) ? picked : 'progress';
    const [problem, setProblem] = useState<string | null>(null);
    const [missing, setMissing] = useState(false);
    const live = work?.state === 'working' || work?.state === 'queued';
    const reread = usePoll({
        every: live ? WORKS_POLL_MS : 0,
        version: panel.version,
        settle: 1000,
        deps: [id],
        read: (signal) =>
            api
                .work(id, signal)
                .then((fresh) => {
                    if (signal.aborted) return;
                    setWork(fresh);
                    setProblem(null);
                })
                .catch((e) => {
                    if (signal.aborted) return;
                    if (e instanceof ApiError && e.status === 404) setMissing(true);
                    else setProblem(problemOf(e));
                }),
    });
    // «‹ Задачи»: a quiet link back where it came from (owner 18.12), not a pill.
    const backButton = (
        <button type="button" class="k-work-back" onClick={back}>
            <KBackIcon size={16} />
            {tr.hub.tasks}
        </button>
    );
    if (!work)
        return (
            <div class="k-page k-work-page">
                {backButton}
                {missing ? <Note>{tr.router.notFound}</Note> : problem ? <Note tone="warn">{problem}</Note> : <SkeletonRows rows={4} label={tr.router.reading} />}
            </div>
        );
    const label = (entry: WorkTab) =>
        entry === 'progress' ? tr.router.tabProgress : entry === 'journal' ? tr.router.tabJournal : entry === 'deals' ? tr.router.tabDeals : tr.router.tabWhere;
    const items: Array<SegmentItem<WorkTab>> = tabs.map((entry) => ({ id: entry, label: label(entry) }));
    return (
        <div class="k-page k-work-page">
            {backButton}
            <Head work={work} onChanged={reread} />
            <Segments<WorkTab> size="sm" items={items} value={tab} label={tr.router.tabsLabel} onChange={(next) => panel.openItem('works', id, next === 'progress' ? null : next, {}, true)} />
            {tab === 'progress' && <Progress work={work} />}
            {tab === 'journal' && <Journal work={work} />}
            {tab === 'deals' && <Deals work={work} />}
            {tab === 'where' && <Where work={work} />}
        </div>
    );
}

/** Название системы работ, что умеет показать свою работу у себя («открой»); не умеет или не система — null. */
function useOpenIn(system: string | undefined): string | null {
    const [title, setTitle] = useState<string | null>(null);
    useEffect(() => {
        setTitle(null);
        if (!system) return;
        const abort = new AbortController();
        api.workSystems(abort.signal)
            .then(({ systems }) => {
                const found = systems.find((entry) => entry.id === system);
                setTitle(found?.can.open ? found.title : null);
            })
            .catch(() => undefined);
        return () => abort.abort();
    }, [system]);
    return title;
}

/**
 * The answers of the work's question: the hub's, as everywhere (the stage's hand check of 11.12, finding 9). Its card
 * comes from the hub's feed; one with no answers says how it is answered (by voice). A yes to a theme takes it onto the
 * panel once installed.
 */
function WorkAnswers({ work, onAnswered }: { work: WorkView; onAnswered: (said: string) => void }) {
    const item = useWorkCard(work.id);
    if (!item) return null;
    if (!answerable(answersOf(item.card)))
        return typeof item.card.empty === 'string' && item.card.empty ? <p class="k-sub">{item.card.empty}</p> : null;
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

/** Шапка работы: название, состояние и время, кто делает и модель, открытый вопрос, действия. */
function Head({ work, onChanged }: { work: WorkView; onChanged: () => void }) {
    const panel = usePanel();
    const going = work.state === 'working';
    const queued = work.state === 'queued';
    const tick = useSecondTick(going || queued);
    const now = gatewayNow(panel.feed.skew, tick);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<{ text: string; failed: boolean } | null>(null);
    const [noteOpen, setNoteOpen] = useState(false);
    const [note, setNote] = useState('');
    // Вдогонку — работе, что делает вещь (мастерская): пока она идёт или ждёт, или ответом на её вопрос — новая версия.
    // Работе в папке — всегда: идёт — заметка ждёт конца запуска; кончилась — новый запуск в той же сессии.
    const folder = work.kind === 'folder';
    // The work's system from the registry: its own name («Hermes», not «система работ») and what it takes.
    const systems = useSystems(work.kind === 'system' ? (work.system ?? '') : '');
    const system = systems?.find((entry) => entry.id === work.system);
    // A system that takes words after its turn (an agent of its own): on the way, or a new work after the end.
    const mayAdd =
        (work.kind === 'app' && (going || queued || work.group === 'asking')) ||
        folder ||
        (work.kind === 'system' && !!system?.can.tellAfter);
    // «Продолжить» — работе в папке, которую прервали, остановили или которая не доделана: та же сессия агента.
    const mayGoOn = folder && ['interrupted', 'stopped', 'unfinished', 'failed'].includes(work.state);
    // «Открыть в bb»: работу системы — в ней самой, её командой на компьютере, где она стоит (проверка руками 27.11).
    const openIn = useOpenIn(work.system);
    // «Передать…» (docs/plans/course-and-lessons.md, section 3): a work in a folder or a system's, to another system or
    // agent, any time. The new work gets the brief, this one stops. A build is the Workshop's own: not handed.
    const mayHand = folder || work.kind === 'system';
    const [handOpen, setHandOpen] = useState(false);
    const act = (key: string, job: () => Promise<{ said: string }>) => {
        setBusy(key);
        setSaid(null);
        job()
            .then((reply) => setSaid({ text: reply.said, failed: false }))
            .catch((e) => setSaid({ text: problemOf(e), failed: true }))
            .finally(() => {
                setBusy(null);
                onChanged();
            });
    };
    const stop = async () => {
        const sure = await ask({
            title: tr.router.stopTitle,
            text: queued ? tr.router.stopQueuedText(work.title) : tr.router.stopText(work.title),
            ok: tr.router.stop,
            danger: true,
        });
        if (sure) act('stop', () => api.workDo(work.id, 'stop'));
    };
    const send = () => {
        const text = note.trim();
        if (!text) return;
        act('note', () =>
            api.workNotes(work.id, text).then((reply) => {
                setNote('');
                setNoteOpen(false);
                return reply;
            }),
        );
    };
    const when = going
        ? [progressLine(work), tr.router.since(elapsed(now - work.startedAt))]
        : queued
          ? [waitLine(work.wait, panel.feed.skew), tr.router.queuedFor(elapsed(now - work.startedAt))]
          : [endWord(work), work.endedAt ? dayAt(work.endedAt, panel.feed.skew) : null];
    const lines = [...when, spentLine(work.spent, work)].filter((line): line is string => !!line && line.trim() !== '');
    const who = work.kind === 'system' && work.system ? systemTitle(work.system, systems) : kindWord(work.kind);
    return (
        <section class="k-face-work-head" aria-label={work.title}>
            <PageHead
                title={work.title}
                lead={
                    <span class="k-face-work-state">
                        <StatusDot tone={toneOf(work)} />
                        {lines.join(' · ')}
                    </span>
                }
            />
            <Chips>
                <Chip tone="outline">{who}</Chip>
                {work.kind === 'app' && <Chip tone="outline">{tr.workshop.title}</Chip>}
                {work.outside && <Chip tone="outline">{tr.router.beganOutside}</Chip>}
                <ModelChip model={work.model} />
            </Chips>
            {work.group === 'asking' && (
                <Card>
                    <p class="k-text">{work.result?.line ?? work.question?.text}</p>
                    <WorkAnswers
                        work={work}
                        onAnswered={(text) => {
                            if (text) setSaid({ text, failed: false });
                            onChanged();
                        }}
                    />
                </Card>
            )}
            {(going || queued || mayAdd || mayGoOn || openIn || mayHand) && !noteOpen && !handOpen && (
                <div class="k-card-actions">
                    {mayGoOn && (
                        <Button size="sm" kind="dark" busy={busy === 'goOn'} disabled={busy !== null} onClick={() => act('goOn', () => goOn(work, (id) => panel.go('works', id)))}>
                            {tr.router.goOn}
                        </Button>
                    )}
                    {(going || queued) && (
                        <Button size="sm" busy={busy === 'stop'} disabled={busy !== null} onClick={() => void stop()}>
                            {tr.router.stop}
                        </Button>
                    )}
                    {openIn && (
                        <Button size="sm" busy={busy === 'show'} disabled={busy !== null} onClick={() => act('show', () => api.workDo(work.id, 'show'))}>
                            {tr.router.openIn(openIn)}
                        </Button>
                    )}
                    {mayAdd && (
                        <Button size="sm" kind="outline" disabled={busy !== null} onClick={() => setNoteOpen(true)}>
                            {tr.router.addNote}
                        </Button>
                    )}
                    {mayHand && (
                        <Button size="sm" kind="outline" disabled={busy !== null} onClick={() => setHandOpen(true)}>
                            {tr.router.hand}
                        </Button>
                    )}
                </div>
            )}
            {handOpen && (
                <HandPicker
                    work={work}
                    busy={busy}
                    onPick={(to) => {
                        setHandOpen(false);
                        act('hand', () => handTo(work.id, to));
                    }}
                    onCancel={() => setHandOpen(false)}
                />
            )}
            {noteOpen && (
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
                        placeholder={tr.router.notePlaceholder}
                        aria-label={tr.router.notePlaceholder}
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
                        <Button type="submit" kind="dark" busy={busy === 'note'} disabled={!note.trim()}>
                            {tr.router.noteSend}
                        </Button>
                        <Button disabled={busy !== null} onClick={() => setNoteOpen(false)}>
                            {tr.router.noteCancel}
                        </Button>
                    </div>
                </form>
            )}
            {said && (
                <Note tone={said.failed ? 'warn' : undefined}>
                    <span role={said.failed ? 'alert' : 'status'}>{said.text}</span>
                </Note>
            )}
        </section>
    );
}

/**
 * «Продолжить» работу в папке: шлюз заводит ей новую запись с той же целью (та же сессия агента) — страница переходит на
 * неё.
 */
async function goOn(work: WorkView, open: (id: string) => void): Promise<{ said: string }> {
    const reply = await api.workDo(work.id, 'continue');
    const fresh = (await api.worksIn([]).catch(() => [] as WorkView[]))
        .filter((other) => other.id !== work.id && other.target === work.target && other.executor === work.executor)
        .sort((a, b) => b.startedAt - a.startedAt)[0];
    if (fresh) open(fresh.id);
    return reply;
}

/** «Передать…»: who can take the work now (systems of works that take a brief, the panel's agents), one button each. */
function HandPicker({ work, busy, onPick, onCancel }: { work: WorkView; busy: string | null; onPick: (to: string) => void; onCancel: () => void }) {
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
            {!takers ? (
                !problem && <SkeletonRows rows={2} label={tr.router.reading} />
            ) : takers.length === 0 ? (
                <Note>{tr.router.handNone}</Note>
            ) : null}
            <div class="k-card-actions">
                {(takers ?? []).map((taker, at) => (
                    <Button key={taker.id} kind={at === 0 ? 'dark' : 'outline'} disabled={busy !== null} onClick={() => onPick(taker.id)}>
                        {taker.title}
                    </Button>
                ))}
                <Button disabled={busy !== null} onClick={onCancel}>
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

// ─── «Ход» ──────────────────────────────────────────────────────────────────────────────────────────────────────

/** Где просили: этот компьютер или колонка по имени. */
function askedWhere(device: string, stations: { device: string; name: string }[] | null): string {
    if (device === 'computer') return tr.router.whereComputer;
    return tr.router.whereStation(stations?.find((station) => station.device === device)?.name ?? device);
}

function Progress({ work }: { work: WorkView }) {
    const panel = usePanel();
    const skew = panel.feed.skew;
    const how = work.origin.activator === 'text' ? tr.router.howText : work.origin.via === 'voice' ? tr.router.howVoice : tr.router.howButton;
    const plan = work.plan;
    return (
        <>
            {plan && plan.entries.length > 0 && (
                // The agent's plan, as on the project's card: where the work is, at a glance (owner 18.12).
                <Section title={tr.hub.workPlan} aside={plan.total ? `${plan.done} / ${plan.total}` : undefined}>
                    <Card>
                        <Plan
                            entries={plan.entries}
                            waits={work.group === 'asking' ? work.question?.entry : undefined}
                            label={tr.hub.workPlan}
                            words={{ working: tr.projects.entryWorking, waits: tr.projects.entryWaits, skipped: tr.projects.entrySkipped, yours: tr.projects.entryYours }}
                        />
                    </Card>
                </Section>
            )}
            <Section title={tr.router.asked}>
                <Card>
                    {/* У приложения мастерской заявка — всё желание; у фонового дела — его название, а `brief` — сервис и
                        инструмент или приложение задачи. */}
                    <p class="k-text k-face-pre">{['app', 'folder', 'system'].includes(work.kind) ? work.brief : work.title}</p>
                    {work.kind === 'tool' && <p class="k-sub">{work.brief}</p>}
                    {work.kind === 'task' && <p class="k-sub">{tr.router.taskOf(work.brief)}</p>}
                    <p class="k-small">{tr.router.askedHow(how, askedWhere(work.origin.device, panel.stations), dayAt(work.startedAt, skew))}</p>
                </Card>
            </Section>
            {work.notes.length > 0 && (
                <Section title={tr.router.notes}>
                    <RowGroup>
                        {work.notes.map((note) => (
                            <Row key={note.at} compact title={note.text} sub={note.readAt ? tr.router.noteRead : tr.router.noteUnread} value={at(note.at, skew)} />
                        ))}
                    </RowGroup>
                </Section>
            )}
            {work.kind === 'app' && work.target && <AgentLog id={work.target} title={work.title} />}
            {work.kind === 'folder' && <FolderProgress work={work} />}
            {work.kind === 'task' && work.target && <TaskSteps id={work.target} going={work.state === 'working'} />}
            {work.kind === 'tool' && work.state === 'working' && work.step && (
                <Section title={tr.router.toolStep}>
                    <Card>
                        <p class="k-text k-face-pre">{work.step}</p>
                    </Card>
                </Section>
            )}
            <Result work={work} />
            <CourseStory work={work.id} />
        </>
    );
}

/** Работа в рабочей папке: агент и модель, строка хода, проверки папки, последнее сообщение агента. */
function FolderProgress({ work }: { work: WorkView }) {
    const { folder } = useFolderRuns(work);
    if (!folder) return null;
    const checks = folder.checks ?? [];
    return (
        <Section title={folder.agentTitle} aside={[folder.folderName, folder.model].filter(Boolean).join(' · ')}>
            {work.state === 'working' && work.step && (
                <Card>
                    <p class="k-text k-face-pre">{work.step}</p>
                </Card>
            )}
            {(checks.length > 0 || folder.checksSkipped) && (
                <>
                    <h3 class="k-section-title k-face-sub-title">{tr.router.folderChecksTitle}</h3>
                    {folder.checksSkipped ? (
                        <Note>{tr.router.choreChecksSkipped}</Note>
                    ) : (
                        <RowGroup>
                            {checks.map((check) => (
                                <div key={check.command} class="k-row is-top">
                                    <StatusDot tone={check.ok ? 'ok' : 'danger'} />
                                    <div class="k-row-main">
                                        <span class="k-row-t">
                                            <code class="k-mono">{check.command}</code>
                                        </span>
                                        <span class="k-row-s">{check.ok ? tr.router.checkPassed : tr.router.checkFailed}</span>
                                        {!check.ok && check.tail && (
                                            <details class="k-face-more-text">
                                                <summary>{tr.router.toolOutput}</summary>
                                                <pre class="k-face-code">{check.tail}</pre>
                                            </details>
                                        )}
                                    </div>
                                </div>
                            ))}
                        </RowGroup>
                    )}
                </>
            )}
            {folder.last && (
                <>
                    <h3 class="k-section-title k-face-sub-title">{tr.router.folderLast}</h3>
                    <Card>
                        <p class="k-text k-face-pre">{folder.last}</p>
                    </Card>
                </>
            )}
        </Section>
    );
}

/** Шаги задачи приложения: проценты и слова по времени; пока идёт — перечитываются. */
function TaskSteps({ id, going }: { id: string; going: boolean }) {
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
        <Section title={tr.router.taskLog}>
            <RowGroup>
                {task.log.map((step, index) => (
                    <Row key={index} compact title={step.percent !== undefined ? `${step.percent}% ${step.text}` : step.text} value={at(step.at, panel.feed.skew)} />
                ))}
            </RowGroup>
            {task.error && <Note tone="warn">{task.error}</Note>}
        </Section>
    );
}

/** Итог работы: строка шлюза, пересказ и то, что пришло (фоновые дела). */
function Result({ work }: { work: WorkView }) {
    const result = work.result;
    if (!result) return null;
    const data = result.data && result.data.length > 4000 ? `${result.data.slice(0, 4000)}…` : result.data;
    return (
        <Section title={tr.router.result} aside={endWord(work)}>
            <Card>
                <p class="k-text k-face-pre">{result.line}</p>
                {result.summary && (
                    <>
                        <h3 class="k-section-title">{tr.router.retold}</h3>
                        <p class="k-text k-face-pre">{result.summary}</p>
                    </>
                )}
                {data && (
                    <details class="k-face-more-text" open={!result.summary}>
                        <summary>{tr.router.data}</summary>
                        <pre class="k-face-code">{data}</pre>
                    </details>
                )}
            </Card>
        </Section>
    );
}

// ─── «Сделки» ───────────────────────────────────────────────────────────────────────────────────────────────────

/** Время сделки: сегодня — «14:05», раньше — «15 нояб., 14:05». */
function dealTime(ms: number, skew: number): string {
    const ours = ms - skew;
    return new Date(ours).toDateString() === new Date().toDateString() ? at(ms, skew) : dayAt(ms, skew);
}

/** Сделка строкой: модель и место, причина и где думает, токены и время, деньги справа. */
function DealLine({ deal, skew }: { deal: ModelDeal; skew: number }) {
    const cache = deal.tokens.cacheRead + deal.tokens.cacheWrite;
    // Дома — это скажут деньги справа («дома, бесплатно»): место не повторяем.
    const notes = [seatWord(deal.seat), reasonWord(deal.reason), deal.billing === 'local' ? null : placeWord(deal.place), outcomeWord(deal.outcome, deal.ms)].filter(Boolean);
    const money = moneyOf(deal.usdMicro, deal.billing);
    return (
        <Row
            compact
            title={deal.model}
            sub={
                <>
                    {notes.join(' · ')}
                    <br />
                    {`${dealTime(deal.at, skew)} · ${tr.router.dealTokens(tokensShort(deal.tokens.input), tokensShort(deal.tokens.output), cache ? tokensShort(cache) : '')}`}
                </>
            }
            value={
                <span class="k-face-money">
                    <span class="k-num">{money.main}</span>
                    {money.sub && <span class="k-small">{money.sub}</span>}
                </span>
            }
        />
    );
}

function Deals({ work }: { work: WorkView }) {
    const panel = usePanel();
    const [deals, setDeals] = useState<ModelDeal[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    usePoll({
        version: panel.version,
        settle: 1500,
        deps: [work.id],
        read: (signal) =>
            api
                .workDeals(work.id, signal)
                .then((answer) => {
                    if (signal.aborted) return;
                    setDeals(answer.deals);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });
    const skew = panel.feed.skew;
    // On top, what it all came to (owner 18.12): how many answers, what they cost, the tokens, how many at home.
    const sum = deals && deals.length > 0 ? deals.reduce((all, deal) => all + deal.tokens.input + deal.tokens.output, 0) : 0;
    const home = deals ? deals.filter((deal) => deal.billing === 'local' || deal.place === 'home').length : 0;
    const usd = deals ? deals.reduce((all, deal) => all + (deal.usdMicro ?? 0), 0) : 0;
    return (
        <Section label={tr.router.tabDeals}>
            {deals && deals.length > 0 && (
                <div class="k-work-stats">
                    <span class="k-work-stat">
                        <b class="k-num">{deals.length}</b>
                        <small>{tr.router.tabDeals}</small>
                    </span>
                    <span class="k-work-stat" title={dealsMoney(deals)}>
                        <b class="k-num">{usd === 0 ? tr.router.moneyFree : dollars(usd)}</b>
                        <small>{tr.hub.workCost}</small>
                    </span>
                    <span class="k-work-stat">
                        <b class="k-num">{tokensShort(sum)}</b>
                        <small>{tr.hub.workTokens}</small>
                    </span>
                    <span class="k-work-stat">
                        <b class="k-num">{`${home} / ${deals.length}`}</b>
                        <small>{tr.hub.workAtHome}</small>
                    </span>
                </div>
            )}
            {problem && <Note tone="warn">{problem}</Note>}
            {!deals ? (
                !problem && <SkeletonRows rows={3} label={tr.router.reading} />
            ) : deals.length === 0 ? (
                <Note>{work.state === 'working' ? tr.router.noDealsGoing : tr.router.noDeals}</Note>
            ) : (
                <RowGroup>
                    {deals.map((deal) => (
                        <DealLine key={deal.id} deal={deal} skew={skew} />
                    ))}
                </RowGroup>
            )}
            <p class="k-small k-work-about">{tr.router.dealsAbout}</p>
        </Section>
    );
}

// ─── «Где» ──────────────────────────────────────────────────────────────────────────────────────────────────────

/** «Скопировать» у пути и имени: путь черновика открывают в терминале или редакторе. */
export function CopyButton({ text }: { text: string }) {
    const [done, setDone] = useState(false);
    const copy = () =>
        void navigator.clipboard
            ?.writeText(text)
            .then(() => {
                setDone(true);
                window.setTimeout(() => setDone(false), 1500);
            })
            .catch(() => undefined);
    return (
        <Button size="sm" onClick={copy}>
            {done ? tr.router.copied : tr.router.copy}
        </Button>
    );
}

/** A small copy button beside a path or a command: a tick for a moment once copied. */
function CopyIcon({ text, name }: { text: string; name: string }) {
    const [done, setDone] = useState(false);
    const copy = () =>
        void navigator.clipboard
            ?.writeText(text)
            .then(() => {
                setDone(true);
                window.setTimeout(() => setDone(false), 1500);
            })
            .catch(() => undefined);
    return (
        <button type="button" class="k-work-copy" aria-label={tr.hub.workCopy(name)} title={done ? tr.router.copied : tr.router.copy} onClick={copy}>
            {done ? <KCheck size={14} /> : <KCopy size={14} />}
        </button>
    );
}

/** «Где» работы в папке: папка, ветка, откуда начата, рабочая копия, агент, сессия и команда для терминала. */
function folderRows(folder: FolderWorkView): Array<[string, string, boolean?]> {
    const rows: Array<[string, string, boolean?]> = [
        [tr.router.whereFolder, folder.folderName],
        [tr.router.whereBranch, folder.fetched ? folder.branch : `${folder.branch} · ${tr.router.whereBranchNotYet}`, true],
    ];
    if (folder.base) rows.push([tr.router.whereBase, folder.baseCommit ? `${folder.base} · ${folder.baseCommit.slice(0, 8)}` : folder.base]);
    rows.push(folder.copy ? [tr.router.whereCopy, folder.copy, true] : [tr.router.whereCopy, tr.router.whereCopyGone]);
    rows.push([tr.router.whereAgent, folder.agentTitle]);
    if (folder.billing) rows.push([tr.router.wherePays, folder.billing === 'plan' ? tr.router.paysPlan : folder.billing === 'key' ? tr.router.paysKey : folder.billing]);
    if (folder.session) rows.push([tr.router.whereSession, folder.session, true]);
    if (folder.resumeCommand) rows.push([tr.router.whereResume, folder.resumeCommand, true]);
    return rows;
}

function Where({ work }: { work: WorkView }) {
    const panel = usePanel();
    const { folder } = useFolderRuns(work);
    const [draft, setDraft] = useState<DraftView | null>(null);
    const [dir, setDir] = useState<string | null>(null);
    const target = work.kind === 'app' ? work.target : undefined;
    useEffect(() => {
        if (!target) return;
        let alive = true;
        api.workshopDraft(target)
            .then((view) => alive && setDraft(view))
            .catch(() => undefined);
        api.workshop()
            .then((view) => alive && setDir(view.dir))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [target]);
    const station = panel.health?.placement?.role === 'station';
    const who =
        work.kind === 'app'
            ? tr.router.whoWorkshop
            : work.kind === 'tool'
              ? tr.router.whoTool
              : work.kind === 'task'
                ? tr.router.whoTask
                : work.kind === 'folder'
                  ? tr.router.whoFolder
                  : work.executor;
    const rows: Array<[string, string, boolean?]> = [
        [tr.router.whereNumber, tr.router.whereNumberValue(work.id)],
        [tr.router.whereGateway, station ? tr.router.whereGatewayStation : tr.router.whereGatewayPc],
        [tr.router.whereAsked, askedWhere(work.origin.device, panel.stations)],
        [tr.router.whereWho, who],
    ];
    if (work.kind === 'app' && target) {
        rows.push([tr.router.whereDraft, target, true]);
        if (dir) rows.push([tr.router.whereDraftDir, `${dir.replace(/\/$/, '')}/${target}`, true]);
        if (draft) rows.push([tr.router.whereOnDesk, draft.installed ? tr.router.whereOnDeskYes(draft.installed) : tr.router.whereOnDeskNo]);
    }
    if (work.kind === 'folder' && folder) rows.push(...folderRows(folder));
    if (work.kind === 'tool') rows.push([tr.router.whereService, work.brief]);
    if (work.kind === 'task') {
        rows.push([tr.router.whereApp, work.brief, true]);
        if (work.target) rows.push([tr.router.whereTask, work.target, true]);
    }
    rows.push([tr.router.whereModel, work.model ? `${work.model.model} · ${work.model.provider}` : tr.router.whereModelNone]);
    const place = placeWord(work.model?.place);
    if (place) rows.push([tr.router.wherePlace, place]);
    return (
        <Section label={tr.router.tabWhere}>
            {/* Name at the left, value at the right, as a sheet of facts (owner 18.12); a path or a command copies. */}
            <dl class="k-work-facts">
                {rows.map(([name, value, code]) => (
                    <div key={name} class={`k-work-fact${code ? ' is-code' : ''}`}>
                        <dt>{name}</dt>
                        <dd>
                            {code ? <code class="k-mono">{value}</code> : value}
                            {code && <CopyIcon text={value} name={name} />}
                        </dd>
                    </div>
                ))}
            </dl>
            {work.kind === 'folder' && folder?.resumeCommand && <p class="k-small k-work-about">{tr.router.whereResumeHint}</p>}
        </Section>
    );
}
