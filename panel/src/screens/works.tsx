// «Работы» (docs/plans/router-and-works.md, решение 17, этап 6а): работы всех видов — приложения мастерской (`app`),
// фоновые инструменты (`tool`), задачи приложений (`task`), работы в рабочих папках (`folder`, этап 3), работы систем.
// In the one interface (docs/plans/one-interface.md, stage 4) they open from the character's panel: «Ждёт вас», «Идёт»
// and «Готово сегодня» are its «Работы» (screens/now.tsx), the recent ones its «История» (`RecentWorks` here), and each
// opens its full page `#/works/<работа>/<вкладка>` (screens/work.tsx). Starting a work in a work folder and «Поручить …»
// an own agent (docs/plans/own-agent/first-version.md) are windows from «История»; the work folders stay with the works
// (`#/works/folders`, screens/work-folders.tsx). `#/works` without a work opens the panel (app.tsx); a Turbo's own
// panel and a speaker's panel through this computer keep the former shell (answer 2), and there `#/works` is a page of
// its own with the same parts. The list is `GET /api/v1/works` with the gateway's groups, read again on changes of the
// works and every few seconds while something goes on. The words about a work below serve the page, the panel and the
// desk's widget «Работы».

import { useEffect, useRef, useState } from 'preact/hooks';

import { WorkGroup, WorkModel, WorkSpent, WorkSystemView, WorkView, WorkWait, WorkWay, api, can, problemOf, type AgentLinkView } from '../api';
import { closeFace, leaveForWork } from '../face/state';
import { formatDate, formatNumber, tr } from '../i18n';
import { KAgent, KFolder, KPlus } from '../kit/icons';
import { Button, Chip, Field, Note, Row, RowGroup, Section, Select, SkeletonRows, TextArea, Tile, type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { takeThemeWhenInstalled } from '../shell/theme-apply';
import { clock, dayTitle } from '../time';
import { Sheet } from '../ui/sheet';
import { WorkPage } from './work';
import { agentTitle, setTitle, useHarnesses, useWorkFolders, useWorkSets, WorkFoldersPage } from './work-folders';
import { markOf, WorkIcon, WorkRow } from './work-row';
import '../kit/areas/face.css';
// The rules the desk's widget «Работы», the spend and the work folders still use (until their stages).
import '../ui/works.css';

/** Недавних сразу видно столько; остальные — по «Показать ещё». */
const RECENT_SHOWN = 12;
/** Пока что-то идёт или ждёт — перечитывать так часто: шаг инструмента, проценты задачи, очередь. */
export const WORKS_POLL_MS = 4000;

// ─── Слова о работе — общие для страницы, работы и виджета ────────────────────────────────────────────────────────

/** Вид работы словами: приложение, инструмент, задача приложения, рабочая папка. */
/** Система работ словами людей: имя из реестра шлюза (агента — как его назвали), иначе свои имена, остальные как есть. */
export function systemTitle(system: string | undefined, systems?: WorkSystemView[] | null): string {
    const known = system ? systems?.find((entry) => entry.id === system)?.title : undefined;
    if (known) return known;
    switch (system) {
        case 'claude-code':
            return 'Claude Code';
        case 'duowave':
            return 'DuoWave';
        default:
            return system ?? tr.router.kindSystem;
    }
}

export function kindWord(kind: string): string {
    switch (kind) {
        case 'app':
            return tr.router.kindApp;
        case 'tool':
            return tr.router.kindTool;
        case 'task':
            return tr.router.kindTask;
        case 'folder':
            return tr.router.kindFolder;
        case 'system':
            return tr.router.kindSystem;
        default:
            return tr.router.kindOther(kind);
    }
}

/** Чем занят агент мастерской — словами пульта. */
function doingWord(doing: string | undefined): string {
    switch (doing) {
        case 'thinking':
            return tr.router.doingThinking;
        case 'writing':
            return tr.router.doingWriting;
        case 'reading':
            return tr.router.doingReading;
        case 'checking':
            return tr.router.doingChecking;
        case 'trying':
            return tr.router.doingTrying;
        case 'phrase':
            return tr.router.doingPhrase;
        case 'docs':
            return tr.router.doingDocs;
        case 'journal':
            return tr.router.doingJournal;
        default:
            return tr.router.doingStarting;
    }
}

/** Строка хода идущей работы: чем занят агент или где фоновое дело словами его исполнителя. */
export function progressLine(work: WorkView): string {
    if (work.kind === 'app') return doingWord(work.doing);
    return work.step?.trim().replace(/\.$/, '') ?? '';
}

/** Часы шлюза — по сдвигу живого канала: время работ пишет шлюз. */
export function gatewayNow(skew: number, at = Date.now()): number {
    return at + skew;
}

/** Почему работа ждёт в очереди. */
export function waitLine(wait: WorkWait | undefined, skew: number): string {
    switch (wait?.why) {
        case 'soon':
            return tr.router.waitSoon(wait.until ? formatDate(wait.until - skew, { hour: '2-digit', minute: '2-digit' }) : '…');
        case 'due':
            return tr.router.waitDue(wait.until ? formatDate(wait.until - skew, { hour: '2-digit', minute: '2-digit' }) : '…');
        case 'day':
            return tr.router.waitDay;
        case 'next':
            return tr.router.waitNext;
        default:
            return wait?.ahead ? tr.router.waitBusyAhead(wait.ahead) : tr.router.waitBusy;
    }
}

/** Чем кончилась работа: что стало с вещью, иначе — состояние. «Ответить быстро» — быстрый ответ, не остановка. */
export function endWord(work: WorkView): string {
    switch (work.result?.end) {
        case 'desk':
            return tr.router.endDesk;
        case 'fitting':
            return tr.router.endFitting;
        case 'parked':
            return tr.router.endParked;
        case 'declined':
            return tr.router.endDeclined;
        case 'removed':
            return tr.router.endRemoved;
        case 'handback':
            return tr.router.endHandback;
    }
    switch (work.state) {
        case 'ready':
            return tr.router.endReady;
        case 'unfinished':
            return tr.router.endUnfinished;
        case 'failed':
            return tr.router.endFailed;
        case 'stopped':
            return tr.router.endStopped;
        case 'interrupted':
            return tr.router.endInterrupted;
        default:
            return tr.router.endDone;
    }
}

/** Точка работы: идёт — агент, спрашивает и готово — своё, не вышло — беда, остальное — камень. */
export function dotOf(work: WorkView): string {
    if (work.group === 'going' || work.state === 'working') return 'wk-dot is-going';
    if (work.group === 'queued' || work.state === 'queued') return 'wk-dot is-off';
    if (work.state === 'failed') return 'wk-dot is-failed';
    if (work.state === 'stopped' || work.state === 'interrupted') return 'wk-dot is-off';
    return 'wk-dot is-own';
}

/** Где думает модель: дома — своё, своё облако и облако — снаружи. */
export function placeWord(place: string | undefined): string | null {
    if (place === 'home') return tr.router.home;
    if (place === 'mine') return tr.router.mine;
    if (place === 'cloud') return tr.router.cloud;
    return null;
}

/** Доллары оценки: мелкое — до сотых цента, крупное — до центов. */
export function dollars(usdMicro: number): string {
    const usd = usdMicro / 1_000_000;
    const digits = usd === 0 ? 2 : usd < 0.01 ? 4 : usd < 1 ? 3 : 2;
    return `$${formatNumber(usd, { minimumFractionDigits: digits, maximumFractionDigits: digits })}`;
}

/** Токены коротко: «14 тыс.», «1,2 млн». */
export function tokensShort(n: number): string {
    return formatNumber(n, { notation: 'compact', maximumFractionDigits: 1 });
}

/**
 * Расход работы одной строкой: доллары и токены её сделок; у идущей без сделок — токены её записи (круги агента
 * считаются по ходу, сделка пишется в конце ответа).
 */
export function spentLine(spent: WorkSpent | undefined, work: WorkView): string | null {
    if (spent && spent.deals > 0) {
        const tokens = spent.tokens.input + spent.tokens.output + spent.tokens.cacheRead + spent.tokens.cacheWrite;
        // Ничего не стоило и всё с ценой — «бесплатно» (дома или бесплатная модель), а не «$0,00».
        const usd = spent.usdMicro === 0 && spent.unpriced === 0 ? tr.router.moneyFree : spent.usdMicro > 0 || spent.unpriced === 0 ? dollars(spent.usdMicro) : tr.router.noPrice;
        return `${usd} · ${tr.router.tokens(tokensShort(tokens))}`;
    }
    const own = work.tokens.input + work.tokens.output + work.tokens.cacheRead + work.tokens.cacheWrite;
    return own > 0 ? tr.router.tokens(tokensShort(own)) : null;
}

/** Модель работы: имя и где она думает. Дома — своё, в облаке — янтарь. */
export function ModelChip({ model }: { model?: WorkModel }) {
    if (!model) return null;
    const place = placeWord(model.place);
    return <Chip tone={model.place === 'home' ? 'ok' : model.place ? 'warn' : 'outline'}>{place ? tr.face.modelAt(model.model, place) : model.model}</Chip>;
}

/** The state of a work as the kit's dot: runs (blinking), waits in the queue (stone), failed (red), else done (green). */
export function toneOf(work: WorkView): Tone {
    if (work.group === 'going' || work.state === 'working') return 'run';
    if (work.group === 'asking') return 'warn';
    if (work.group === 'queued' || work.state === 'queued') return 'off';
    if (work.state === 'failed') return 'danger';
    if (work.state === 'stopped' || work.state === 'interrupted') return 'off';
    return 'ok';
}

/**
 * «Применить» / «Включить» у темы: поставленная — сразу на пульте (shell/theme-apply.ts). An agent's theme is its draft
 * in `made` (stage 3 of docs/plans/agent-first-decisions.md). The answers themselves are the hub's (cards/answers.tsx).
 */
export function takeThemeOn(work: WorkView): void {
    const theme = work.face === 'theme' ? work.target : [...(work.made ?? [])].reverse().find((made) => made.kind === 'theme')?.id;
    if (theme) takeThemeWhenInstalled(theme);
}

/** Что шлюз ответил на ответ кнопкой — строкой на несколько секунд: «Часы: на столе». Без названия — слова как есть. */
export function useSaid(): [string | null, (title: string | null, said: string) => void] {
    const [said, setSaid] = useState<string | null>(null);
    useEffect(() => {
        if (!said) return;
        const timer = window.setTimeout(() => setSaid(null), 8000);
        return () => window.clearTimeout(timer);
    }, [said]);
    return [said, (title, text) => text && setSaid(title ? tr.router.saidAbout(title, text) : text)];
}

/**
 * Системы работ из реестра шлюза (`/api/v1/work-systems`): их имена в строках работ. Читаются, когда в списке есть
 * работы систем, и ещё раз, когда появилась новая система (подключили агента). `ids` — их id через запятую.
 */
export function useSystems(ids: string): WorkSystemView[] | null {
    const [systems, setSystems] = useState<WorkSystemView[] | null>(null);
    useEffect(() => {
        if (!ids) return;
        const abort = new AbortController();
        api.workSystems(abort.signal)
            .then((answer) => setSystems(answer.systems))
            .catch(() => undefined);
        return () => abort.abort();
    }, [ids]);
    return systems;
}

/**
 * Работы, перечитанные на перемены и, пока что-то идёт, раз в несколько секунд. With `thread`: only the works started in
 * that chat (a project's desk).
 */
export function useWorks(groups: WorkGroup[], on = true, thread?: string): { works: WorkView[] | null; problem: string | null; reread: () => void } {
    const panel = usePanel();
    const [works, setWorks] = useState<WorkView[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const live = !!works?.some((work) => work.group === 'going' || work.group === 'queued');
    const reread = usePoll({
        on,
        every: live ? WORKS_POLL_MS : 0,
        version: panel.version,
        settle: 1000,
        deps: [groups.join(','), thread],
        read: (signal) =>
            api
                .worksIn(groups, signal, thread)
                .then((list) => {
                    if (signal.aborted) return;
                    setWorks(list);
                    setProblem(null);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    return { works, problem, reread };
}

// ─── The section ────────────────────────────────────────────────────────────────────────────────────────────────

/**
 * Раздел «Работы»: по адресу `#/works/<работа>` — сама работа, `#/works/folders` — рабочие папки. Без работы в адресе
 * одно окно открывает панель персонажа (app.tsx); у прежней рамки — своя страница.
 */
export function WorksSection() {
    const panel = usePanel();
    if (!can('settings.edit')) return <Note>{tr.router.adminOnly}</Note>;
    const id = panel.link.section === 'works' ? panel.link.tab : undefined;
    if (id === 'folders') return <WorkFoldersPage />;
    if (id) return <WorkPage key={id} id={id} />;
    return null;
}


/** Open a work's full page: from the panel it closes the panel and remembers its tab for «‹ Работы». */
export function useOpenWork(): (id: string) => void {
    const panel = usePanel();
    return (id) => {
        leaveForWork();
        panel.go('works', id);
    };
}

/**
 * «История»: the works that ended in the last month, the newest first — who did it, how it ended and when; each opens
 * its full page. Twelve at once, the rest by «Показать ещё».
 */
export function RecentWorks() {
    const panel = usePanel();
    const open = useOpenWork();
    const { works, problem } = useWorks(['recent']);
    const [all, setAll] = useState(false);
    const ids = [...new Set((works ?? []).flatMap((work) => (work.system ? [work.system] : [])))].sort().join(',');
    const systems = useSystems(ids);
    if (!works && problem) return <Note tone="warn">{problem}</Note>;
    if (!works) return <SkeletonRows rows={4} label={tr.router.reading} />;
    const endOf = (work: WorkView) => (work.endedAt ?? work.updatedAt) - panel.feed.skew;
    const recent = [...works].sort((a, b) => endOf(b) - endOf(a));
    if (recent.length === 0) return <Note>{tr.router.noneRecent}</Note>;
    const shown = all ? recent : recent.slice(0, RECENT_SHOWN);
    const mayOpen = can('settings.edit');
    // By day, as Muse lists what it did (owner 01.12): «Сегодня», «Вчера», «28 ноября».
    const days: Array<{ title: string; works: WorkView[] }> = [];
    for (const work of shown) {
        const title = dayTitle(endOf(work));
        const last = days[days.length - 1];
        if (last?.title === title) last.works.push(work);
        else days.push({ title, works: [work] });
    }
    return (
        <>
            {days.map((day) => (
                <section key={day.title} class="k-face-part" aria-label={day.title}>
                    <h3 class="k-face-part-title">{day.title}</h3>
                    <div class="k-face-list">
                        {day.works.map((work) => {
                            const who = work.system ? systemTitle(work.system, systems) : kindWord(work.kind);
                            return (
                                <WorkRow
                                    key={work.id}
                                    icon={<WorkIcon work={work} />}
                                    mark={markOf(work.state)}
                                    title={work.title}
                                    sub={`${who}, ${endWord(work)}`}
                                    meta={clock(new Date(endOf(work)).toISOString())}
                                    warn={markOf(work.state) === 'failed'}
                                    label={tr.router.openWork(work.title)}
                                    onOpen={mayOpen ? () => open(work.id) : undefined}
                                />
                            );
                        })}
                    </div>
                </section>
            ))}
            {!all && recent.length > RECENT_SHOWN && (
                <div>
                    <Button size="sm" onClick={() => setAll(true)}>
                        {tr.router.moreRecent(recent.length - RECENT_SHOWN)}
                    </Button>
                </div>
            )}
        </>
    );
}

/** The own agents connected by address: «Поручить …» goes to them. Read by who sets up the connections. */
function useAgentLinks(): AgentLinkView[] | null {
    const panel = usePanel();
    const [links, setLinks] = useState<AgentLinkView[] | null>(null);
    usePoll({
        on: can('connectors.manage'),
        version: panel.version,
        settle: 2000,
        read: (signal) => api.agentLinks(signal).then((answer) => !signal.aborted && setLinks(answer.links)),
    });
    return links;
}

/**
 * How a work begins from here: «Новая работа» in a work folder (a window), «Поручить …» an own agent (a window), and
 * the work folders themselves. What the gateway answered stands above them for a few seconds; the work comes up in
 * «Идёт».
 */
export function StartWork() {
    const t = tr.face;
    const panel = usePanel();
    const { folders, problem } = useWorkFolders();
    const links = useAgentLinks();
    const [open, setOpen] = useState<'folder' | AgentLinkView | null>(null);
    const [said, say] = useSaid();
    if (!can('settings.edit')) return null;
    // Work in folders is the computer's: a speaker's gateway does not know them.
    const withFolders = !!folders || !problem;
    const agents = links ?? [];
    if (!withFolders && agents.length === 0) return null;
    return (
        <Section title={t.start}>
            {said && <Note>{said}</Note>}
            <RowGroup>
                {withFolders && (folders?.length ?? 0) > 0 && (
                    <Row icon={<Tile><KPlus size={18} /></Tile>} title={t.newWork} sub={t.newWorkSub} onClick={() => setOpen('folder')} />
                )}
                {agents.map((link) => (
                    <Row
                        key={link.id}
                        icon={<Tile><KAgent size={18} /></Tile>}
                        // «Другой агент» и встроенный «Агент» не встают в «Поручить …» как есть: у них своя строка.
                        title={link.kind === 'other' || link.own ? t.giveAgent : t.giveTo(link.title)}
                        sub={t.giveSub}
                        onClick={() => setOpen(link)}
                    />
                ))}
                {withFolders && (
                    <Row
                        icon={<Tile><KFolder size={18} /></Tile>}
                        title={tr.router.foldersTitle}
                        sub={t.foldersSub}
                        onClick={() => {
                            closeFace();
                            panel.go('works', 'folders');
                        }}
                    />
                )}
            </RowGroup>
            {open === 'folder' && folders && <NewWorkSheet folders={folders} onClose={() => setOpen(null)} onStarted={(title, text) => say(title, text)} />}
            {open && open !== 'folder' && <AgentTaskSheet link={open} onClose={() => setOpen(null)} onGiven={(text) => say(null, text)} />}
        </Section>
    );
}

/**
 * «Новая работа» в рабочей папке: папка, агент (по умолчанию — агент папки), как делать, набор моделей, задание. Ответ
 * шлюза — строкой, работа встаёт в «Идёт» или в очередь.
 */
function NewWorkSheet({
    folders,
    onClose,
    onStarted,
}: {
    folders: NonNullable<ReturnType<typeof useWorkFolders>['folders']>;
    onClose: () => void;
    onStarted: (title: string, said: string) => void;
}) {
    const { harnesses } = useHarnesses();
    const sets = useWorkSets();
    const [folder, setFolder] = useState('');
    const [task, setTask] = useState('');
    const [agent, setAgent] = useState('');
    const [set, setSet] = useState('');
    const [way, setWay] = useState<'' | WorkWay>('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const chosen = folders.find((entry) => entry.id === folder) ?? folders[0];
    const start = () => {
        if (!chosen || !task.trim() || busy) return;
        setBusy(true);
        setProblem(null);
        api.startFolderWork(chosen.id, task.trim(), agent || undefined, undefined, set || undefined, way || undefined)
            .then((begun) => {
                onStarted(begun.work.title, begun.said);
                onClose();
            })
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={tr.router.newWork}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} disabled={!task.trim()} onClick={start}>
                        {tr.router.newWorkStart}
                    </Button>
                </>
            }
        >
            <Field label={tr.router.newWorkFolder}>
                {(id) => (
                    <Select id={id} value={chosen?.id} onChange={(event) => setFolder((event.currentTarget as HTMLSelectElement).value)}>
                        {folders.map((entry) => (
                            <option key={entry.id} value={entry.id}>
                                {entry.name}
                            </option>
                        ))}
                    </Select>
                )}
            </Field>
            <Field label={tr.router.newWorkAgent}>
                {(id) => (
                    <Select id={id} value={agent} onChange={(event) => setAgent((event.currentTarget as HTMLSelectElement).value)}>
                        <option value="">{tr.router.newWorkAgentOfFolder(agentTitle(harnesses, chosen?.agent))}</option>
                        {(harnesses ?? []).map((harness) => (
                            <option key={harness.id} value={harness.id}>
                                {harness.title}
                            </option>
                        ))}
                    </Select>
                )}
            </Field>
            <Field label={tr.router.wayLabel}>
                {(id) => (
                    <Select id={id} value={way} onChange={(event) => setWay((event.currentTarget as HTMLSelectElement).value as '' | WorkWay)}>
                        <option value="">{tr.router.wayAtOnce}</option>
                        <option value="review">{tr.router.wayReview}</option>
                        <option value="plan">{tr.router.wayPlan}</option>
                    </Select>
                )}
            </Field>
            {sets && (
                <Field label={tr.router.setLabel}>
                    {(id) => (
                        <Select id={id} value={set} onChange={(event) => setSet((event.currentTarget as HTMLSelectElement).value)}>
                            <option value="">{tr.router.setOfFolder(setTitle(sets, chosen?.set ?? sets.default))}</option>
                            {sets.sets.map((entry) => (
                                <option key={entry.id} value={entry.id}>
                                    {setTitle(sets, entry.id)}
                                </option>
                            ))}
                        </Select>
                    )}
                </Field>
            )}
            <Field label={tr.router.newWorkTask} error={problem}>
                {(id) => (
                    <TextArea
                        id={id}
                        rows={3}
                        maxLength={4000}
                        placeholder={tr.router.newWorkTaskHint}
                        value={task}
                        data-autofocus
                        onInput={(event) => setTask((event.currentTarget as HTMLTextAreaElement).value)}
                        onKeyDown={(event) => {
                            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
                                event.preventDefault();
                                start();
                            }
                        }}
                    />
                )}
            </Field>
        </Sheet>
    );
}

/**
 * «Поручить Hermes» (docs/plans/own-agent/first-version.md): пока подключён свой агент, задание ему можно дать отсюда,
 * как голосом. Ответ шлюза показывается строкой, а работа агента встаёт в «Идёт».
 */
function AgentTaskSheet({ link, onClose, onGiven }: { link: AgentLinkView; onClose: () => void; onGiven: (said: string) => void }) {
    const t = tr.face;
    const [task, setTask] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    // Preact gives no focus by `autoFocus` to a field drawn later: the field takes it when the window opens.
    const field = useRef<HTMLTextAreaElement>(null);
    useEffect(() => field.current?.focus(), []);
    const give = () => {
        const text = task.trim();
        if (!text || busy) return;
        setBusy(true);
        setProblem(null);
        api.agentTask(link.id, text)
            .then((reply) => {
                onGiven(reply.said);
                onClose();
            })
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={link.kind === 'other' || link.own ? t.giveAgent : t.giveTo(link.title)}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} disabled={!task.trim()} onClick={give}>
                        {tr.router.giveAgentSend}
                    </Button>
                </>
            }
        >
            <Field label={tr.router.giveAgentTask} error={problem}>
                {(id) => (
                    <textarea
                        ref={field}
                        id={id}
                        class="k-textarea"
                        rows={3}
                        maxLength={4000}
                        value={task}
                        onInput={(event) => setTask((event.currentTarget as HTMLTextAreaElement).value)}
                        onKeyDown={(event) => {
                            if (event.key === 'Enter' && !event.shiftKey) {
                                event.preventDefault();
                                give();
                            }
                        }}
                    />
                )}
            </Field>
        </Sheet>
    );
}
