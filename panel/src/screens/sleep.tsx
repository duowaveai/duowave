// «За ночь» and «Сон и рефлексия» of the page «Память» (docs/plans/memory.md, «Сон и рефлексия»; laid out with the kit
// in docs/plans/one-interface.md, stage 6). The sleep is the gateway's night work in parts. The reflection thinks the
// talks over at night, puts the records in order and writes the day's summary and the character's diary. «Уроки работ»
// (on a computer) proposes lessons of the work folders, accepted or rejected here. Any change can be undone, the whole
// night rolled back. Both are off by default (the owner's decision of 12.11). To look needs memory.view, to change
// memory.manage.

import type { ComponentChildren, JSX } from 'preact';
import { useState } from 'preact/hooks';

import {
    api,
    can,
    problemOf,
    Lesson,
    MemoryChange,
    MemoryModel,
    ReflectionView,
    SleepNote,
    SleepPartReport,
    SleepRun,
    SleepRunDetail,
    SleepView,
    type SenseNightState,
} from '../api';
import { formatDate, language, tr } from '../i18n';
import { KClock, KClose, KEdit, KFile, KLink, KMemory, KSparkle, KUser } from '../kit/icons';
import { Button, Chip, Note, Row, RowGroup, Section, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { TimeField } from '../kit/time-field';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { Sheet } from '../ui/sheet';
import { clockOwner } from '../words';
import { KHome, KMoon, KUndo } from './char-icons';
import { thresholdMove } from './set/sense-words';
import '../kit/areas/set-char.css';

/** «2026-11-13» → «13 ноября». */
function longDay(day: string): string {
    const [year, month, date] = day.split('-').map(Number);
    return year && month && date ? formatDate(new Date(year, month - 1, date), { day: 'numeric', month: 'long' }) : day;
}

/** «2026-11-13» → «13.11». */
function shortDay(day: string): string {
    const [year, month, date] = day.split('-').map(Number);
    return year && month && date ? formatDate(new Date(year, month - 1, date), { day: '2-digit', month: '2-digit' }) : day;
}

/** «4:07» by the clock of this browser. */
function clock(iso: string): string {
    return formatDate(new Date(iso), { hour: 'numeric', minute: '2-digit' });
}

function nightTitle(run: SleepRun): string {
    return run.trigger === 'manual'
        ? tr.sleep.nightManual(shortDay(run.night), clock(run.startedAt))
        : tr.sleep.nightAt(shortDay(run.night));
}

/** What a night did, in one line for the list. */
function nightLine(run: SleepRun): string {
    if (run.state === 'running') return tr.sleep.running;
    if (run.rolledBackAt) return tr.sleep.rolledBack;
    const part = run.parts.find((report) => report.state !== 'nothing') ?? run.parts[0];
    return part ? part.summary : tr.sleep.didNothing;
}

const states = (): Record<SleepPartReport['state'], string> => ({
    done: tr.sleep.stateDone,
    nothing: tr.sleep.stateNothing,
    waiting: tr.sleep.stateWaiting,
    failed: tr.sleep.stateFailed,
});

const stateTone = (state: SleepPartReport['state']): 'ok' | 'warn' | undefined =>
    state === 'done' ? 'ok' : state === 'failed' || state === 'waiting' ? 'warn' : undefined;

/** A change of «Порядок»: an icon and words. */
function orderRow(change: MemoryChange): { icon: JSX.Element; title: string } {
    const said = tr.sleep.quote(change.summary);
    switch (change.action) {
        case 'merge':
            return { icon: <KLink size={16} />, title: tr.sleep.orderMerge(said) };
        case 'close':
            return { icon: <KClose size={16} />, title: tr.sleep.orderClose(said) };
        case 'past':
            return { icon: <KFile size={16} />, title: tr.sleep.orderPast(said) };
        case 'date':
            return { icon: <KClock size={16} />, title: tr.sleep.orderDate(said) };
        case 'alias':
            return { icon: <KUser size={16} />, title: tr.sleep.orderAlias(change.summary) };
        case 'importance':
            return { icon: <KSparkle size={16} />, title: tr.sleep.orderImportance(said) };
        default:
            return { icon: <KEdit size={16} />, title: tr.sleep.orderRewrite(said) };
    }
}

function noteTitle(note: SleepNote): string {
    return note.characterId
        ? tr.sleep.diary(note.characterTitle ?? note.characterId, shortDay(note.day))
        : tr.sleep.homeSummary(shortDay(note.day));
}

// ───────── «За ночь» ─────────

/** «Память» → «За ночь»: the list of nights; a night's report opens as a window. */
export function NightTab({
    night,
    onOpen,
    onBack,
    onSettings,
}: {
    night: string | null;
    onOpen: (id: string) => void;
    onBack: () => void;
    onSettings: () => void;
}) {
    return (
        <>
            <NightList onOpen={onOpen} onSettings={onSettings} />
            {night && <NightWindow key={night} id={night} onClose={onBack} />}
        </>
    );
}

/** Memory waits for a model: on, talks are there, and nothing to think with. The link leads to the choice. */
function waitsForModel(reflection: ReflectionView | null): boolean {
    return !!reflection && reflection.enabled && reflection.pending > 0 && !!reflection.waiting;
}

function NightList({ onOpen, onSettings }: { onOpen: (id: string) => void; onSettings: () => void }) {
    const t = tr.sleep;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [runs, setRuns] = useState<SleepRun[] | null>(null);
    const [sleep, setSleep] = useState<SleepView | null>(null);
    const [reflection, setReflection] = useState<ReflectionView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const reread = usePoll({
        every: 20_000,
        version: panel.version,
        read: (signal) =>
            Promise.all([api.sleepRuns(30, signal), api.sleep(signal), api.reflection(signal)])
                .then(([list, view, mind]) => {
                    if (signal.aborted) return;
                    setRuns(list);
                    setSleep(view);
                    setReflection(mind);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    const act = (job: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        job()
            .then(reread)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const running = sleep?.running ?? null;
    const line = sleep
        ? [
              t.sleepAt(sleep.time, clockOwner()),
              running ? t.sleepingNow : (sleep.whyNot ?? (reflection && reflection.pending > 0 ? t.pendingList(reflection.pending) : '')),
          ]
              .filter(Boolean)
              .join(' ')
        : null;
    return (
        <>
            {reflection && !reflection.enabled && (
                <Section label={t.offTitle} group>
                    <Row
                        icon={
                            <Tile>
                                <KMoon size={16} />
                            </Tile>
                        }
                        title={t.offTitle}
                        sub={t.offAbout}
                        end={
                            manage ? (
                                <Button size="sm" disabled={busy} onClick={() => act(() => api.setReflection({ enabled: true }))}>
                                    {t.turnOn}
                                </Button>
                            ) : undefined
                        }
                    />
                </Section>
            )}
            <Section
                title={t.nights}
                aside={
                    manage && (
                        <Button
                            size="sm"
                            kind="ghost"
                            icon={<KMoon size={16} />}
                            busy={!!running}
                            disabled={busy || !!running || !!sleep?.whyNot}
                            onClick={() => act(() => api.runSleep().then(({ id }) => onOpen(id)))}
                        >
                            {running ? t.sleeping : t.runNow}
                        </Button>
                    )
                }
            >
                {line && (
                    <p class="k-sub k-set-char-hint">
                        {line}
                        {waitsForModel(reflection) && (
                            <>
                                {' '}
                                <button type="button" class="k-set-char-link" onClick={onSettings}>
                                    {t.pickModel}
                                </button>
                            </>
                        )}
                    </p>
                )}
                {problem && (
                    <p class="k-small k-set-char-error" role="alert">
                        {problem}
                    </p>
                )}
                {!runs ? (
                    <SkeletonRows rows={3} icon label={t.reading} />
                ) : runs.length === 0 ? (
                    <Note>{t.noNights}</Note>
                ) : (
                    <RowGroup>
                        {runs.map((run) => (
                            <Row
                                key={run.id}
                                icon={
                                    <Tile>
                                        <KMoon size={16} />
                                    </Tile>
                                }
                                title={nightTitle(run)}
                                sub={nightLine(run)}
                                value={run.state === 'partial' && !run.rolledBackAt ? <Chip tone="warn">{t.unfinished}</Chip> : undefined}
                                onClick={() => onOpen(run.id)}
                            />
                        ))}
                    </RowGroup>
                )}
            </Section>
        </>
    );
}

/** A night's report as a window: its parts, what changed (each change undone alone), the whole night rolled back. */
function NightWindow({ id, onClose }: { id: string; onClose: () => void }) {
    const t = tr.sleep;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [run, setRun] = useState<SleepRunDetail | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const reread = usePoll({
        every: 5_000,
        version: panel.version,
        deps: [id],
        read: (signal) =>
            api
                .sleepRun(id, signal)
                .then((fresh) => {
                    if (signal.aborted) return;
                    setRun(fresh);
                    setProblem(null);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    const act = (job: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        job()
            .then(reread)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    if (!run)
        return (
            <Sheet title={t.nightTitle} onClose={onClose}>
                {problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={3} label={t.reading} />}
            </Sheet>
        );
    const night = run.details.reflection;
    const changes = night?.changes ?? [];
    const order = changes.filter((change) => change.target === 'fact' || change.target === 'entity');
    const notes = night?.notes ?? [];
    const noteChange = (note: SleepNote) =>
        changes.find((change) => change.target === 'note' && change.targetId === note.id && !change.undoneAt);
    const goneNotes = changes.filter(
        (change) => change.target === 'note' && change.undoneAt && !notes.some((note) => note.id === change.targetId),
    );
    // «Уроки работ»: the lessons the night proposed, each waits for «Принять» or «Отклонить».
    const lessonsNight = run.details.work_lessons;
    const proposed = lessonsNight?.lessons ?? [];
    const lessonState = (lesson: Lesson) =>
        lesson.closed
            ? t.lessonClosed
            : lesson.review === 'approved'
              ? t.lessonAccepted
              : lesson.review === 'rejected'
                ? t.lessonRejected
                : t.lessonWaits;
    // «Чутьё учится»: what the night found, as it stands now — kept, or how it went; accepted or removed in «Настройки →
    // Чутьё».
    const senseItems = run.details.sense_lessons?.items ?? [];
    const senseKept = (state: SenseNightState) => state === 'proposed' || state === 'applied';
    // What each part left that the rollback takes back; the confirmation names those parts by their reports' titles.
    const left: Record<string, boolean> = {
        reflection: changes.some((change) => !change.undoneAt),
        work_lessons: (lessonsNight?.changes ?? []).some((change) => !change.undoneAt),
        sense_lessons: senseItems.some((item) => senseKept(item.state)),
    };
    const live = Object.values(left).some(Boolean);
    const rollBack = async () => {
        const parts = run.parts.filter((report) => left[report.part]).map((report) => report.title);
        if (await ask({ title: t.rollbackTitle, text: t.rollbackText(parts), ok: t.rollbackOk })) act(() => api.rollBackSleepRun(run.id));
    };
    const undoButton = (change: MemoryChange | undefined) =>
        !change ? undefined : change.undoneAt ? (
            <span class="k-row-value">{t.undone}</span>
        ) : manage && !run.rolledBackAt ? (
            <Button
                size="sm"
                kind="ghost"
                icon={<KUndo size={16} />}
                disabled={busy}
                onClick={() => act(() => api.undoMemoryChange(change.id))}
            >
                {t.undo}
            </Button>
        ) : undefined;
    const span = run.finishedAt ? t.span(clock(run.startedAt), clock(run.finishedAt)) : t.spanSince(clock(run.startedAt));
    const about = [
        run.state === 'running' ? t.runningSpan(span) : span,
        run.attempts > 1 ? t.attempts(run.attempts) : null,
        night ? t.thought(night.thought) : null,
    ]
        .filter(Boolean)
        .join(' · ');
    return (
        <Sheet
            title={run.trigger === 'manual' ? t.headManual(longDay(run.night)) : t.headNight(longDay(run.night))}
            about={about}
            icon={<KMoon size={20} />}
            onClose={onClose}
            footer={
                manage && !run.rolledBackAt && run.state !== 'running' && live ? (
                    <>
                        <span class="k-win-grow" />
                        {/* The window is read, not acted on: taking the whole night back is a quiet button. */}
                        <Button busy={busy} onClick={() => void rollBack()}>
                            {t.rollBackNight}
                        </Button>
                    </>
                ) : undefined
            }
        >
            {run.rolledBackAt && <Note>{t.rolledBackAt(clock(run.rolledBackAt))}</Note>}
            {problem && <Note tone="danger">{problem}</Note>}
            <Section title={t.parts}>
                {run.parts.length === 0 ? (
                    <Note>{run.state === 'running' ? t.partsRunning : t.partsSilent}</Note>
                ) : (
                    <RowGroup>
                        {run.parts.map((report) => (
                            <div key={report.part} class="k-row is-top">
                                <div class="k-row-main">
                                    <span class="k-row-t">{report.title}</span>
                                    <span class="k-row-s">{report.summary}</span>
                                    {report.lines.length > 0 && (
                                        <ul class="k-set-char-lines">
                                            {report.lines.map((line) => (
                                                <li key={line}>{line}</li>
                                            ))}
                                        </ul>
                                    )}
                                </div>
                                <span class="k-row-value">
                                    <Chip tone={stateTone(report.state)}>{states()[report.state]}</Chip>
                                </span>
                            </div>
                        ))}
                    </RowGroup>
                )}
            </Section>
            {order.length > 0 && (
                <Section title={t.orderGroup(order.length)}>
                    <RowGroup>
                        {order.map((change) => {
                            const row = orderRow(change);
                            return (
                                <Row
                                    key={change.id}
                                    icon={<Tile>{row.icon}</Tile>}
                                    title={<span class={change.undoneAt ? 'k-set-char-closed' : undefined}>{row.title}</span>}
                                    sub={change.reason ?? undefined}
                                    end={undoButton(change)}
                                />
                            );
                        })}
                    </RowGroup>
                </Section>
            )}
            {(notes.length > 0 || goneNotes.length > 0) && (
                <Section title={t.notesGroup(notes.length)}>
                    <RowGroup>
                        {notes.map((note) => (
                            <Row
                                key={note.id}
                                icon={<Tile>{note.characterId ? <KMemory size={16} /> : <KHome size={16} />}</Tile>}
                                title={noteTitle(note)}
                                sub={note.text}
                                end={undoButton(noteChange(note))}
                            />
                        ))}
                        {goneNotes.map((change) => (
                            <Row
                                key={change.id}
                                icon={
                                    <Tile>
                                        <KFile size={16} />
                                    </Tile>
                                }
                                title={<span class="k-set-char-closed">{change.summary || t.summaryOrDiary}</span>}
                                value={t.undone}
                            />
                        ))}
                    </RowGroup>
                </Section>
            )}
            {proposed.length > 0 && (
                <Section title={t.lessonsGroup(proposed.length)}>
                    <RowGroup>
                        {proposed.map((lesson) => (
                            <Row
                                key={lesson.id}
                                icon={
                                    <Tile>
                                        <KSparkle size={16} />
                                    </Tile>
                                }
                                title={
                                    <span class={lesson.closed || lesson.review === 'rejected' ? 'k-set-char-closed' : undefined}>
                                        {lesson.text}
                                    </span>
                                }
                                sub={[lesson.folderName ?? t.lessonNoFolder, lessonState(lesson)].join(' · ')}
                                end={
                                    manage && lesson.review === 'proposed' && !lesson.closed && !run.rolledBackAt ? (
                                        <span class="flex gap-6">
                                            <Button
                                                size="sm"
                                                disabled={busy}
                                                onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'approved'))}
                                            >
                                                {t.lessonAccept}
                                            </Button>
                                            <Button
                                                size="sm"
                                                kind="ghost"
                                                disabled={busy}
                                                onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'rejected'))}
                                            >
                                                {t.lessonReject}
                                            </Button>
                                        </span>
                                    ) : undefined
                                }
                            />
                        ))}
                    </RowGroup>
                    <p class="k-small k-set-char-hint">{t.lessonsAbout}</p>
                </Section>
            )}
            {senseItems.length > 0 && (
                <Section title={t.senseGroup(senseItems.length)}>
                    <RowGroup>
                        {senseItems.map((item) => (
                            <Row
                                key={item.id}
                                icon={
                                    <Tile>
                                        <KSparkle size={16} />
                                    </Tile>
                                }
                                title={
                                    <span class={senseKept(item.state) ? undefined : 'k-set-char-closed'}>
                                        {item.what === 'threshold'
                                            ? thresholdMove(item.key ?? '', item.from ?? 0, item.to ?? 0, tr.sense, language())
                                            : t.quote(item.said ?? '')}
                                    </span>
                                }
                                sub={[item.part === 'window' ? t.senseWindow : null, t.senseStates[item.state]].filter(Boolean).join(' · ')}
                            />
                        ))}
                    </RowGroup>
                    <p class="k-small k-set-char-hint">{t.senseAbout}</p>
                </Section>
            )}
            {(order.length > 0 || notes.length > 0 || goneNotes.length > 0) && <p class="k-small k-set-char-hint">{t.nextStep}</p>}
        </Sheet>
    );
}

// ───────── «Настройки» ─────────

/** «Модель памяти»: what memory thinks with, apart from the model of the answers, at home or in the cloud. */
export function MemoryModelSetting() {
    const t = tr.sleep;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [view, setView] = useState<ReflectionView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const reread = usePoll({
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api
                .reflection(signal)
                .then((fresh) => {
                    if (!signal.aborted) setView(fresh);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    const choose = async (model: MemoryModel, cloud: boolean, title: string) => {
        if (cloud && !(await ask({ title: t.cloudTitle, text: t.cloudText(title), ok: t.cloudOk }))) return;
        setBusy(true);
        setProblem(null);
        api.setReflection({ model })
            .then(reread)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const options = view?.options ?? [];
    const current = view?.model;
    const found =
        current?.mode === 'pick'
            ? options.findIndex((option) => option.provider === current.provider && option.model === current.model)
            : -1;
    const value = !current ? 'home' : current.mode === 'pick' ? (found >= 0 ? `o${found}` : 'gone') : current.mode;
    const pick = (next: string) => {
        if (!view) return;
        if (next === 'home') void choose({ mode: 'home' }, false, '');
        else if (next === 'brain') void choose({ mode: 'brain' }, !!view.brain?.cloud, view.brain?.title ?? t.brainName);
        else {
            const option = options[Number(next.slice(1))];
            if (option) void choose({ mode: 'pick', provider: option.provider, model: option.model }, option.cloud, option.title);
        }
    };
    // The choice is made right here: the line says what thinks now, not «выберите в настройках памяти».
    const line = !view
        ? t.reading
        : view.using
          ? t.nowThinking(view.using.title, view.using.model, view.using.cloud ? t.whereCloud : t.whereHome)
          : view.model.mode === 'home'
            ? t.noHomeModel
            : view.model.mode === 'brain'
              ? t.noBrainModel
              : t.modelGone;
    const group = (cloud: boolean) =>
        options.map((option, index) =>
            option.cloud === cloud ? (
                <option key={`${option.provider}:${option.model}`} value={`o${index}`}>
                    {t.optionModel(option.title, option.model)}
                </option>
            ) : null,
        );
    return (
        <div class="k-row k-set-char-wrap">
            <span class="k-row-main">
                <span class="k-row-t">{t.modelTitle}</span>
                <span class="k-row-s">{t.modelAbout}</span>
                <span class="k-row-s">{line}</span>
                {view && !view.using && view.model.mode === 'home' && !options.some((option) => !option.cloud) && (
                    <span class="k-row-s">{t.addHomeModel}</span>
                )}
                {problem && (
                    <span class="k-row-s k-set-char-error" role="alert">
                        {problem}
                    </span>
                )}
            </span>
            <select
                class="k-select k-set-char-select"
                aria-label={t.modelTitle}
                value={value}
                disabled={!manage || busy || !view}
                onChange={(event) => pick((event.currentTarget as HTMLSelectElement).value)}
            >
                <option value="home">{view?.home ? t.optionHomeIs(view.home.title, view.home.model) : t.optionHome}</option>
                <option value="brain">{view?.brain ? t.optionBrainIs(view.brain.title, view.brain.model) : t.optionBrain}</option>
                {options.some((option) => !option.cloud) && <optgroup label={t.groupHome}>{group(false)}</optgroup>}
                {options.some((option) => option.cloud) && <optgroup label={t.groupCloud}>{group(true)}</optgroup>}
                {value === 'gone' && current?.mode === 'pick' && (
                    <option value="gone" disabled>
                        {t.notInBrain(current.model)}
                    </option>
                )}
            </select>
        </div>
    );
}

/** «По ночам»: the hour of the work, «Поработать сейчас», the reflection and its parts. `children`: rows at the end of the set. */
export function SleepSettings({ onNight, children }: { onNight: (id: string) => void; children?: ComponentChildren }) {
    const t = tr.sleep;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [sleep, setSleep] = useState<SleepView | null>(null);
    const [reflection, setReflection] = useState<ReflectionView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const reread = usePoll({
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            Promise.all([api.sleep(signal), api.reflection(signal)])
                .then(([view, mind]) => {
                    if (signal.aborted) return;
                    setSleep(view);
                    setReflection(mind);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    const act = (job: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        job()
            .then(reread)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const off = !manage || busy || !reflection;
    // The model is chosen right above, in «Как запоминает»: said so, without «в настройках памяти».
    const waitingHere = reflection?.waiting ? t.waitingHere : null;
    const thinker = !reflection
        ? null
        : reflection.using
          ? t.thinkerUsing(reflection.using.title, reflection.using.model, reflection.using.cloud)
          : waitingHere;
    const whyNot = sleep?.whyNot && sleep.whyNot === reflection?.waiting ? waitingHere : sleep?.whyNot;
    // «Уроки работ»: a part of its own, only where the gateway has it (a computer with work folders).
    const workLessons = sleep?.parts.find((part) => part.id === 'work_lessons');
    // «Чутьё учится»: its own switch too (docs/plans/agent-first-decisions.md, stage 7); an older gateway has no such part.
    const senseLessons = sleep?.parts.find((part) => part.id === 'sense_lessons');
    return (
        <>
            <Section title={t.settingsTitle} group>
                <div class="k-row k-set-char-wrap">
                    <span class="k-row-main">
                        <span class="k-row-t">{t.sleepLabel}</span>
                        <span class="k-row-s">{t.sleepAbout(clockOwner(), sleep ? sleep.zone : null)}</span>
                    </span>
                    <TimeField
                        label={t.sleepTimeLabel}
                        value={sleep?.time ?? '04:00'}
                        disabled={off || !sleep}
                        onChange={(time) => {
                            if (time !== sleep?.time) act(() => api.setSleepTime(time));
                        }}
                    />
                </div>
                {manage && (
                    <Row
                        title={t.runNowTitle}
                        sub={whyNot ?? (reflection && reflection.pending > 0 ? t.pendingList(reflection.pending) : t.runNowAbout)}
                        end={
                            <Button
                                size="sm"
                                icon={<KMoon size={16} />}
                                busy={!!sleep?.running}
                                disabled={busy || !sleep || !!sleep.running || !!sleep.whyNot}
                                onClick={() => act(() => api.runSleep().then(({ id }) => onNight(id)))}
                            >
                                {sleep?.running ? t.sleeping : t.runShort}
                            </Button>
                        }
                    />
                )}
                <Row
                    title={t.reflection}
                    sub={[t.reflectionAbout, t.reflectionDefault, thinker].filter(Boolean).join(' ')}
                    end={
                        <Toggle
                            checked={!!reflection?.enabled}
                            label={t.reflection}
                            disabled={off}
                            onChange={(on) => act(() => api.setReflection({ enabled: on }))}
                        />
                    }
                />
                <Row
                    title={t.partOrder}
                    sub={t.partOrderAbout}
                    end={
                        <Toggle
                            checked={!!reflection?.order}
                            label={t.partOrder}
                            disabled={off}
                            onChange={(on) => act(() => api.setReflection({ order: on }))}
                        />
                    }
                />
                <Row
                    title={t.partDay}
                    sub={t.partDayAbout}
                    end={
                        <Toggle
                            checked={!!reflection?.day}
                            label={t.partDay}
                            disabled={off}
                            onChange={(on) => act(() => api.setReflection({ day: on }))}
                        />
                    }
                />
                {workLessons && (
                    <Row
                        title={t.workLessons}
                        sub={[t.workLessonsAbout, t.workLessonsDefault, workLessons.idle && workLessons.enabled ? workLessons.idle : null]
                            .filter(Boolean)
                            .join(' ')}
                        end={
                            <Toggle
                                checked={workLessons.enabled}
                                label={t.workLessons}
                                disabled={!manage || busy}
                                onChange={(on) => act(() => api.setSleepPart(workLessons.id, on))}
                            />
                        }
                    />
                )}
                {senseLessons && (
                    <Row
                        title={t.senseLessons}
                        sub={[t.senseLessonsAbout, t.senseLessonsDefault, senseLessons.idle && senseLessons.enabled ? senseLessons.idle : null]
                            .filter(Boolean)
                            .join(' ')}
                        end={
                            <Toggle
                                checked={senseLessons.enabled}
                                label={t.senseLessons}
                                disabled={!manage || busy}
                                onChange={(on) => act(() => api.setSleepPart(senseLessons.id, on))}
                            />
                        }
                    />
                )}
                {children}
            </Section>
            <p class="k-small k-set-char-hint">{t.nextStepShort}</p>
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
        </>
    );
}
