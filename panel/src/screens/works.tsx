// «Работы» (docs/plans/router-and-works.md, решение 17, этап 6а): работы всех видов — приложения мастерской (`app`),
// фоновые инструменты (`tool`), задачи приложений (`task`), работы в рабочих папках (`folder`, этап 3), работы систем.
// In the one interface (docs/plans/one-interface.md, stage 4) they are the tasks of «Задачи» (screens/tasks.tsx) and the
// rows of the character's panel (screens/now.tsx); each run opens its full page `#/works/<работа>/<вкладка>`
// (screens/work.tsx). A work in a work folder begins from «Поручить задачу» (screens/give-task.tsx); the work folders stay
// with the works (`#/works/folders`, screens/work-folders.tsx). `#/works` without a work opens «Задачи»; a Turbo's own
// panel and a speaker's panel through this computer keep the former shell (answer 2), and there `#/works` is a page of
// its own with the same parts. The list is `GET /api/v1/works` with the gateway's groups, read again on changes of the
// works and every few seconds while something goes on. The words about a work below serve the page, the panel and the
// desk's widget «Работы».

import { useEffect, useState } from 'preact/hooks';

import { WorkGroup, WorkSystemView, WorkView, WorkWait, api, problemOf } from '../api';
import { formatDate, formatNumber, tr } from '../i18n';
import { type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { takeThemeWhenInstalled } from '../shell/theme-apply';
import '../kit/areas/face.css';
// The rules the desk's widget «Работы», the spend and the work folders still use (until their stages).
import '../ui/works.css';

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

/** How a work that has not ended stands, in a word, as the hub counts it (an offer to tell more waits for nobody); it ended: none. */
const openWord = (work: WorkView): string | null => (!work.group || work.group === 'recent' ? null : tr.tasks.states[work.group]);

/** What the work said at its end. None of one stopped while it waited for an answer: it said that before the stop. */
export const endLine = (work: WorkView): string | undefined => (work.result?.beforeStop ? undefined : work.result?.line);

/** Чем кончилась работа: что стало с вещью, иначе — состояние. «Ответить быстро» — быстрый ответ, не остановка. */
export function endWord(work: WorkView): string {
    const open = openWord(work);
    if (open) return open;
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
    // Held, stopped or cut off: a stone, never «готово» (docs/plans/continuous-talk-b9-fixes.md, layer 1).
    if (work.state === 'stopped' || work.state === 'interrupted' || work.state === 'paused' || work.state === 'unfinished') return 'wk-dot is-off';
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

/** The state of a work as the kit's dot: runs (blinking), waits in the queue (stone), failed (red), else done (green). */
export function toneOf(work: WorkView): Tone {
    if (work.group === 'going' || work.state === 'working') return 'run';
    if (work.group === 'asking') return 'warn';
    if (work.group === 'queued' || work.state === 'queued') return 'off';
    if (work.state === 'failed') return 'danger';
    if (work.state === 'unfinished') return 'warn';
    if (work.state === 'stopped' || work.state === 'interrupted' || work.state === 'paused') return 'off';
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
