// «Рабочие папки» (docs/plans/router-and-works.md, stage 3), `#/tasks/folders`: the projects of this computer the agent
// may work in. The page of 24.12 (the owner's word: pleasant, clear, less technical): the found folders are a question
// with two answers, the ready ones are rows that open a window, and how much to spend is a choice of a few cards. In a
// folder's window what a person decides stands first; the branch, the commands and the checks are folded «Для
// разработчика». The agents and the works' systems themselves stand in «Подключения» (screens/set/connections.tsx).
// Not «Папки» (screens/folders.tsx): those are the files of the home. Each of the two pages leads to the other, and so does
// «Агент»: `?from=` names the page it was opened from, for «Назад».

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import {
    ApiError,
    HarnessView,
    Lesson,
    LessonKind,
    ModelSet,
    SetsView,
    WorkFolderInput,
    WorkFolderView,
    WorkSystemView,
    WorkSystemsSetup,
    api,
    can,
    problemOf,
} from '../api';
import { tr } from '../i18n';
import { KBackIcon, KCheck, KChevron, KFolder, KPlus } from '../kit/icons';
import { Button, ChoiceCard, Choices, Empty, Field, Input, Note, PageHead, Row, RowGroup, Section, Select, SkeletonRows, TextArea, Tile } from '../kit/parts';
import { usePoll } from '../poll';
import { type PanelState, usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { SaveBar, Sheet, WinSection } from '../ui/sheet';
import '../kit/areas/work-page.css';
import '../kit/areas/work-folders.css';

/**
 * Агенты шлюза — для папок, «Новой работы» и «Подключений»; null — ещё не прочитаны, `problem` — не прочитать. `on`:
 * false — не читать (агентов видит тот, кто меняет настройки шлюза).
 */
export function useHarnesses(on = true): { harnesses: HarnessView[] | null; problem: string | null; reread: () => void; set: (fresh: HarnessView) => void } {
    const panel = usePanel();
    const [harnesses, setHarnesses] = useState<HarnessView[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const reread = usePoll({
        on,
        version: panel.version,
        settle: 2000,
        read: (signal) =>
            api
                .harnesses(signal)
                .then((answer) => {
                    if (signal.aborted) return;
                    setHarnesses(answer.harnesses);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });
    const set = (fresh: HarnessView) => setHarnesses((all) => (all ?? []).map((harness) => (harness.id === fresh.id ? fresh : harness)));
    return { harnesses, problem, reread, set };
}

/** Рабочие папки шлюза. */
export function useWorkFolders(): { folders: WorkFolderView[] | null; problem: string | null; reread: () => void } {
    const panel = usePanel();
    const [folders, setFolders] = useState<WorkFolderView[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const reread = usePoll({
        version: panel.version,
        settle: 1500,
        read: (signal) =>
            api
                .workFolders(signal)
                .then((answer) => {
                    if (signal.aborted) return;
                    setFolders(answer.folders);
                    setProblem(null);
                })
                // Шлюз колонки работ в папках не знает: они — только на компьютере.
                .catch((e) => !signal.aborted && setProblem(e instanceof ApiError && e.status === 404 ? tr.router.foldersOnlyHere : problemOf(e))),
    });
    return { folders, problem, reread };
}

/**
 * Уроки рабочих папок (docs/plans/course-and-lessons.md, section 4): все текущие, одним запросом для всех папок; null —
 * ещё не прочитаны или их не видно (нет права, у шлюза колонки их нет).
 */
function useFolderLessons(): { lessons: Lesson[] | null; reread: () => void } {
    const panel = usePanel();
    const [lessons, setLessons] = useState<Lesson[] | null>(null);
    const reread = usePoll({
        on: can('memory.view'),
        version: panel.version,
        settle: 1500,
        read: (signal) =>
            api
                .memoryLessons({}, signal)
                .then((answer) => !signal.aborted && setLessons(answer))
                .catch(() => !signal.aborted && setLessons(null)),
    });
    return { lessons, reread };
}

/** Строки поля «по одной в строке» и обратно. */
const lines = (text: string): string[] =>
    text
        .split('\n')
        .map((line) => line.trim())
        .filter(Boolean);

/** Агент по id словами: имя карточки или сам id. */
export function agentTitle(harnesses: HarnessView[] | null, id: string | undefined): string {
    if (!id) return harnesses?.find((harness) => harness.builtin)?.title ?? '';
    return harnesses?.find((harness) => harness.id === id)?.title ?? id;
}

/** Наша система работ: её id у шлюза. */
const OURS = 'duowave';

/** Наборы моделей для работ (docs/plans/work-systems.md, этап 5); null — ещё не прочитаны или их нет у шлюза. */
export function useWorkSets(): SetsView | null {
    const [sets, setSets] = useState<SetsView | null>(null);
    useEffect(() => {
        const abort = new AbortController();
        api.workSets(abort.signal)
            .then(setSets)
            .catch(() => undefined);
        return () => abort.abort();
    }, []);
    return sets;
}

/** Название набора: три с DuoWave на языке пульта, свой по его названию; нет набора — «без набора». */
export function setTitle(sets: SetsView, id: string | undefined): string {
    if (!id) return tr.router.setNone;
    if (id === 'economy') return tr.router.setEconomy;
    if (id === 'usual') return tr.router.setUsual;
    if (id === 'quality') return tr.router.setQuality;
    return sets.sets.find((set) => set.id === id)?.title ?? id;
}

/** Что набор даёт агентам: «Claude Code: sonnet». */
function setModels(set: ModelSet, harnesses: HarnessView[] | null): string {
    return Object.entries(set.models)
        .map(([agent, tiers]) => `${agentTitle(harnesses, agent)}: ${tiers.mid ?? tiers.high ?? tiers.low ?? ''}`)
        .join(', ');
}

/**
 * Системы работ, что начинают работы, кроме нашей, и кому что поручать; null — ещё не прочитаны. Для «Кто делает» у
 * папки и для окон систем в «Подключениях». `on`: false — не читать.
 */
export function useWorkSystems(on = true): {
    systems: WorkSystemView[] | null;
    setup: WorkSystemsSetup | null;
    problem: string | null;
    setSetup: (fresh: WorkSystemsSetup) => void;
} {
    const [systems, setSystems] = useState<WorkSystemView[] | null>(null);
    const [setup, setSetup] = useState<WorkSystemsSetup | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        if (!on) return;
        const abort = new AbortController();
        Promise.all([api.workSystems(abort.signal), api.workSystemsSetup(abort.signal)])
            .then(([list, fresh]) => {
                setSystems(list.systems.filter((system) => system.id !== OURS && system.can.start));
                setSetup(fresh);
            })
            .catch((e) => {
                if (!abort.signal.aborted) setProblem(problemOf(e));
            });
        return () => abort.abort();
    }, [on]);
    return { systems, setup, problem, setSetup };
}

/** Кто делает работы папки: её своя система, иначе система дома, иначе DuoWave. */
function folderSystem(setup: WorkSystemsSetup | null, folder: string): string {
    return setup?.folders?.[folder] ?? setup?.default ?? OURS;
}

/** «~/Projects/site»: a long path by its end, which tells one folder from another. */
export function shortPath(path: string): string {
    const home = path.replace(/^(\/Users|\/home|[A-Z]:\\Users)[\\/][^\\/]+/, '~');
    const parts = home.split(/[\\/]/).filter(Boolean);
    return home.length > 40 && parts.length > 3 ? `…/${parts.slice(-3).join('/')}` : home;
}

const folderSign = (
    <Tile>
        <KFolder size={18} />
    </Tile>
);

/** A part that is folded until it is asked for: what only a developer needs. */
function Fold({ title, children }: { title: string; children: ComponentChildren }) {
    const [open, setOpen] = useState(false);
    return (
        <div class="k-wf-fold">
            <button type="button" class="k-run-tech-head" aria-expanded={open} onClick={() => setOpen(!open)}>
                <KChevron size={16} />
                {title}
            </button>
            {open && children}
        </div>
    );
}

/** Where «Назад» leads: the page it was opened from, else «Задачи». */
function cameFrom(panel: PanelState): { title: string; back: () => void } {
    switch (panel.link.query.from) {
        case 'agent':
            return { title: tr.one.pages.agent.title, back: () => panel.go('settings', 'agent') };
        case 'files':
            return { title: tr.folders.back, back: () => panel.go('folders') };
        default:
            return { title: tr.hub.tasks, back: () => panel.openItem('tasks', '', null) };
    }
}

export function WorkFoldersPage() {
    const t = tr.router;
    const panel = usePanel();
    const from = cameFrom(panel);
    const { folders, problem, reread } = useWorkFolders();
    const { harnesses } = useHarnesses();
    const systems = useWorkSystems();
    const lessons = useFolderLessons();
    const [opened, setOpened] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const [wrong, setWrong] = useState<string | null>(null);
    const confirm = (folder: WorkFolderView, yes: boolean) => {
        setWrong(null);
        api.updateWorkFolder(folder.id, { confirm: yes })
            .then(reread)
            .catch((e) => setWrong(problemOf(e)));
    };
    const found = folders?.filter((folder) => folder.found && !folder.hidden) ?? [];
    const hidden = folders?.filter((folder) => folder.hidden) ?? [];
    const ready = folders?.filter((folder) => !folder.found && !folder.hidden) ?? [];
    const now = folders?.find((folder) => folder.id === opened);
    /** Who works there, in a word: its system when it is another's, else its agent. */
    const whoIn = (folder: WorkFolderView): string => {
        const system = folderSystem(systems.setup, folder.id);
        return system === OURS ? agentTitle(harnesses, folder.agent) : (systems.systems?.find((one) => one.id === system)?.title ?? system);
    };
    return (
        <div class="k-page k-wf">
            <button type="button" class="k-work-back" onClick={from.back}>
                <KBackIcon size={16} />
                {from.title}
            </button>
            <PageHead
                title={t.foldersTitle}
                lead={t.foldersAbout}
                end={
                    folders && (
                        <Button kind="dark" size="sm" icon={<KPlus size={16} />} onClick={() => setAdding(true)}>
                            {t.folderAdd}
                        </Button>
                    )
                }
            />
            {(problem || wrong) && <Note tone="warn">{problem ?? wrong}</Note>}
            {!folders && !problem && <SkeletonRows rows={3} icon label={t.reading} />}
            {found.length > 0 && (
                <Section title={t.foundTitle}>
                    <p class="k-field-note">{t.folderFoundAbout}</p>
                    <RowGroup>
                        {found.map((folder) => (
                            <div key={folder.id} class="k-row k-wf-found">
                                {folderSign}
                                <span class="k-row-main">
                                    <span class="k-row-t">{folder.name}</span>
                                    <span class="k-row-s">{shortPath(folder.path)}</span>
                                </span>
                                <span class="k-row-end">
                                    <Button size="sm" onClick={() => confirm(folder, false)}>
                                        {t.folderHide}
                                    </Button>
                                    <Button size="sm" kind="outline" onClick={() => confirm(folder, true)}>
                                        {t.folderConfirm}
                                    </Button>
                                </span>
                            </div>
                        ))}
                    </RowGroup>
                </Section>
            )}
            {ready.length > 0 && (
                <Section title={t.readyTitle} group>
                    {ready.map((folder) => (
                        <Row key={folder.id} icon={folderSign} title={folder.name} sub={folder.git ? shortPath(folder.path) : t.folderNoGit} value={whoIn(folder)} onClick={() => setOpened(folder.id)} />
                    ))}
                </Section>
            )}
            {folders && ready.length === 0 && found.length === 0 && <Empty title={t.foldersEmpty} />}
            <Spending harnesses={harnesses} />
            {hidden.length > 0 && (
                <Fold title={t.hiddenTitle}>
                    <RowGroup>
                        {hidden.map((folder) => (
                            <Row
                                key={folder.id}
                                icon={folderSign}
                                title={folder.name}
                                sub={shortPath(folder.path)}
                                end={
                                    <Button size="sm" onClick={() => confirm(folder, true)}>
                                        {t.folderUnhide}
                                    </Button>
                                }
                            />
                        ))}
                    </RowGroup>
                </Fold>
            )}
            <button type="button" class="k-link k-link-button k-small" onClick={() => panel.go('settings', 'connections')}>
                {tr.connectors.agentsMoved}
            </button>
            {(adding || now) && (
                <FolderWindow
                    key={now?.id ?? 'new'}
                    folder={now}
                    harnesses={harnesses}
                    systems={systems}
                    lessons={(now && lessons.lessons?.filter((lesson) => lesson.folder === now.id)) ?? null}
                    onLessons={lessons.reread}
                    onChanged={reread}
                    onClose={() => {
                        setAdding(false);
                        setOpened(null);
                    }}
                />
            )}
        </div>
    );
}

/**
 * «Сколько тратить на работу»: the home's set of models (docs/plans/work-systems.md, stage 5) as a choice of a few
 * cards; a folder and a phrase («сделай подешевле …») choose their own. Own sets come by the API
 * (`PUT /api/v1/work-sets`).
 */
function Spending({ harnesses }: { harnesses: HarnessView[] | null }) {
    const t = tr.router;
    const [sets, setSets] = useState<SetsView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        const abort = new AbortController();
        api.workSets(abort.signal)
            .then(setSets)
            .catch((e) => {
                if (!abort.signal.aborted) setProblem(problemOf(e));
            });
        return () => abort.abort();
    }, []);
    if (!sets) return problem ? <Note tone="warn">{problem}</Note> : null;
    const choose = (id: string) => {
        setProblem(null);
        api.setWorkSets({ default: id || undefined, own: sets.own })
            .then(setSets)
            .catch((e) => setProblem(problemOf(e)));
    };
    const notes: Record<string, string> = { economy: t.setEconomyNote, usual: t.setUsualNote, quality: t.setQualityNote };
    return (
        <Section title={t.setsTitle}>
            <p class="k-field-note">{t.setsAbout}</p>
            {problem && <Note tone="warn">{problem}</Note>}
            <Choices label={t.setsTitle}>
                <ChoiceCard selected={!sets.default} title={setTitle(sets, undefined)} sub={t.setNoneNote} onClick={() => choose('')} />
                {sets.sets.map((set) => (
                    <ChoiceCard key={set.id} selected={sets.default === set.id} title={setTitle(sets, set.id)} sub={notes[set.id]} onClick={() => choose(set.id)} />
                ))}
            </Choices>
            <Fold title={t.setsModels}>
                <RowGroup>
                    {sets.sets.map((set) => (
                        <Row key={set.id} compact title={setTitle(sets, set.id)} sub={setModels(set, harnesses)} />
                    ))}
                </RowGroup>
            </Fold>
        </Section>
    );
}

/** A folder's window, and a new folder's: who does its works, how it is called, its lessons; the rest is folded. */
function FolderWindow({
    folder,
    harnesses,
    systems,
    lessons,
    onLessons,
    onChanged,
    onClose,
}: {
    folder?: WorkFolderView;
    harnesses: HarnessView[] | null;
    systems: ReturnType<typeof useWorkSystems>;
    /** The folder's current lessons; null: not read. */
    lessons: Lesson[] | null;
    onLessons: () => void;
    onChanged: () => void;
    onClose: () => void;
}) {
    const t = tr.router;
    const first = {
        path: '',
        name: folder?.name ?? '',
        names: (folder?.names ?? []).join(', '),
        agent: folder?.agent ?? '',
        model: folder?.model ?? '',
        set: folder?.set ?? '',
        maxUsd: folder?.maxUsd ? String(folder.maxUsd) : '',
        prepare: (folder?.prepare ?? []).join('\n'),
        checks: (folder?.checks ?? []).join('\n'),
        allow: (folder?.allow ?? []).join('\n'),
    };
    const [draft, setDraft] = useState(first);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const sets = useWorkSets();
    const put = (change: Partial<typeof first>) => setDraft((now) => ({ ...now, ...change }));
    const dirty = (Object.keys(first) as Array<keyof typeof first>).some((key) => draft[key] !== first[key]);
    const others = systems.systems ?? [];
    const who = folder ? folderSystem(systems.setup, folder.id) : OURS;
    const setWho = (id: string) => {
        if (!folder) return;
        setProblem(null);
        api.setWorkSystemsSetup({ ...(systems.setup ?? {}), folders: { ...(systems.setup?.folders ?? {}), [folder.id]: id } })
            .then(systems.setSetup)
            .catch((e) => setProblem(problemOf(e)));
    };
    const save = () => {
        const usd = draft.maxUsd.trim() === '' ? 0 : Number(draft.maxUsd.replace(',', '.'));
        const input: WorkFolderInput = {
            name: draft.name.trim() || undefined,
            agent: draft.agent,
            model: draft.model,
            set: draft.set,
            maxUsd: Number.isFinite(usd) ? usd : -1,
            prepare: lines(draft.prepare),
            checks: lines(draft.checks),
            allow: lines(draft.allow),
            names: draft.names
                .split(',')
                .map((other) => other.trim())
                .filter(Boolean),
        };
        if (!folder) input.path = draft.path.trim();
        setBusy(true);
        setProblem(null);
        (folder ? api.updateWorkFolder(folder.id, input) : api.addWorkFolder(input))
            .then(() => {
                onChanged();
                onClose();
            })
            .catch((e) => {
                setProblem(problemOf(e));
                setBusy(false);
            });
    };
    const remove = async () => {
        if (!folder || !(await ask({ title: t.folderRemoveTitle, text: t.folderRemoveText(folder.name), ok: t.folderRemove, danger: true }))) return;
        api.removeWorkFolder(folder.id)
            .then(() => {
                onChanged();
                onClose();
            })
            .catch((e) => setProblem(problemOf(e)));
    };
    const line = (key: keyof typeof first, label: string, note?: string, placeholder?: string, mono = false) => (
        <Field label={label} note={note}>
            {(id) => <Input id={id} mono={mono} autocomplete="off" spellcheck={!mono} placeholder={placeholder} value={draft[key]} onInput={(e) => put({ [key]: e.currentTarget.value })} />}
        </Field>
    );
    const area = (key: 'prepare' | 'checks' | 'allow', label: string, note: string) => (
        <Field label={label} note={note}>
            {(id) => <TextArea id={id} class="k-wf-lines" rows={2} spellcheck={false} value={draft[key]} onInput={(e) => put({ [key]: e.currentTarget.value })} />}
        </Field>
    );
    const agent = harnesses?.find((one) => one.id === draft.agent);
    return (
        <Sheet
            title={folder?.name ?? t.folderAdd}
            about={folder ? shortPath(folder.path) : undefined}
            menu={folder ? [{ label: t.folderRemove, act: () => void remove(), danger: true }] : undefined}
            onClose={onClose}
            footer={
                folder ? (
                    dirty || busy ? <SaveBar dirty={dirty} busy={busy} onRevert={() => setDraft(first)} onSave={save} /> : undefined
                ) : (
                    <Button kind="dark" busy={busy} disabled={!draft.path.trim()} onClick={save}>
                        {t.folderAdd}
                    </Button>
                )
            }
        >
            {problem && <Note tone="warn">{problem}</Note>}
            {folder && !folder.git && <Note tone="warn">{t.folderNoGit}</Note>}
            {folder?.about && <p class="k-sub k-wf-about">{folder.about}</p>}
            {!folder && line('path', t.folderPath, t.folderPathHint, undefined, true)}
            {others.length > 0 && folder && (
                <Field label={t.folderSystem}>
                    {(id) => (
                        <Select id={id} value={who} onChange={(e) => setWho(e.currentTarget.value)}>
                            <option value={OURS}>DuoWave</option>
                            {others.map((system) => (
                                <option key={system.id} value={system.id}>
                                    {system.title}
                                </option>
                            ))}
                        </Select>
                    )}
                </Field>
            )}
            {who === OURS && (
                <Field label={t.folderAgent} note={agent?.card?.asks === false ? t.agentNoQuestions : undefined}>
                    {(id) => (
                        <Select id={id} value={draft.agent} onChange={(e) => put({ agent: e.currentTarget.value })}>
                            <option value="">{`${agentTitle(harnesses, undefined)}, ${t.folderAgentSeat}`}</option>
                            {(harnesses ?? []).map((harness) => (
                                <option key={harness.id} value={harness.id}>
                                    {harness.title}
                                </option>
                            ))}
                        </Select>
                    )}
                </Field>
            )}
            {sets && (
                <Field label={t.setsTitle}>
                    {(id) => (
                        <Select id={id} value={draft.set} onChange={(e) => put({ set: e.currentTarget.value })}>
                            <option value="">{t.setOfHome(setTitle(sets, sets.default))}</option>
                            {sets.sets.map((set) => (
                                <option key={set.id} value={set.id}>
                                    {setTitle(sets, set.id)}
                                </option>
                            ))}
                        </Select>
                    )}
                </Field>
            )}
            {line('name', t.folderName, undefined, t.folderNameHint)}
            {line('names', t.folderNames, t.folderNamesHint)}
            {folder && lessons && <Lessons folder={folder} lessons={lessons} onChanged={onLessons} />}
            <Fold title={t.folderTech}>
                <div class="k-wf-tech">
                    {folder && (
                        <p class="k-field-note k-wf-path">
                            {folder.path}
                            {folder.git && folder.branch && <span>{t.folderBranchNow(folder.branch)}</span>}
                        </p>
                    )}
                    {line('model', t.folderModel, t.folderModelHint, undefined, true)}
                    {line('maxUsd', t.folderMaxUsd, t.folderMaxUsdHint)}
                    {area('prepare', t.folderPrepare, t.folderPrepareHint)}
                    {area('checks', t.folderChecks, t.folderChecksHint)}
                    {area('allow', t.folderAllow, t.folderAllowHint)}
                    {draft.allow.includes('git push') && <Note tone="warn">{t.folderPushOn}</Note>}
                    <Note>{t.folderRisk}</Note>
                </div>
            </Fold>
        </Sheet>
    );
}

/** A lesson's kind in a word. */
function kindWord(kind: LessonKind): string {
    const words: Record<LessonKind, string> = {
        workflow: tr.router.lessonWorkflow,
        correction: tr.router.lessonCorrection,
        gotcha: tr.router.lessonGotcha,
        convention: tr.router.lessonConvention,
        debugging: tr.router.lessonDebugging,
    };
    return words[kind];
}

/**
 * The folder's lessons (docs/plans/course-and-lessons.md, section 4): «Принять» and «Отклонить» on a proposed one,
 * «Больше не так» on an approved one, and a line to write one. A person's lesson is approved at once.
 */
function Lessons({ folder, lessons, onChanged }: { folder: WorkFolderView; lessons: Lesson[]; onChanged: () => void }) {
    const t = tr.router;
    const manage = can('memory.manage');
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const act = (job: () => Promise<unknown>, then?: () => void) => {
        setBusy(true);
        setProblem(null);
        job()
            .then(() => {
                then?.();
                onChanged();
            })
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const shown = lessons.filter((lesson) => lesson.review !== 'rejected');
    if (shown.length === 0 && !manage) return null;
    return (
        <div class="k-section">
            <WinSection title={t.lessonsTitle} group={shown.length > 0}>
                {shown.map((lesson) => (
                    <div key={lesson.id} class="k-row k-wf-lesson">
                        <span class="k-row-main">
                            <span class="k-wf-said">{lesson.text}</span>
                            <span class="k-row-s">{[kindWord(lesson.kind), lesson.review === 'proposed' ? t.lessonWaits : lesson.how === 'said' ? t.lessonSaid : t.lessonApproved].join(' · ')}</span>
                        </span>
                        {manage && (
                            <span class="k-row-end">
                                {lesson.review === 'proposed' && (
                                    <>
                                        <Button size="sm" kind="outline" disabled={busy} onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'rejected'))}>
                                            {t.lessonReject}
                                        </Button>
                                        <Button size="sm" disabled={busy} onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'approved'))}>
                                            {t.lessonApprove}
                                        </Button>
                                    </>
                                )}
                                {lesson.review === 'approved' && (
                                    <Button size="sm" kind="outline" disabled={busy} onClick={() => act(() => api.closeMemoryLesson(lesson.id))}>
                                        {t.lessonClose}
                                    </Button>
                                )}
                            </span>
                        )}
                    </div>
                ))}
            </WinSection>
            {manage && (
                <form
                    class="k-wf-write"
                    onSubmit={(event) => {
                        event.preventDefault();
                        const said = text.trim();
                        if (said) act(() => api.addMemoryLesson(folder.id, said), () => setText(''));
                    }}
                >
                    <Input aria-label={t.lessonWrite} placeholder={t.lessonPlaceholder} maxLength={300} value={text} onInput={(event) => setText(event.currentTarget.value)} />
                    {text.trim() && (
                        <Button type="submit" busy={busy}>
                            {t.lessonWrite}
                        </Button>
                    )}
                </form>
            )}
            <p class="k-field-note">{t.lessonsNote}</p>
            {problem && <Note tone="warn">{problem}</Note>}
        </div>
    );
}

/** «Папка с кодом» of a project: which of the work folders its tasks go to. The choice is the folder's id. */
export function ProjectFolderSheet({ current, onPick, onClose }: { current?: string; onPick: (id: string) => Promise<void>; onClose: () => void }) {
    const t = tr.router;
    const p = tr.projects;
    const panel = usePanel();
    const { folders, problem } = useWorkFolders();
    const [wrong, setWrong] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const offered = folders?.filter((folder) => !folder.hidden && !folder.found) ?? [];
    const chosen = offered.find((folder) => folder.id === current)?.id ?? '';
    const pick = (id: string) => {
        setBusy(true);
        setWrong(null);
        onPick(id).catch((e) => {
            setWrong(problemOf(e));
            setBusy(false);
        });
    };
    const mark = (id: string) => (id === chosen ? <KCheck size={18} /> : undefined);
    return (
        <Sheet title={p.workFolder} onClose={onClose}>
            <p class="k-sub k-wf-about">{p.workFolderAbout}</p>
            {(problem || wrong) && <Note tone="warn">{problem ?? wrong}</Note>}
            {!folders && !problem && <SkeletonRows rows={3} icon label={t.reading} />}
            {folders && (
                <RowGroup>
                    {offered.length > 0 && <Row title={p.workFolderNone} end={mark('')} chevron={false} disabled={busy} onClick={() => pick('')} />}
                    {offered.map((folder) => (
                        <Row key={folder.id} icon={folderSign} title={folder.name} sub={folder.git ? shortPath(folder.path) : t.folderNoGit} end={mark(folder.id)} chevron={false} disabled={busy || !folder.git} onClick={() => pick(folder.id)} />
                    ))}
                    <Row
                        icon={
                            <Tile>
                                <KPlus size={18} />
                            </Tile>
                        }
                        title={t.folderAdd}
                        onClick={() => {
                            onClose();
                            panel.go('works', 'folders');
                        }}
                    />
                </RowGroup>
            )}
        </Sheet>
    );
}
