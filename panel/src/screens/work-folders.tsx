// «Рабочие папки» (docs/plans/router-and-works.md, «Устройство: пульт», этап 3) — `#/works/folders`, со страницы
// «Работы» (решение владельца 16.11.2026: папки и работы — в одном месте). Папки на этом компьютере, где агент делает
// работы: добавить (только папка с git), агент и модель папки, потолок запуска, подготовка, проверки, разрешённые
// команды; убрать из списка. Агенты (Claude Code и карточки) и системы работ стоят в «Подключениях» (docs/plans/
// one-interface.md, stage 7; screens/set/connections.tsx): здесь — их чтение для папок и «Новой работы».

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
import { IconChevronLeft } from '../icons';
import { tr } from '../i18n';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';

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
 * Наборы моделей (этап 5): набор решает, на какой модели агент делает работу. Набор дома — здесь; папка и фраза
 * («сделай подешевле …») выбирают свой. Свои наборы — через API (`PUT /api/v1/work-sets`).
 */
function Sets({ harnesses }: { harnesses: HarnessView[] | null }) {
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
    if (!sets && !problem) return null;
    const choose = (id: string) => {
        if (!sets) return;
        setProblem(null);
        api.setWorkSets({ default: id || undefined, own: sets.own })
            .then(setSets)
            .catch((e) => setProblem(problemOf(e)));
    };
    return (
        <section class="card glass card-list" aria-labelledby="wf-sets-h">
            <div class="card-head">
                <h2 id="wf-sets-h" class="t-title-xs m-0">
                    {tr.router.setsTitle}
                </h2>
            </div>
            <p class="w-cap m-0 wk-under">{tr.router.setsAbout}</p>
            {problem && (
                <p class="w-cap m-0 c-dot-offline" role="alert">
                    {problem}
                </p>
            )}
            {sets && (
                <>
                    <label class="flex flex-col gap-4 wk-under">
                        <span class="w-cap">{tr.router.setsDefault}</span>
                        <select class="field" value={sets.default ?? ''} onChange={(e) => choose((e.target as HTMLSelectElement).value)}>
                            <option value="">{tr.router.setNone}</option>
                            {sets.sets.map((set) => (
                                <option key={set.id} value={set.id}>
                                    {setTitle(sets, set.id)}
                                </option>
                            ))}
                        </select>
                    </label>
                    <ul class="wk-rows">
                        {sets.sets.map((set) => (
                            <li key={set.id} class="wk-row">
                                <div class="wk-row-main">
                                    <span class="wk-row-title">
                                        <b>{setTitle(sets, set.id)}</b>
                                    </span>
                                    <span class="wk-meta">{setModels(set, harnesses)}</span>
                                </div>
                            </li>
                        ))}
                    </ul>
                </>
            )}
        </section>
    );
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

export function WorkFoldersPage() {
    const panel = usePanel();
    const { folders, problem, reread } = useWorkFolders();
    const agents = useHarnesses();
    const systems = useWorkSystems();
    const lessons = useFolderLessons();
    const [adding, setAdding] = useState(false);
    return (
        <div class="wk-page">
            <button type="button" class="deeper-back" onClick={() => panel.go('works', '')}>
                <IconChevronLeft size={16} />
                {tr.router.foldersBack}
            </button>
            <section class="card glass card-list" aria-labelledby="wf-folders-h">
                <div class="card-head">
                    <h2 id="wf-folders-h" class="t-title-xs m-0">
                        {tr.router.foldersTitle}
                    </h2>
                    {!adding && folders && (
                        <button type="button" class="pill pill-own" onClick={() => setAdding(true)}>
                            {tr.router.folderAdd}
                        </button>
                    )}
                </div>
                <p class="w-cap m-0 wk-under">
                    {tr.router.foldersAbout}{' '}
                    <button type="button" class="sp-link" onClick={() => panel.go('settings', 'connections')}>
                        {tr.connectors.agentsMoved}
                    </button>
                </p>
                {problem && (
                    <p class="w-cap m-0 c-dot-offline" role="alert">
                        {problem}
                    </p>
                )}
                {adding && (
                    <FolderForm
                        harnesses={agents.harnesses}
                        onCancel={() => setAdding(false)}
                        onSaved={() => {
                            setAdding(false);
                            reread();
                        }}
                    />
                )}
                {folders && folders.length === 0 && !adding && <p class="w-cap m-0 wk-empty">{tr.router.foldersEmpty}</p>}
                {folders && folders.length > 0 && (
                    <ul class="wk-rows">
                        {folders.map((folder) => (
                            <FolderRow
                                key={folder.id}
                                folder={folder}
                                harnesses={agents.harnesses}
                                systems={systems}
                                lessons={lessons.lessons?.filter((lesson) => lesson.folder === folder.id) ?? null}
                                onLessons={lessons.reread}
                                onChanged={reread}
                            />
                        ))}
                    </ul>
                )}
            </section>
            <Sets harnesses={agents.harnesses} />
        </div>
    );
}

function FolderRow({
    folder,
    harnesses,
    systems,
    lessons,
    onLessons,
    onChanged,
}: {
    folder: WorkFolderView;
    harnesses: HarnessView[] | null;
    systems: ReturnType<typeof useWorkSystems>;
    /** The folder's current lessons; null: not read. */
    lessons: Lesson[] | null;
    onLessons: () => void;
    onChanged: () => void;
}) {
    const [editing, setEditing] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    // «Кто делает»: своя система папки — когда кроме DuoWave есть другие.
    const others = systems.systems ?? [];
    const who = folderSystem(systems.setup, folder.id);
    const setWho = (id: string) => {
        setProblem(null);
        const folders = { ...(systems.setup?.folders ?? {}), [folder.id]: id };
        api.setWorkSystemsSetup({ ...(systems.setup ?? {}), folders })
            .then(systems.setSetup)
            .catch((e) => setProblem(problemOf(e)));
    };
    const remove = async () => {
        const sure = await ask({ title: tr.router.folderRemoveTitle, text: tr.router.folderRemoveText(folder.name), ok: tr.router.folderRemove, danger: true });
        if (!sure) return;
        api.removeWorkFolder(folder.id)
            .then(onChanged)
            .catch((e) => setProblem(problemOf(e)));
    };
    const confirm = (yes: boolean) => {
        setProblem(null);
        api.updateWorkFolder(folder.id, { confirm: yes })
            .then(onChanged)
            .catch((e) => setProblem(problemOf(e)));
    };
    const facts = [
        folder.git ? (folder.branch ? tr.router.folderBranchNow(folder.branch) : null) : tr.router.folderNoGit,
        `${tr.router.folderAgent}: ${agentTitle(harnesses, folder.agent)}${folder.model ? ` · ${folder.model}` : ''}`,
        folder.maxUsd ? tr.router.folderCeiling(String(folder.maxUsd)) : null,
    ].filter(Boolean);
    return (
        <li class={`wk-row wf-folder${folder.hidden ? ' is-muted' : ''}`}>
            <div class="wf-folder-head">
                <span class={`wk-dot ${folder.git ? 'is-own' : 'is-failed'}`} aria-hidden="true" />
                <div class="wk-row-main">
                    <span class="wk-row-title">
                        <b>{folder.name}</b>
                        {folder.found && <span class="wk-meta">{` · ${tr.router.folderFound}`}</span>}
                        {folder.hidden && <span class="wk-meta">{` · ${tr.router.folderHidden}`}</span>}
                    </span>
                    <code class="wk-code wf-path">{folder.path}</code>
                    {folder.found && <span class="wk-meta">{tr.router.folderFoundAbout}</span>}
                    {folder.names && folder.names.length > 0 && <span class="wk-meta">{tr.router.folderNamesNow(folder.names.join(', '))}</span>}
                    {folder.about && <span class="wk-meta">{folder.about}</span>}
                    <span class="wk-meta">{facts.join(' · ')}</span>
                    {folder.allow.some((rule) => rule.includes('git push')) && <span class="wk-meta">{tr.router.folderPushOn}</span>}
                    {lessons && <FolderLessons folder={folder} lessons={lessons} onChanged={onLessons} />}
                    {others.length > 0 && (
                        <label class="flex items-center gap-8 wk-meta">
                            <span>{tr.router.folderSystem}</span>
                            <select class="field" value={who} onChange={(e) => setWho((e.target as HTMLSelectElement).value)}>
                                <option value={OURS}>DuoWave</option>
                                {others.map((system) => (
                                    <option key={system.id} value={system.id}>
                                        {system.title}
                                    </option>
                                ))}
                            </select>
                        </label>
                    )}
                </div>
                {!editing && (
                    <div class="wk-actions">
                        {folder.found && (
                            <button type="button" class="pill pill-own" onClick={() => confirm(true)}>
                                {tr.router.folderConfirm}
                            </button>
                        )}
                        {folder.found && (
                            <button type="button" class="pill" onClick={() => confirm(false)}>
                                {tr.router.folderHide}
                            </button>
                        )}
                        {folder.hidden && (
                            <button type="button" class="pill" onClick={() => confirm(true)}>
                                {tr.router.folderUnhide}
                            </button>
                        )}
                        <button type="button" class="pill" onClick={() => setEditing(true)}>
                            {tr.router.folderEdit}
                        </button>
                        <button type="button" class="pill" onClick={() => void remove()}>
                            {tr.router.folderRemove}
                        </button>
                    </div>
                )}
            </div>
            {problem && (
                <p class="w-cap m-0 c-dot-offline" role="alert">
                    {problem}
                </p>
            )}
            {editing && (
                <FolderForm
                    folder={folder}
                    harnesses={harnesses}
                    onCancel={() => setEditing(false)}
                    onSaved={() => {
                        setEditing(false);
                        onChanged();
                    }}
                />
            )}
        </li>
    );
}

/** Вид урока словами. */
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
 * «Уроки» папки: сколько их, список по нажатию, «Принять» и «Отклонить» у предложенных, «Больше не так» у принятых,
 * поле «Записать урок». Урок человека принят сразу.
 */
function FolderLessons({ folder, lessons, onChanged }: { folder: WorkFolderView; lessons: Lesson[]; onChanged: () => void }) {
    const manage = can('memory.manage');
    const [open, setOpen] = useState(false);
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const approved = lessons.filter((lesson) => lesson.review === 'approved').length;
    const waiting = lessons.filter((lesson) => lesson.review === 'proposed').length;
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
    return (
        <div class="flex flex-col gap-6 mt-6">
            <button type="button" class="sp-link wk-meta" aria-expanded={open} onClick={() => setOpen(!open)}>
                {tr.router.folderLessons(approved, waiting)}
            </button>
            {open && (
                <>
                    {shown.length === 0 && <span class="wk-meta">{tr.router.folderLessonsNone}</span>}
                    {shown.length > 0 && (
                        <ul class="m-0 flex flex-col gap-6">
                            {shown.map((lesson) => (
                                <li key={lesson.id} class="flex flex-col gap-2">
                                    <span>{lesson.text}</span>
                                    <span class="wk-meta">
                                        {[
                                            kindWord(lesson.kind),
                                            lesson.review === 'proposed'
                                                ? tr.router.lessonWaits
                                                : lesson.how === 'said'
                                                  ? tr.router.lessonSaid
                                                  : tr.router.lessonApproved,
                                        ].join(' · ')}
                                    </span>
                                    {manage && (
                                        <span class="flex flex-wrap gap-6">
                                            {lesson.review === 'proposed' && (
                                                <button
                                                    type="button"
                                                    class="pill pill-own"
                                                    disabled={busy}
                                                    onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'approved'))}
                                                >
                                                    {tr.router.lessonApprove}
                                                </button>
                                            )}
                                            {lesson.review === 'proposed' && (
                                                <button
                                                    type="button"
                                                    class="pill"
                                                    disabled={busy}
                                                    onClick={() => act(() => api.reviewMemoryLesson(lesson.id, 'rejected'))}
                                                >
                                                    {tr.router.lessonReject}
                                                </button>
                                            )}
                                            {lesson.review === 'approved' && (
                                                <button
                                                    type="button"
                                                    class="pill"
                                                    disabled={busy}
                                                    onClick={() => act(() => api.closeMemoryLesson(lesson.id))}
                                                >
                                                    {tr.router.lessonClose}
                                                </button>
                                            )}
                                        </span>
                                    )}
                                </li>
                            ))}
                        </ul>
                    )}
                    {manage && (
                        <form
                            class="flex items-center gap-8"
                            onSubmit={(event) => {
                                event.preventDefault();
                                const said = text.trim();
                                if (said) act(() => api.addMemoryLesson(folder.id, said), () => setText(''));
                            }}
                        >
                            <input
                                class="field min-w-0"
                                aria-label={tr.router.lessonWrite}
                                placeholder={tr.router.lessonPlaceholder}
                                maxLength={300}
                                value={text}
                                onInput={(event) => setText(event.currentTarget.value)}
                            />
                            <button type="submit" class="pill pill-own" disabled={busy || !text.trim()}>
                                {tr.router.lessonWrite}
                            </button>
                        </form>
                    )}
                    {problem && (
                        <p class="w-cap m-0 c-dot-offline" role="alert">
                            {problem}
                        </p>
                    )}
                </>
            )}
        </div>
    );
}

/** Новая папка или правка папки: путь — только у новой, остальное — у обеих. */
function FolderForm({
    folder,
    harnesses,
    onCancel,
    onSaved,
}: {
    folder?: WorkFolderView;
    harnesses: HarnessView[] | null;
    onCancel: () => void;
    onSaved: () => void;
}) {
    const [name, setName] = useState(folder?.name ?? '');
    const [names, setNames] = useState((folder?.names ?? []).join(', '));
    const [path, setPath] = useState('');
    const [agent, setAgent] = useState(folder?.agent ?? '');
    const [model, setModel] = useState(folder?.model ?? '');
    const [set, setSet] = useState(folder?.set ?? '');
    const sets = useWorkSets();
    const [maxUsd, setMaxUsd] = useState(folder?.maxUsd ? String(folder.maxUsd) : '');
    const [prepare, setPrepare] = useState((folder?.prepare ?? []).join('\n'));
    const [checks, setChecks] = useState((folder?.checks ?? []).join('\n'));
    const [allow, setAllow] = useState((folder?.allow ?? []).join('\n'));
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const save = () => {
        const usd = maxUsd.trim() === '' ? 0 : Number(maxUsd.replace(',', '.'));
        const input: WorkFolderInput = {
            name: name.trim() || undefined,
            agent,
            model,
            set,
            maxUsd: Number.isFinite(usd) ? usd : -1,
            prepare: lines(prepare),
            checks: lines(checks),
            allow: lines(allow),
            names: names
                .split(',')
                .map((other) => other.trim())
                .filter(Boolean),
        };
        if (!folder) input.path = path.trim();
        setBusy(true);
        setProblem(null);
        (folder ? api.updateWorkFolder(folder.id, input) : api.addWorkFolder(input))
            .then(onSaved)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const area = (label: string, hint: string, value: string, set: (value: string) => void) => (
        <label class="flex flex-col gap-4">
            <span class="t-caption">{label}</span>
            <textarea class="field wf-lines" rows={2} spellcheck={false} value={value} onInput={(e) => set((e.currentTarget as HTMLTextAreaElement).value)} />
            <span class="t-meta">{hint}</span>
        </label>
    );
    return (
        <form
            class="wf-form"
            onSubmit={(event) => {
                event.preventDefault();
                save();
            }}
        >
            {!folder && (
                <label class="flex flex-col gap-4">
                    <span class="t-caption">{tr.router.folderPath}</span>
                    <input class="field" autocomplete="off" spellcheck={false} value={path} autoFocus onInput={(e) => setPath((e.target as HTMLInputElement).value)} />
                    <span class="t-meta">{tr.router.folderPathHint}</span>
                </label>
            )}
            <label class="flex flex-col gap-4">
                <span class="t-caption">{tr.router.folderName}</span>
                <input class="field" autocomplete="off" value={name} placeholder={tr.router.folderNameHint} onInput={(e) => setName((e.target as HTMLInputElement).value)} />
            </label>
            <label class="flex flex-col gap-4">
                <span class="t-caption">{tr.router.folderNames}</span>
                <input class="field" autocomplete="off" value={names} onInput={(e) => setNames((e.target as HTMLInputElement).value)} />
                <span class="t-meta">{tr.router.folderNamesHint}</span>
            </label>
            <div class="wf-pair">
                <label class="flex flex-col gap-4">
                    <span class="t-caption">{tr.router.folderAgent}</span>
                    <select class="field" value={agent} onChange={(e) => setAgent((e.target as HTMLSelectElement).value)}>
                        <option value="">{`${tr.router.folderAgentSeat} — ${agentTitle(harnesses, undefined)}`}</option>
                        {(harnesses ?? []).map((harness) => (
                            <option key={harness.id} value={harness.id}>
                                {harness.title}
                            </option>
                        ))}
                    </select>
                </label>
                <label class="flex flex-col gap-4">
                    <span class="t-caption">{tr.router.folderModel}</span>
                    <input class="field" autocomplete="off" spellcheck={false} value={model} placeholder={tr.router.folderModelHint} onInput={(e) => setModel((e.target as HTMLInputElement).value)} />
                </label>
            </div>
            {sets && (
                <label class="flex flex-col gap-4">
                    <span class="t-caption">{tr.router.folderSet}</span>
                    <select class="field" value={set} onChange={(e) => setSet((e.target as HTMLSelectElement).value)}>
                        <option value="">{tr.router.setOfHome(setTitle(sets, sets.default))}</option>
                        {sets.sets.map((entry) => (
                            <option key={entry.id} value={entry.id}>
                                {setTitle(sets, entry.id)}
                            </option>
                        ))}
                    </select>
                </label>
            )}
            <label class="flex flex-col gap-4 wf-usd">
                <span class="t-caption">{tr.router.folderMaxUsd}</span>
                <input class="field" inputMode="decimal" autocomplete="off" value={maxUsd} placeholder={tr.router.folderMaxUsdHint} onInput={(e) => setMaxUsd((e.target as HTMLInputElement).value)} />
            </label>
            {area(tr.router.folderPrepare, tr.router.folderPrepareHint, prepare, setPrepare)}
            {area(tr.router.folderChecks, tr.router.folderChecksHint, checks, setChecks)}
            {area(tr.router.folderAllow, tr.router.folderAllowHint, allow, setAllow)}
            {allow.includes('git push') && <p class="t-meta m-0 wf-warn">{tr.router.folderPushOn}</p>}
            {harnesses?.find((harness) => harness.id === agent)?.card?.asks === false && <p class="t-meta m-0 wf-warn">{tr.router.agentNoQuestions}</p>}
            <p class="t-meta m-0 wf-warn">{tr.router.folderRisk}</p>
            {problem && (
                <p class="w-cap m-0 c-dot-offline" role="alert">
                    {problem}
                </p>
            )}
            <div class="wk-actions">
                <button type="submit" class="pill pill-own" disabled={busy || (!folder && !path.trim())}>
                    {busy ? (folder ? tr.router.folderSaving : tr.router.folderAdding) : folder ? tr.router.folderSave : tr.router.folderAdd}
                </button>
                <button type="button" class="pill" disabled={busy} onClick={onCancel}>
                    {tr.router.folderCancel}
                </button>
            </div>
        </form>
    );
}
