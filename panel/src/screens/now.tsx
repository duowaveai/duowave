// «Сейчас» (docs/plans/onboarding-computer.md, часть I; docs/plans/mobile-app.md, решение 9A): что ждёт вас, что идёт,
// что готово — лентой карточек хаба (`GET /api/v1/client/now`), той же, что рисует телефон: пульт и телефон всегда
// показывают одно и то же. Нажатие на карточке идёт хабу (`POST /client/tap`), живой канал говорит `client.now`, и
// лента перечитывается. Вокруг ДиВи на сцене — подключённые инструменты: зелёная рамка — работает, тёмная — ждёт ответа.
//
// «Работы» of the character's panel (docs/plans/one-interface.md, stage 4; boards `PcFace`, `PcQuestions`, `PhFace`) are
// `NowList`: «Ждёт вас» as cards in order, the oldest first, only the first with the dark button; «Идёт» and «Готово
// сегодня» as rows. Beside the hub's feed «Идёт» holds what used to stand in the top bar: the workshop agent's job
// («Делаю виджет»), the install of an app and the voice being set up. The works list (`/api/v1/works`) adds how long a
// work runs and how it ended. The desk's own card (`NowWidget`) keeps its look until the desk is drawn (decision 5).
//
// The computer's timers come in the same feed (stage 6 of docs/plans/agent-first-decisions.md): a ringing one is a card
// of «Ждёт вас» with «Стоп», a going one a row of «Идёт» that counts down by the second, with «Отменить».

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, type ClientCardView, type ClientNowView, type HomeVoiceAnswer, type WorkSystemView, type WorkView } from '../api';
import { Answers } from '../cards/answers';
import { CardView, type CardData } from '../cards/card';
import { tr } from '../i18n';
import { openCube } from '../shell/cube';
import { Mark } from '../kit/frame';
import { Badge, Button, Chip, Empty, Note, SkeletonRows } from '../kit/parts';
import { showSettling, settlingLine, useSettling } from '../magicplace/settling';
import { dropPending, retryPending, usePendingInstall } from '../magicplace/pending-install';
import { installProgress, onInstallProgress, showInstallWizard } from '../magicplace/wizard-state';
import { usePoll } from '../poll';
import { doingWords, plaqueWords, useAgentJobs, useWidgetDraft, type AgentJobs, type PlaqueJob } from '../shell/agent-plaque';
import { usePanel } from '../shell/context';
import {  remember, useRecalled } from '../shell/memory';
import { sendLine } from '../chat/send';
import { goPlace, noteTalkChange, openProject } from '../chat/state';
import { clock, timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { Sheet } from '../ui/sheet';
import { useWidgetSize } from '../ui/widget';
import { VIA } from '../via';
import { asksOwner, goesOn, pendingWords, plainName, rereadVoiceWaiting, showVoiceWaiting, useVoiceWaiting } from '../voice/pending-voice';
import { timerClock } from '../voice/pill-model';
import { gatewayNow, systemTitle, useOpenWork, useSaid, useSystems, useWorks } from './works';
import { WorkIcon, WorkRow } from './work-row';
import '../kit/areas/face.css';
import '../ui/now.css';

/** Вид стола компьютера без колонки, по человеку (память пульта). */
export const DESK_VIEW = 'desk-view';
export type DeskView = 'desk' | 'list';

/** Пока что-то идёт — чаще: строка шага меняется. */
const GOING_MS = 4_000;
/** Сколько карточек у карточки стола. */
const ON_CARD = 3;

/** Лента «Сейчас»: сразу, по живому каналу (`client.now` поднимает версию пульта) и чаще, пока что-то идёт. */
export function useNow(on = true): { now: ClientNowView | null; problem: string | null; reread: () => void; set: (now: ClientNowView) => void } {
    const panel = usePanel();
    const [now, setNow] = useState<ClientNowView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    // A timer's row ticks by itself, and its changes come by the live channel: it is no reason to read the feed often.
    const going = !!now?.sections.some((section) => section.id === 'going' && section.cards.some((card) => card.from.kind !== 'timer'));
    const reread = usePoll({
        on,
        every: going ? GOING_MS : 0,
        version: panel.version,
        settle: 800,
        read: (signal) =>
            api
                .clientNow(signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setNow(next);
                    setProblem(null);
                })
                .catch((error) => {
                    if (!signal.aborted) setProblem(problemOf(error));
                }),
    });
    return { now, problem, reread, set: setNow };
}

/** Go to a page of its own from «Задачи». */
function useLeave(): (section: string, tab?: string, item?: string) => void {
    const panel = usePanel();
    return (section, tab, item) => panel.go(section, tab, item);
}

/** Where a card's work is talked about: its project, the chat, else its own page (for those who see «Работы»). */
function useOpenCard(): (item: ClientCardView) => void {
    const panel = usePanel();
    return (item) => {
        if (item.thread) return openProject(item.thread.id);
        if (item.chat) return goPlace('chat');
        if (item.from.kind === 'work' && can('settings.edit')) panel.go('works', item.from.id);
    };
}

// ─── The desk's own card (kept as it is until the desk is drawn) ─────────────────────────────────

/**
 * Одна строка ленты на карточке стола (docs/plans/own-agent/home-agent.md, этап 11; холст, доска PcDesk): где
 * попросили — «Чат» или проект, — что за дело и одна кнопка-глагол: первый ответ вопроса, «Стоп», «Открыть». Нажатие на
 * строку открывает дело там, где о нём говорили; вся карточка — в чате. Без мест (пульт Турбо) — карточка целиком.
 */
function NowItem({ item, onDone, whole = false, row = false }: { item: ClientCardView; onDone: () => void; whole?: boolean; row?: boolean }) {
    const open = useOpenCard();
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const tap = (fn: string, input?: unknown) => {
        if (fn === 'panel') return open(item);
        setBusy(true);
        setSaid(null);
        api.clientTap(item.id, fn, input)
            .then((tapped) => {
                if (tapped.open === 'panel') open(item);
                if (tapped.said) setSaid(tapped.said);
                if (tapped.again) sendLine(tapped.again, undefined, undefined, true);
                onDone();
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const verb = item.verb;
    if (!row && (whole || !verb)) {
        return (
            <li class={`now-item now-${item.state}`}>
                <button type="button" class="now-item-title" onClick={() => open(item)}>
                    {item.title}
                </button>
                <CardView app="client" card={item.card as CardData} tap={tap} busy={busy} />
                {said && (
                    <p class="small now-said" role="status">
                        {said}
                    </p>
                )}
            </li>
        );
    }
    return (
        <li class={`now-item now-row now-${item.state}`}>
            <button type="button" class="now-row-words" onClick={() => open(item)}>
                <span class="now-row-where">{item.thread?.title ?? tr.chat.fromChat}</span>
                <span class="now-row-title">{item.title}</span>
            </button>
            {verb && (
                <button
                    type="button"
                    class={`w-btn${item.state === 'asking' ? ' chat-ink' : ''}`}
                    disabled={busy}
                    onClick={() => tap(verb.tap, verb.with ?? {})}
                >
                    {verb.text}
                </button>
            )}
            {said && (
                <p class="small now-said now-row-said" role="status">
                    {said}
                </p>
            )}
        </li>
    );
}

/** Что сказать ДиВи, пока ленте нечего показать: фразы бывшего шага «Попробуйте» (часть G). Карточка стола. */
function Hints({ tools }: { tools: boolean }) {
    const t = tr.now;
    const panel = usePanel();
    return (
        <div class="now-hints">
            <span class="small">{t.hintsLead}</span>
            <ul class="now-hint-list">
                {hintPhrases().map((phrase) => (
                    <li key={phrase} class="now-hint">
                        {phrase}
                    </li>
                ))}
            </ul>
            {!tools && (
                <p class="small now-tools-hint">
                    {t.toolsHint}{' '}
                    <button type="button" class="now-link" onClick={() => panel.go('settings', 'connections')}>
                        {t.toolsOpen}
                    </button>
                </p>
            )}
        </div>
    );
}

/** The phrases to say while nothing goes on: «ДиВи, сделай виджет…». */
function hintPhrases(): string[] {
    const demos = tr.onbTry.demos;
    const wake = tr.onbTry.wake.computer;
    return [demos.widget.phrase, demos.search.phrase, demos.memory.phrase, demos.game.phrase].map((phrase) => tr.onbTry.ask(wake, phrase));
}

/** Найденные на этом компьютере инструменты (системы работ, кроме нашей). */
function useTools(): WorkSystemView[] | null {
    const [systems, setSystems] = useState<WorkSystemView[] | null>(null);
    useEffect(() => {
        const abort = new AbortController();
        api.workSystems(abort.signal)
            .then((list) => setSystems(list.systems.filter((system) => system.id !== 'duowave' && system.ready.ready)))
            .catch(() => !abort.signal.aborted && setSystems([]));
        return () => abort.abort();
    }, []);
    return systems;
}

/** Строки с одной кнопкой — у пульта дома, где есть чат; у пульта Турбо и в окне колонки — карточки целиком. */
function useRows(): boolean {
    const panel = usePanel();
    return panel.role.role !== 'helper' && !VIA;
}

/** Сколько строк раздела у карточки стола. */
const ROWS_ON_CARD = 3;

/**
 * Главная карточка стола (холст, доска PcDesk): «Ждёт вас», «Идёт», «Готово» — по строке на дело с одной кнопкой; весь
 * список — листом. Внизу — подсказка «Что там у меня?»: верхнюю строку читают вслух, и «да» или «нет» на неё отвечает.
 * Без мест (пульт Турбо) — как раньше: по карточке на работу, весь список — переключателем.
 */
export function NowWidget() {
    const t = tr.now;
    const rows = useRows();
    const { now, problem, reread } = useNow();
    const tools = useTools();
    const [all, setAll] = useState(false);
    const size = useWidgetSize();
    if (!now) return <p class="small m-0">{problem ? t.unavailable : t.loading}</p>;
    const section = (id: string) => now.sections.find((one) => one.id === id)?.cards ?? [];
    const asking = section('asking');
    const going = section('going');
    const done = section('done');
    // Wide and tall on the grid (docs/plans/desk-widgets.md, stage 3): a line each, the cards open by a tap.
    if (size === 'wide' || size === 'tall') {
        const shown = [...asking, ...going, ...done].slice(0, size === 'wide' ? 2 : 5);
        return (
            <div class={`now-card is-lines is-${size}`}>
                <button type="button" class="small now-summary now-summary-all" onClick={() => setAll(true)}>
                    {t.summary(going.length, asking.length)}
                </button>
                {shown.length > 0 ? (
                    <ul class="now-items">
                        {shown.map((item) => (
                            <NowItem key={item.id} item={item} onDone={reread} row />
                        ))}
                    </ul>
                ) : (
                    <Hints tools={(tools?.length ?? 0) > 0} />
                )}
                {all && (
                    <Sheet title={t.title} onClose={() => setAll(false)}>
                        <NowList />
                    </Sheet>
                )}
            </div>
        );
    }
    if (!rows) {
        const shown = [...asking, ...going, ...done].slice(0, ON_CARD);
        return (
            <div class="now-card">
                <p class="small now-summary">{t.summary(going.length, asking.length)}</p>
                {shown.length > 0 ? (
                    <ul class="now-items">
                        {shown.map((item) => (
                            <NowItem key={item.id} item={item} onDone={reread} whole />
                        ))}
                    </ul>
                ) : (
                    <Hints tools={(tools?.length ?? 0) > 0} />
                )}
                {asking.length + going.length + done.length > shown.length && (
                    <button type="button" class="w-btn self-start" onClick={() => remember(DESK_VIEW, 'list' satisfies DeskView)}>
                        {t.all}
                    </button>
                )}
            </div>
        );
    }
    const any = asking.length + going.length + done.length > 0;
    const more = now.sections.some((one) => one.cards.length > ROWS_ON_CARD);
    return (
        <div class="now-card">
            {now.sections
                .filter((one) => one.cards.length > 0)
                .map((one) => (
                    <section key={one.id} class={`now-section now-section-${one.id}`} aria-label={one.title}>
                        <h3 class="now-section-title">
                            {one.title} {one.id === 'asking' && <span class="now-count">{one.cards.length}</span>}
                        </h3>
                        <ul class="now-items">
                            {one.cards.slice(0, ROWS_ON_CARD).map((item) => (
                                <NowItem key={item.id} item={item} onDone={reread} />
                            ))}
                        </ul>
                    </section>
                ))}
            {!any && <Hints tools={(tools?.length ?? 0) > 0} />}
            {more && (
                <button type="button" class="w-btn self-start" onClick={() => setAll(true)}>
                    {t.all}
                </button>
            )}
            {any && <p class="small now-whats-up">{tr.chat.whatsUp(tr.onbTry.wake.computer)}</p>}
            {all && (
                <Sheet title={t.title} onClose={() => setAll(false)}>
                    <NowList />
                </Sheet>
            )}
        </div>
    );
}

// ─── «Работы» of the character's panel ───────────────────────────────────────────────────────────

/** A running thing that is not a work of the hub: an install, the voice being set up. */
export interface SetupRow {
    key: string;
    title: string;
    sub: string;
    /** Done share, 0–100, when it is known. */
    share?: number;
    warn?: boolean;
    /** It ended: «Готово сегодня», not «Идёт». */
    done?: boolean;
    action?: { label: string; act: () => void };
}

/**
 * What the install pill of the top bar said (magicplace/wizard.tsx `InstallPill`), as rows: the folded install wizard,
 * the character's voice still settling after it, an app chosen while the speaker is not the centre yet, the voice being
 * set up. The same order of importance: the wizard's run hides the voice's rows until it ends.
 */
export function useSetupRows(): SetupRow[] {
    const t = tr.face;
    const [, rerender] = useState(0);
    useEffect(() => onInstallProgress(() => rerender((n) => n + 1)), []);
    const progress = installProgress();
    const waiting = usePendingInstall();
    const settling = useSettling();
    const voice = useVoiceWaiting()?.pending;
    const rows: SetupRow[] = [];
    // The wizard folded into the pill: its run, then «Готово».
    if (progress?.hidden)
        rows.push({
            key: 'install',
            title: progress.title,
            sub: progress.finished ? t.installDone : (progress.detail ?? t.installStep(progress.done, progress.total)),
            share: progress.finished || progress.total <= 0 ? undefined : (progress.done / progress.total) * 100,
            done: progress.finished,
            action: { label: tr.face.open, act: showInstallWizard },
        });
    const wizardDone = !progress || (progress.hidden && progress.finished);
    if (settling && wizardDone)
        rows.push({
            key: 'settling',
            title: settling.name,
            sub: settlingLine(settling),
            share: settling.percent ?? undefined,
            warn: !!settling.failed,
            action: { label: t.details, act: showSettling },
        });
    if (!progress && waiting?.blocked) {
        const { title, blocked } = waiting;
        const choose = async () => {
            const drop = await ask({ title: t.blockedTitle(title), text: blocked, ok: t.blockedDrop, cancel: t.blockedKeep, danger: true });
            if (drop) dropPending();
            else retryPending();
        };
        rows.push({ key: 'pending', title, sub: blocked, warn: true, action: { label: t.decide, act: () => void choose() } });
    } else if (!progress && waiting)
        rows.push({ key: 'pending', title: waiting.title, sub: waiting.problem ?? (waiting.step ? t.pendingPreparing : t.pendingWaits), warn: !!waiting.problem });
    if (voice && goesOn(voice) && wizardDone)
        rows.push({
            key: 'voice',
            title: plainName(voice.backupOf?.title ?? voice.title),
            sub: voice.detail ?? pendingWords(voice, voice.title),
            share: voice.progress ?? undefined,
            action: { label: t.details, act: showVoiceWaiting },
        });
    return rows;
}

/** How many things of «Идёт» are not works of the hub: what the face's «N идёт» does not count yet. */
export function useSetupRunning(): number {
    return useSetupRows().filter((row) => !row.done).length;
}

/** The gateway's milliseconds on our clock. */
const ours = (ms: number, skew: number): number => ms - skew;

const isToday = (ms: number): boolean => new Date(ms).toDateString() === new Date().toDateString();

/** «2 мин», «1 ч 5 мин»: how long a work runs, to the minute. */
function ranFor(ms: number): string {
    const minutes = Math.floor(Math.max(0, ms) / 60_000);
    if (minutes < 1) return tr.face.ranSeconds;
    if (minutes < 60) return tr.face.ranMinutes(minutes);
    return tr.face.ranHours(Math.floor(minutes / 60), minutes % 60);
}

/** A task's step begins with its share: «60%, склеиваю второй кусок» (talk/task_work.rs). */
function shareOf(step: string | undefined): number | undefined {
    const found = step ? /^(\d{1,3})\s?%/.exec(step.trim()) : null;
    return found ? Math.min(100, Number(found[1])) : undefined;
}

/** Initials of who asks: «Claude Code» → «CC». */
function initials(name: string): string {
    return (
        name
            .split(/\s+/)
            .filter(Boolean)
            .slice(0, 2)
            .map((word) => word[0]?.toUpperCase() ?? '')
            .join('') || '?'
    );
}

/** A clock that ticks every ten seconds while `on`: the minutes of a running work, without a request. */
function useSlowTick(on: boolean): number {
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        if (!on) return;
        setNow(Date.now());
        const timer = window.setInterval(() => setNow(Date.now()), 10_000);
        return () => window.clearInterval(timer);
    }, [on]);
    return now;
}

/** A question of the hub's feed as a card: who asks and where, when, the question, what will go out, the answers. */
function AskCard({
    item,
    one,
    main,
    who,
    skew,
    onSaid,
}: {
    item: ClientCardView;
    one: boolean;
    main: boolean;
    who: string | null;
    skew: number;
    onSaid: (title: string, said: string) => void;
}) {
    const open = useOpenCard();
    const card = item.card as CardData;
    const what = item.thread ? tr.face.inProject(item.thread.title) : item.title.charAt(0).toLowerCase() + item.title.slice(1);
    const title = who ? tr.face.askWho(who, what) : item.title;
    const quotes = (card.rows ?? []).map((row) => row.text).filter(Boolean);
    return (
        <article class={`k-face-ask${one ? ' is-one' : ''}`} aria-label={title}>
            <div class="k-face-ask-head">
                {one && <span class="k-face-ask-avatar">{who ? initials(who) : <Mark size={24} />}</span>}
                <h4 class="k-face-ask-title">{title}</h4>
                <span class="k-small k-face-ask-time">{timeAgo(new Date(ours(item.updatedAt, skew)).toISOString())}</span>
            </div>
            {card.cap && <p class="k-face-ask-text">{card.cap}</p>}
            {quotes.map((quote) => (
                <p key={quote} class="k-face-ask-quote">
                    {quote}
                </p>
            ))}
            {card.empty && <p class="k-sub">{card.empty}</p>}
            {/* The hub's answers as sent, as in the chat, «Работы» and on the board (cards/answers.tsx). */}
            <Answers item={item} main={main} verb onOpen={() => open(item)} onSaid={(said) => onSaid(item.title, said)} />
        </article>
    );
}

/** The voice that waits for the owner's answer (voice/pending-voice.tsx): a question card like the others. */
function VoiceAsk({ one, main }: { one: boolean; main: boolean }) {
    const t = tr.face;
    const pending = useVoiceWaiting()?.pending;
    const [busy, setBusy] = useState<HomeVoiceAnswer | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    if (!pending || !asksOwner(pending)) return null;
    const name = plainName(pending.backupOf?.title ?? pending.title);
    const answer = async (what: HomeVoiceAnswer) => {
        setBusy(what);
        setFailed(null);
        try {
            await api.answerHomeVoiceWaiting(what);
        } catch (e) {
            setFailed(problemOf(e));
        } finally {
            setBusy(null);
            rereadVoiceWaiting();
        }
    };
    const admin = can('models.manage');
    const first = pending.state === 'tight' ? ('anyway' as const) : ('retry' as const);
    return (
        <article class={`k-face-ask${one ? ' is-one' : ''}`} aria-label={t.voiceAsk(name)}>
            <div class="k-face-ask-head">
                {one && (
                    <span class="k-face-ask-avatar">
                        <Mark size={24} />
                    </span>
                )}
                <h4 class="k-face-ask-title">{t.voiceAsk(name)}</h4>
            </div>
            <p class="k-face-ask-text">{pendingWords(pending, pending.title)}</p>
            {admin ? (
                <div class="k-card-actions">
                    <Button kind={main ? 'dark' : 'plain'} busy={busy === first} disabled={busy !== null} onClick={() => void answer(first)}>
                        {first === 'anyway' ? t.voiceAnyway : t.voiceRetry}
                    </Button>
                    <Button kind="outline" busy={busy === 'cancel'} disabled={busy !== null} onClick={() => void answer('cancel')}>
                        {t.voiceCancel}
                    </Button>
                </div>
            ) : (
                <p class="k-sub">{t.voiceAdminOnly}</p>
            )}
            {failed && (
                <p class="k-small k-face-trouble" role="alert">
                    {failed}
                </p>
            )}
        </article>
    );
}

/** The workshop agent's job that has no work in the list (an older hub): its own row. */
function JobLine({ entry, jobs, others }: { entry: PlaqueJob; jobs: AgentJobs; others: PlaqueJob[] }) {
    const panel = usePanel();
    const widget = useWidgetDraft(entry.job.draft, entry.whose === 'station' ? (jobs.station ?? undefined) : undefined);
    const words = plaqueWords(entry, others, widget, jobs.tick);
    const open = () => {
        if (entry.whose === 'station') panel.go('skills', 'workshop', entry.job.draft, { on: 'station' });
        else panel.go('skills', 'workshop', entry.job.draft);
    };
    const busy = entry.job.busy;
    // Going: «Делаю виджет «Погода»» and what the agent is at; ended: the thing and how it ended. An ended one opens by
    // its words, so it needs no button.
    const thing = words.doing.charAt(0).toUpperCase() + words.doing.slice(1);
    const failed = !busy && entry.job.last?.kind === 'failed';
    return (
        <WorkRow
            icon={<WorkIcon kind="app" />}
            mark={busy ? null : failed ? 'failed' : 'done'}
            title={busy ? words.what : thing}
            sub={busy ? (jobs.trouble ?? words.doing) : words.what}
            meta={busy ? ranFor(jobs.tick + entry.offset - entry.job.since) : null}
            warn={failed}
            onOpen={open}
            actions={
                busy && (
                    <Button size="sm" busy={jobs.stopping} onClick={() => void jobs.stop(entry)}>
                        {tr.face.stop}
                    </Button>
                )
            }
        />
    );
}

/** Things of «Идёт»: a work of the hub with its time and the agent's own words, or a row of its own. */
function GoingLine({ item, work, job, now, onSaid }: { item: ClientCardView; work?: WorkView; job?: PlaqueJob; now: number; onSaid: (title: string, said: string) => void }) {
    const open = useOpenCard();
    const [busy, setBusy] = useState(false);
    const card = item.card as CardData;
    const queued = item.state === 'queued';
    // The workshop agent's own words are finer than the hub's step: «пишет panel.js», «думает 23 с».
    const doing = job?.job.busy ? doingWords(job.job.last, now + job.offset) : null;
    const step = card.cap;
    const stop = async () => {
        const sure = await ask({
            title: tr.router.stopTitle,
            text: queued ? tr.router.stopQueuedText(item.title) : tr.router.stopText(item.title),
            ok: tr.router.stop,
            danger: true,
        });
        if (!sure) return;
        setBusy(true);
        api.clientTap(item.id, 'stop', {})
            .then((tapped) => onSaid(item.title, tapped.said ?? ''))
            .catch((error) => onSaid(item.title, problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <WorkRow
            icon={<WorkIcon work={work} from={item.from} />}
            title={item.title}
            sub={doing ?? step}
            meta={queued ? tr.face.queued : work ? ranFor(now - work.startedAt) : null}
            share={queued ? undefined : shareOf(work?.step ?? step)}
            onOpen={() => open(item)}
            actions={
                <Button size="sm" busy={busy} onClick={() => void stop()}>
                    {tr.face.stop}
                </Button>
            }
        />
    );
}

/** A work on pause: its plan's place, and «Продолжить» (the board's own action on a task's row, `w-<id>`). */
function PausedLine({ work, onSaid }: { work: WorkView; onSaid: (title: string, said: string) => void }) {
    const open = useOpenWork();
    const [busy, setBusy] = useState(false);
    const resume = () => {
        setBusy(true);
        api.boardDo(`w-${work.id}`, { action: 'resume' })
            .then(() => noteTalkChange('talk.changed'))
            .catch((error) => onSaid(work.title, problemOf(error)))
            .finally(() => setBusy(false));
    };
    const plan = work.plan;
    return (
        <WorkRow
            icon={<WorkIcon work={work} />}
            title={work.title}
            sub={plan && plan.total > 0 ? tr.projects.paused(plan.done, plan.total) : tr.projects.paused()}
            onOpen={() => open(work.id)}
            actions={
                <Button size="sm" kind="dark" busy={busy} onClick={resume}>
                    {tr.projects.resume}
                </Button>
            }
        />
    );
}

/** A timer of the computer going or paused: its time left by the second, by the gateway's clock, and «Отменить». */
function TimerLine({ item, skew, onSaid }: { item: ClientCardView; skew: number; onSaid: (title: string, said: string) => void }) {
    const card = item.card as CardData;
    const ring = card.rings?.[0];
    const ends = ring ? Date.parse(ring.endsAt) : Number.NaN;
    const [at, setAt] = useState(() => Date.now());
    useEffect(() => {
        if (!Number.isFinite(ends)) return;
        const timer = window.setInterval(() => setAt(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [ends]);
    const [busy, setBusy] = useState(false);
    const left = Number.isFinite(ends) ? Math.max(0, (ends - gatewayNow(skew, at)) / 1000) : null;
    const total = ring?.total;
    const share = left !== null && total ? Math.min(100, Math.max(0, ((total - left) / total) * 100)) : undefined;
    const first = card.buttons?.[0];
    const tap = () => {
        if (!first) return;
        setBusy(true);
        api.clientTap(item.id, first.tap, first.with ?? {})
            .then((tapped) => onSaid(item.title, tapped.said ?? ''))
            .catch((error) => onSaid(item.title, problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <WorkRow
            icon={<WorkIcon from={item.from} />}
            title={item.title}
            sub={left !== null ? tr.face.timerLeft(timerClock(left)) : card.cap}
            share={share}
            actions={
                first && (
                    <Button size="sm" busy={busy} onClick={tap}>
                        {first.text}
                    </Button>
                )
            }
        />
    );
}

/**
 * A work that ended today: what came of it, when, and a button only when it leads somewhere the words do not — the whole
 * answer, the hub's own button («Открыть в Claude Code»), the desk, the try-on.
 */
function DoneLine({ item, work, skew }: { item: ClientCardView; work?: WorkView; skew: number }) {
    const panel = usePanel();
    const open = useOpenCard();
    const leave = useLeave();
    const [busy, setBusy] = useState(false);
    const card = item.card as CardData;
    const first = card.buttons?.[0];
    const line = card.rows?.[0]?.text ?? card.cap;
    const end = work?.result?.end as string | undefined;
    let action: preact.ComponentChildren = null;
    if (first?.tap === 'panel' && item.from.kind === 'work' && can('settings.edit'))
        // «Весь ответ»: the agent's whole answer is on the work's page.
        action = (
            <Button
                size="sm"
                onClick={() => panel.go('works', item.from.id)}
            >
                {first.text}
            </Button>
        );
    else if (first && first.tap !== 'panel')
        action = (
            <Button
                size="sm"
                busy={busy}
                onClick={() => {
                    setBusy(true);
                    void api.clientTap(item.id, first.tap, first.with ?? {}).finally(() => setBusy(false));
                }}
            >
                {first.text}
            </Button>
        );
    else if (end === 'desk')
        action = (
            <Button size="sm" onClick={() => leave('apps', 'desk')}>
                {tr.face.toDesk}
            </Button>
        );
    else if (end === 'fitting' && work?.target)
        action = (
            <Button size="sm" onClick={() => leave('fitting', work.target)}>
                {tr.face.fit}
            </Button>
        );
    const failed = item.state === 'failed';
    return (
        <WorkRow
            icon={<WorkIcon work={work} from={item.from} />}
            mark={failed ? 'failed' : 'done'}
            title={item.title}
            sub={line}
            meta={clock(new Date(ours(item.updatedAt, skew)).toISOString())}
            warn={failed}
            onOpen={() => open(item)}
            actions={action}
        />
    );
}

/** The heading of a part of «Работы»: its name and, at «Ждёт вас», how many. */
function Part({ title, count, quiet, children }: { title: string; count?: number; quiet?: boolean; children: preact.ComponentChildren }) {
    return (
        <section class="k-face-part" aria-label={title}>
            <div class="k-face-part-head">
                <h3 class="k-face-part-title">{title}</h3>
                {count !== undefined && (quiet ? <em class="k-face-part-count k-num">{count}</em> : <Badge count={count} />)}
            </div>
            {children}
        </section>
    );
}

/** «Задачи» with nothing in them: a quiet line of what to say, and where the AI tools are connected. */
function TasksHints({ tools }: { tools: boolean }) {
    const t = tr.now;
    return (
        <div class="k-tasks-hints">
            <p class="k-sub">{t.hintsLead}</p>
            <div class="k-chips">
                {hintPhrases().map((phrase) => (
                    <Chip key={phrase}>{phrase}</Chip>
                ))}
            </div>
            {!tools && (
                <button type="button" class="k-tasks-link" onClick={() => openCube('mine')}>
                    {tr.hub.tasksTools}
                </button>
            )}
        </div>
    );
}

/** While nothing waits and nothing goes on: what to say, and where the AI tools are connected. */
function KitHints({ tools }: { tools: boolean }) {
    const t = tr.now;
    const leave = useLeave();
    return (
        <Empty
            title={t.nothing}
            text={t.hintsLead}
            action={
                <>
                    <div class="k-chips">
                        {hintPhrases().map((phrase) => (
                            <Chip key={phrase}>{phrase}</Chip>
                        ))}
                    </div>
                    {!tools && (
                        <>
                            <p class="k-sub">{t.toolsHint}</p>
                            <Button onClick={() => leave('settings', 'connections')}>{t.toolsOpen}</Button>
                        </>
                    )}
                </>
            }
        />
    );
}

/**
 * «Работы»: «Ждёт вас» — the questions as cards, the oldest first, only the first with the dark button (board
 * `PcQuestions`; one question — the warm card of `PcFace`); «Идёт» — the works of the hub and what used to stand in the
 * top bar (the workshop agent, an install, the voice); «Готово сегодня» — what ended today, older ones are in «История».
 */
export function NowList({ project, framed }: { project?: string | null; framed?: boolean } = {}) {
    const t = tr.face;
    const panel = usePanel();
    const { now, problem, reread } = useNow();
    const { works } = useWorks(['going', 'queued', 'paused', 'recent']);
    const jobs = useAgentJobs();
    const setup = useSetupRows();
    const voice = useVoiceWaiting()?.pending;
    const tools = useTools();
    const [said, sayOnly] = useSaid();
    // A tap changed the feed: it is read again at once, not with the live channel's `client.now` only.
    const say = (title: string, text: string) => {
        sayOnly(title, text);
        reread();
    };
    const skew = panel.feed.skew;
    // «Задачи» filtered by a project (docs/plans/simpler-hub.md, decision 4): only that project's works; the rest of the
    // rows (an install, the voice, the workshop) belong to no project and stand only unfiltered.
    const mine = (item: ClientCardView) => project === undefined || project === null || item.thread?.id === project;
    const section = (id: string) => (now?.sections.find((one) => one.id === id)?.cards ?? []).filter(mine);
    const asking = [...section('asking')].sort((a, b) => a.updatedAt - b.updatedAt);
    const going = section('going');
    const done = section('done').filter((item) => isToday(ours(item.updatedAt, skew)));
    const tick = useSlowTick(going.length > 0);
    const systemIds = [...new Set(asking.flatMap((item) => (item.from.system ? [item.from.system] : [])))].sort().join(',');
    const systems = useSystems(systemIds);
    if (!now && problem) return <Note tone="warn">{tr.now.unavailable}</Note>;
    if (!now) return <SkeletonRows rows={3} label={tr.now.loading} />;

    const byId = new Map((works ?? []).map((work) => [work.id, work]));
    const workOf = (item: ClientCardView) => (item.from.kind === 'work' ? byId.get(item.from.id) : undefined);
    // A job of the workshop is a work of kind `app` whose target is its draft; one without such a work is a row of its own.
    const jobOf = (work?: WorkView) => (work?.kind === 'app' && work.target ? jobs.shown.find((entry) => entry.job.draft === work.target) : undefined);
    const covered = new Set((works ?? []).filter((work) => work.kind === 'app' && work.target).map((work) => work.target));
    const alone = works && (project === undefined || project === null) ? jobs.shown.filter((entry) => !covered.has(entry.job.draft)) : [];
    const aloneGoing = alone.filter((entry) => entry.job.busy);
    const aloneDone = alone.filter((entry) => !entry.job.busy);
    const all = project === undefined || project === null;
    const setupGoing = all ? setup.filter((row) => !row.done) : [];
    const setupDone = all ? setup.filter((row) => row.done) : [];
    const voiceAsks = all && !!voice && asksOwner(voice);
    const waitingCount = asking.length + (voiceAsks ? 1 : 0);
    const one = waitingCount === 1;
    const goingCount = going.length + aloneGoing.length + setupGoing.length;
    const doneCount = done.length + aloneDone.length + setupDone.length;
    // «На паузе» (docs/plans/projects-board.md, §6): held by a person, not going and not ended. One whose question
    // waits stands in «Ждёт вас».
    // A paused work names no project here: unfiltered only.
    const paused = all ? (works ?? []).filter((work) => work.group === 'paused') : [];
    const now0 = gatewayNow(skew, tick);
    const whoOf = (item: ClientCardView): string | null => (item.from.system ? systemTitle(item.from.system, systems) : null);
    const setupLine = (row: SetupRow) => (
        <WorkRow
            key={row.key}
            icon={<WorkIcon kind={row.key === 'voice' || row.key === 'settling' ? 'voice' : 'install'} />}
            mark={row.done ? 'done' : null}
            title={row.title}
            sub={row.sub}
            share={row.share}
            warn={row.warn}
            actions={
                row.action && (
                    <Button size="sm" onClick={row.action.act}>
                        {row.action.label}
                    </Button>
                )
            }
        />
    );

    // «Задачи» as in the sketch (owner 18.12): the three parts always, each a framed group with its count, «Пусто» in an
    // empty one; the hints only when all three are empty.
    if (framed) {
        const empty = <p class="k-tasks-empty">{tr.hub.tasksEmpty}</p>;
        const nothing = waitingCount + goingCount + doneCount + paused.length === 0;
        return (
            <div class="k-face-works is-framed">
                {said && <Note>{said}</Note>}
                <Part title={t.waiting} count={waitingCount} quiet>
                    <div class="k-tasks-group">
                        {voiceAsks && <VoiceAsk one={false} main />}
                        {asking.map((item, at) => (
                            <AskCard key={item.id} item={item} one={false} main={at === 0 && !voiceAsks} who={whoOf(item)} skew={skew} onSaid={say} />
                        ))}
                        {waitingCount === 0 && empty}
                    </div>
                </Part>
                <Part title={t.going} count={goingCount + paused.length} quiet>
                    <div class="k-tasks-group">
                        {going.map((item) => {
                            if (item.from.kind === 'timer') return <TimerLine key={item.id} item={item} skew={skew} onSaid={say} />;
                            const work = workOf(item);
                            return <GoingLine key={item.id} item={item} work={work} job={jobOf(work)} now={now0} onSaid={say} />;
                        })}
                        {aloneGoing.map((entry) => (
                            <JobLine key={`${entry.whose}:${entry.job.draft}`} entry={entry} jobs={jobs} others={aloneGoing.filter((other) => other !== entry)} />
                        ))}
                        {setupGoing.map(setupLine)}
                        {paused.map((work) => (
                            <PausedLine key={work.id} work={work} onSaid={say} />
                        ))}
                        {goingCount + paused.length === 0 && empty}
                    </div>
                </Part>
                <Part title={t.doneToday} count={doneCount} quiet>
                    <div class="k-tasks-group">
                        {setupDone.map(setupLine)}
                        {aloneDone.map((entry) => (
                            <JobLine key={`${entry.whose}:${entry.job.draft}`} entry={entry} jobs={jobs} others={[]} />
                        ))}
                        {done.map((item) => (
                            <DoneLine key={item.id} item={item} work={workOf(item)} skew={skew} />
                        ))}
                        {doneCount === 0 && empty}
                    </div>
                </Part>
                {nothing && <TasksHints tools={(tools?.length ?? 0) > 0} />}
            </div>
        );
    }
    return (
        <div class="k-face-works">
            {said && <Note>{said}</Note>}
            {waitingCount > 0 && (
                <Part title={t.waiting} count={waitingCount}>
                    <div class="k-face-asks">
                        {voiceAsks && <VoiceAsk one={one} main />}
                        {asking.map((item, at) => (
                            <AskCard key={item.id} item={item} one={one} main={at === 0 && !voiceAsks} who={whoOf(item)} skew={skew} onSaid={say} />
                        ))}
                    </div>
                </Part>
            )}
            {goingCount > 0 && (
                <Part title={t.going}>
                    <div class="k-face-list">
                        {going.map((item) => {
                            if (item.from.kind === 'timer') return <TimerLine key={item.id} item={item} skew={skew} onSaid={say} />;
                            const work = workOf(item);
                            return <GoingLine key={item.id} item={item} work={work} job={jobOf(work)} now={now0} onSaid={say} />;
                        })}
                        {aloneGoing.map((entry) => (
                            <JobLine key={`${entry.whose}:${entry.job.draft}`} entry={entry} jobs={jobs} others={aloneGoing.filter((other) => other !== entry)} />
                        ))}
                        {setupGoing.map(setupLine)}
                    </div>
                </Part>
            )}
            {paused.length > 0 && (
                <Part title={t.paused} count={paused.length}>
                    <div class="k-face-list">
                        {paused.map((work) => (
                            <PausedLine key={work.id} work={work} onSaid={say} />
                        ))}
                    </div>
                </Part>
            )}
            {doneCount > 0 && (
                <Part title={t.doneToday}>
                    <div class="k-face-list">
                        {setupDone.map(setupLine)}
                        {aloneDone.map((entry) => (
                            <JobLine key={`${entry.whose}:${entry.job.draft}`} entry={entry} jobs={jobs} others={[]} />
                        ))}
                        {done.map((item) => (
                            <DoneLine key={item.id} item={item} work={workOf(item)} skew={skew} />
                        ))}
                    </div>
                </Part>
            )}
            {waitingCount + goingCount + doneCount + paused.length === 0 && <KitHints tools={(tools?.length ?? 0) > 0} />}
        </div>
    );
}

// ─── «Стол / Список» and the tools around the DiVi (the desk, kept as it is) ─────────────────────

/** С этой ширины стол — свободное поле, уже — лента (тот же порог, что у стола, desk.tsx). */
const DESK_WIDE = '(min-width: 1100px)';

function useWideDesk(): boolean {
    const [wide, setWide] = useState(() => matchMedia(DESK_WIDE).matches);
    useEffect(() => {
        const list = matchMedia(DESK_WIDE);
        const update = () => setWide(list.matches);
        update();
        list.addEventListener('change', update);
        return () => list.removeEventListener('change', update);
    }, []);
    return wide;
}

/**
 * Вид стола компьютера: выбор человека, а без него — стол на широком экране и список на узком и на телефоне (там
 * стол — лента, владелец 28.11: переключатель есть и на телефоне).
 */
export function useDeskView(): DeskView {
    const wide = useWideDesk();
    return useRecalled<DeskView>(DESK_VIEW) ?? (wide ? 'desk' : 'list');
}
