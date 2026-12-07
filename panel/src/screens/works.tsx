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

import { WorkAnswer, WorkGroup, WorkModel, WorkSpent, WorkSystemView, WorkView, WorkWait, WorkWay, api, can, problemOf, type AgentLinkView } from '../api';
import { closeFace, leaveForWork } from '../face/state';
import { formatDate, formatNumber, tr } from '../i18n';
import { KAgent, KFolder, KPlus } from '../kit/icons';
import { Button, Chip, Field, Input, Note, Row, RowGroup, Section, Select, SkeletonRows, TextArea, Tile, type Tone } from '../kit/parts';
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
        case 'day':
            return tr.router.waitDay;
        case 'next':
            return tr.router.waitNext;
        default:
            return wait?.ahead ? tr.router.waitBusyAhead(wait.ahead) : tr.router.waitBusy;
    }
}

/** Чем кончилась работа: что стало с вещью, иначе — состояние. */
export function endWord(work: WorkView): string {
    switch (work.result?.end as string | undefined) {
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

/** Кнопки ответа на вопрос работы по его виду — те же ответы, что голосом; первая — главная. */
export function answersOf(work: WorkView): Array<{ answer: WorkAnswer; label: string; danger?: boolean; to?: string }> {
    // Вопрос лимита предлагает ещё то, что возможно сейчас (этап 5): набор дешевле, другую систему.
    const offers = (work.question?.offers ?? []).map((offer) =>
        offer.kind === 'switch'
            ? { answer: 'switch' as WorkAnswer, label: tr.router.answerSwitch(offer.title) }
            : { answer: 'hand' as WorkAnswer, label: tr.router.answerHand(offer.title), to: offer.id },
    );
    switch (work.question?.kind) {
        case 'ready':
            return [
                { answer: 'yes', label: work.face === 'widget' || !work.face ? tr.router.answerDesk : tr.router.answerEnable },
                { answer: 'fit', label: tr.router.answerFit },
                { answer: 'park', label: tr.router.answerPark },
                { answer: 'no', label: tr.router.answerLater },
            ];
        case 'unfinished':
            return [
                { answer: 'yes', label: tr.router.answerGoOn },
                { answer: 'details', label: tr.router.answerDetails },
                { answer: 'park', label: tr.router.answerPark },
                { answer: 'no', label: tr.router.answerLater },
            ];
        case 'apply':
            return [
                { answer: 'yes', label: tr.router.answerApply },
                { answer: 'no', label: tr.router.answerLater },
            ];
        case 'delete':
            return [
                { answer: 'yes', label: tr.router.answerDelete, danger: true },
                { answer: 'no', label: tr.router.answerKeep },
            ];
        case 'more':
            return [
                { answer: 'yes', label: tr.router.answerDetails },
                { answer: 'no', label: tr.router.answerNoNeed },
            ];
        // Лимит подписки держит работу в папке: подождать (и без ответа ждёт) или остановить.
        case 'wait':
            return [
                { answer: 'yes', label: tr.router.answerWait },
                ...offers,
                { answer: 'no', label: tr.router.answerStop, danger: true },
            ];
        // Бюджет работы в папке кончился: добавить столько же (и работа идёт дальше) или остановить; без ответа ждёт.
        case 'budget':
            return [
                { answer: 'yes', label: tr.router.answerAddBudget },
                ...offers,
                { answer: 'no', label: tr.router.answerStop, danger: true },
            ];
        // «…: не получилось. Передать bb?» (docs/plans/course-and-lessons.md, раздел 3): передать, прочесть больше или
        // оставить как есть.
        case 'hand':
            return [...offers, { answer: 'details', label: tr.router.answerDetails }, { answer: 'no', label: tr.router.answerKeep }];
        // «С планом»: план готов — делать по нему или не надо.
        case 'plan':
            return [
                { answer: 'yes', label: tr.router.answerDoPlan },
                { answer: 'no', label: tr.router.answerStop, danger: true },
            ];
        case 'permission':
            return [
                { answer: 'yes', label: tr.router.answerAllow },
                { answer: 'no', label: tr.router.answerDeny, danger: true },
            ];
        default:
            return [];
    }
}

/**
 * Вопрос системы, который ждёт выбор или слова (docs/plans/onboarding-computer.md, часть I): варианты кнопками, слова —
 * полем. Ответ уходит системе как есть.
 */
function ReplyControls({ work, onAnswered }: { work: WorkView; onAnswered: (said: string) => void }) {
    const expects = work.question?.expects;
    const [busy, setBusy] = useState<string | null>(null);
    const [text, setText] = useState('');
    const [said, setSaid] = useState<string | null>(null);
    const send = (key: string, reply: { choice: number } | { text: string }) => {
        setBusy(key);
        setSaid(null);
        api.workReply(work.id, reply)
            .then((answer) => onAnswered(tr.router.answered(answer.said)))
            .catch((e) => setSaid(problemOf(e)))
            .finally(() => setBusy(null));
    };
    return (
        <>
            {expects?.kind === 'choice' ? (
                <div class="k-card-actions" role="group" aria-label={work.question?.text ?? work.title}>
                    {expects.options.map((option, at) => (
                        <Button key={option} kind={at === 0 ? 'dark' : 'plain'} busy={busy === `c${at}`} disabled={busy !== null} onClick={() => send(`c${at}`, { choice: at })}>
                            {option}
                        </Button>
                    ))}
                </div>
            ) : (
                <form
                    class="k-face-ask-field"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (text.trim()) send('text', { text: text.trim() });
                    }}
                >
                    <Input
                        value={text}
                        maxLength={2000}
                        aria-label={work.question?.text ?? ''}
                        placeholder={tr.face.answerHint}
                        disabled={busy !== null}
                        onInput={(event) => setText((event.currentTarget as HTMLInputElement).value)}
                    />
                    <Button type="submit" kind="dark" busy={busy === 'text'} disabled={!text.trim()}>
                        {tr.face.send}
                    </Button>
                </form>
            )}
            {said && (
                <p class="k-small k-face-trouble" role="alert">
                    {said}
                </p>
            )}
        </>
    );
}

/**
 * Ответы на вопрос работы кнопками: нажатие — `POST /api/v1/works/{id}/do {action: answer}`, ответ шлюза уходит в
 * `onAnswered` (его же сказали бы голосом); первая кнопка — главная, «опасные» — красные.
 */
export function AnswerButtons({ work, onAnswered }: { work: WorkView; onAnswered: (said: string) => void }) {
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<string | null>(null);
    const answers = answersOf(work);
    const expects = work.question?.expects?.kind;
    if (expects === 'choice' || expects === 'free') return <ReplyControls work={work} onAnswered={onAnswered} />;
    if (answers.length === 0) return <p class="k-sub">{tr.router.answerAloud}</p>;
    // Ответ шлюза показывает тот, кто перечитывает: на вопрос ответили — работа уходит из «Ждёт вас» вместе с кнопками.
    const answer = (key: string, choice: WorkAnswer, to?: string) => {
        setBusy(key);
        setSaid(null);
        // «Применить» / «Включить» у темы: поставленная — сразу на пульте (shell/theme-apply.ts).
        if (choice === 'yes' && work.face === 'theme' && work.target) takeThemeWhenInstalled(work.target);
        api.workAnswer(work.id, choice, to)
            .then((reply) => onAnswered(tr.router.answered(reply.said)))
            .catch((e) => {
                setSaid(problemOf(e));
                onAnswered('');
            })
            .finally(() => setBusy(null));
    };
    return (
        <>
            <div class="k-card-actions">
                {answers.map((entry, at) => {
                    const key = `${entry.answer}${entry.to ?? ''}`;
                    return (
                        <Button
                            key={key}
                            kind={entry.danger ? 'outline' : at === 0 ? 'dark' : 'plain'}
                            busy={busy === key}
                            disabled={busy !== null}
                            onClick={() => answer(key, entry.answer, entry.to)}
                        >
                            {entry.label}
                        </Button>
                    );
                })}
            </div>
            {said && (
                <p class="k-small k-face-trouble" role="alert">
                    {said}
                </p>
            )}
        </>
    );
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
