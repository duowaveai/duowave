// System cards of a project's desk (docs/plans/widgets-apps.md, stage 2): what waits for a yes, what goes on, what left
// the home this month, what agents and systems did, the project's rules and its newest files. They stand on every
// project's desk from the start (`project: 'only'`); «Что ушло из дома» is offered on the personal desk too, for the
// whole home (`project: 'also'`). The project and its works come from the desk (DeskContext): one read for the top
// line and all the cards. The gateway checks who may see what: a card it refuses (403) hides, as does an empty one
// that has nothing to say.

import { useState } from 'preact/hooks';

import { ApiError, api, can, sessionStore, type ClockTimerView, type FolderItem, type RouterPlaces, type WorkView } from '../api';
import { useCardTap, useWorkCard } from '../cards/answers';
import { answersOf, cardRows } from '../cards/answers-model';
import { useOpenTask } from '../chat/open';
import { tr } from '../i18n';
import { Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { threadOfDesk, useDeskContext } from '../shell/widgets';
import { timeAgo } from '../time';
import { Sheet } from '../ui/sheet';
import { useWidgetEmpty } from '../ui/widget';
import { folderOf } from './projects';
import { dollars, dotOf, endLine, endWord, kindWord, placeWord, progressLine } from './works';

/** Rows a card shows at most. */
const SHOWN = 5;

/**
 * May this person answer the work's question: an admin, or the one who started it (a work with no starter, anyone).
 * The gateway keeps the same rule for project works (`POST /api/v1/works/{id}/do`).
 */
export function mayAnswer(work: WorkView): boolean {
    return can('settings.edit') || !work.origin?.who || work.origin.who === sessionStore.get()?.name;
}

/** Refused by the gateway: no right (403) or a gateway without this route (404). The card hides. */
const refused = (error: unknown): boolean => error instanceof ApiError && (error.status === 403 || error.status === 404);

/** A row's tap opens its task with its talk; of a hub before the tasks, an admin the work, anyone else the project. */
function useOpenRow(thread: string): (work: WorkView) => void {
    const panel = usePanel();
    const openTask = useOpenTask();
    return (work) => (work.task ? openTask(work.task) : can('settings.edit') ? panel.go('works', work.id) : panel.go('projects', thread));
}

/** The project of the desk on screen; null on a personal desk. */
function useDeskThread(): string | null {
    const desk = useDeskContext();
    return desk ? threadOfDesk(desk.key) : null;
}

/** The works of the desk's project; null on a personal desk or while they are read. */
function useProjectWorks(): { thread: string | null; works: WorkView[] | null; reread: () => void } {
    const desk = useDeskContext();
    const thread = useDeskThread();
    return { thread, works: thread ? (desk?.works ?? null) : null, reread: desk?.reread ?? (() => undefined) };
}

// ─── «Ждёт вашего «да»» ──────────────────────────────────────

export function ProjectAskingCard() {
    const { thread, works, reread } = useProjectWorks();
    const asking = (works ?? []).filter((work) => work.group === 'asking');
    useWidgetEmpty(asking.length === 0);
    if (!thread) return null;
    // On the grid it stays once it stood: it says it is empty (docs/plans/desk-widgets.md, «Loading, empty, error»).
    if (asking.length === 0) return <p class="w-cap m-0">{tr.desk.askingEmpty}</p>;
    return (
        <div class="w-rows">
            {asking.map((work) => (
                <AskingRow key={work.id} work={work} thread={thread} onAnswered={reread} />
            ))}
        </div>
    );
}

/**
 * A question of the project's works: its title, its words and the hub's answers as sent (the stage's hand check of
 * 11.12, finding 9). A choice or a field is answered in the project's chat.
 */
function AskingRow({ work, thread, onAnswered }: { work: WorkView; thread: string; onAnswered: () => void }) {
    const panel = usePanel();
    const open = useOpenRow(thread);
    const item = useWorkCard(work.id);
    const { busy, problem, tap } = useCardTap(item, { onOpen: () => open(work), onSaid: onAnswered });
    const t = tr.desk;
    const answers = item ? answersOf(item.card) : null;
    const asked = item ? cardRows(item.card) : [];
    let acts;
    if (!mayAnswer(work)) acts = <span class="w-cap">{t.waitsFor(work.origin.who ?? '')}</span>;
    else if (!answers || answers.choice || answers.input || answers.buttons.length === 0)
        acts = (
            <button type="button" class="w-btn" onClick={() => panel.go('projects', thread)}>
                {t.openInChat}
            </button>
        );
    else
        acts = answers.buttons.map((button, at) => (
            <button
                key={`b${at}`}
                type="button"
                class={`w-btn${at === 0 ? ' w-btn-ink' : ''}`}
                disabled={busy !== null}
                aria-busy={busy === `b${at}` || undefined}
                onClick={() => tap(`b${at}`, button.tap, button.with ?? {})}
            >
                {button.text}
            </button>
        ));
    return (
        <div class="w-row w-row-col desk-sys-row">
            <button type="button" class="w-row w-row-btn wk-widget-row" onClick={() => open(work)}>
                <span class={dotOf(work)} aria-hidden="true" />
                <span class="wk-widget-lines">
                    <span class="w-text">{work.title}</span>
                    {work.question?.text && <span class="w-cap">{work.question.text}</span>}
                </span>
            </button>
            {asked.length > 0 && <p class="w-cap desk-sys-asked">{asked.join('\n')}</p>}
            <div class="w-actions">{acts}</div>
            {problem && (
                <p class="w-cap m-0" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

// ─── «Идёт» ──────────────────────────────────────────────────

export function ProjectGoingCard() {
    const { thread, works } = useProjectWorks();
    const going = (works ?? []).filter((work) => work.group === 'going' || work.group === 'queued');
    useWidgetEmpty(going.length === 0);
    if (!thread) return null;
    if (going.length === 0) return <p class="w-cap m-0">{tr.desk.goingEmpty}</p>;
    return <WorkRows thread={thread} works={going} note={(work) => progressLine(work) || kindWord(work.kind)} />;
}

function WorkRows({ thread, works, note, time }: { thread: string; works: WorkView[]; note: (work: WorkView) => string; time?: (work: WorkView) => string }) {
    const open = useOpenRow(thread);
    return (
        <div class="w-rows">
            {works.map((work) => (
                <button key={work.id} type="button" class="w-row w-row-btn wk-widget-row" onClick={() => open(work)}>
                    <span class={dotOf(work)} aria-hidden="true" />
                    <span class="wk-widget-lines">
                        <span class="w-text">{work.title}</span>
                        <span class="w-cap">{note(work)}</span>
                    </span>
                    {time && <span class="w-cap desk-sys-time">{time(work)}</span>}
                </button>
            ))}
        </div>
    );
}

// ─── «Команда» ───────────────────────────────────────────────

/** A work an agent or a system did: in a work folder, by a work system. */
const byTeam = (work: WorkView): boolean => work.executor === 'system' || work.executor === 'folder' || !!work.system;

export function ProjectTeamCard() {
    const { thread, works } = useProjectWorks();
    const when = (work: WorkView): number => work.endedAt ?? work.updatedAt;
    const team = (works ?? [])
        .filter(byTeam)
        .sort((a, b) => when(b) - when(a))
        .slice(0, SHOWN);
    useWidgetEmpty(!thread || works === null);
    if (!thread || works === null) return null;
    if (team.length === 0) return <p class="w-cap m-0">{tr.desk.teamEmpty}</p>;
    return (
        <WorkRows
            thread={thread}
            works={team}
            note={(work) => (work.group !== 'asking' && (endLine(work) || progressLine(work))) || endWord(work)}
            time={(work) => timeAgo(new Date(when(work)).toISOString())}
        />
    );
}

// ─── «Правила» ───────────────────────────────────────────────

export function ProjectRulesCard() {
    const panel = usePanel();
    const thread = useDeskThread();
    const [timers, setTimers] = useState<ClockTimerView[] | null>(null);
    const [hidden, setHidden] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    usePoll({
        on: !!thread,
        version: panel.version,
        deps: [thread],
        read: (signal) =>
            api
                .clockSchedule(signal, thread ?? undefined)
                .then((schedule) => {
                    if (signal.aborted) return;
                    setTimers(schedule.timers.filter((timer) => timer.thread === thread));
                    setHidden(false);
                })
                .catch((error) => !signal.aborted && refused(error) && setHidden(true)),
    });
    useWidgetEmpty(!thread || hidden || timers === null);
    if (!thread || hidden || !timers) return null;
    if (timers.length === 0) return <p class="w-cap m-0">{tr.desk.rulesEmpty}</p>;
    const turn = (timer: ClockTimerView, on: boolean) => {
        setBusy(timer.id);
        api.switchClockTimer(timer.id, on)
            .then((next) => setTimers((old) => old?.map((entry) => (entry.id === next.id ? { ...entry, ...next, mayChange: entry.mayChange } : entry)) ?? old))
            .catch(() => undefined)
            .finally(() => setBusy(null));
    };
    return (
        <div class="w-rows">
            {timers.slice(0, SHOWN).map((timer) => (
                <div key={timer.id} class="w-row">
                    <span class="wk-widget-lines">
                        <span class="w-text">{timer.title}</span>
                        <span class="w-cap">{[timer.rhythm, timer.next].filter(Boolean).join(', ')}</span>
                    </span>
                    <Toggle
                        checked={timer.enabled}
                        label={tr.desk.ruleSwitch(timer.title)}
                        disabled={!timer.mayChange || busy !== null}
                        busy={busy === timer.id}
                        onChange={(on) => turn(timer, on)}
                    />
                </div>
            ))}
        </div>
    );
}

// ─── «Файлы» ─────────────────────────────────────────────────

/** Newest first; entries without a time last. */
const newest = (items: FolderItem[]): FolderItem[] =>
    [...items].sort((a, b) => (b.modified ? Date.parse(b.modified) : -Infinity) - (a.modified ? Date.parse(a.modified) : -Infinity) || a.name.localeCompare(b.name));

export function ProjectFilesCard() {
    const panel = usePanel();
    const desk = useDeskContext();
    const project = desk?.thread ?? null;
    const name = project ? folderOf(project) : undefined;
    const address = name ? `files/project/${name}` : null;
    const [items, setItems] = useState<FolderItem[] | null>(null);
    const [hidden, setHidden] = useState(false);
    usePoll({
        on: !!address,
        version: panel.version,
        deps: [address],
        read: (signal) =>
            api
                .folderBrowse(address ?? '', 0, 500)
                .then((page) => {
                    if (signal.aborted) return;
                    setItems(newest(page.items).slice(0, SHOWN));
                    setHidden(false);
                })
                .catch((error) => {
                    if (signal.aborted) return;
                    // No folder on disk yet reads as no files.
                    if (error instanceof ApiError && error.status === 403) setHidden(true);
                    else setItems([]);
                }),
    });
    const ready = !!project && !hidden && (!address || items !== null);
    useWidgetEmpty(!ready);
    if (!ready) return null;
    if (!address || !items || items.length === 0) return <p class="w-cap m-0">{tr.desk.filesEmpty}</p>;
    return (
        <div class="flex flex-col gap-8">
            <div class="w-rows">
                {items.map((item) => (
                    <button key={item.address} type="button" class="w-row w-row-btn" onClick={() => panel.go('folders', item.folder ? item.address : address)}>
                        <span class="w-text">{item.name}</span>
                        {item.modified && <span class="w-cap desk-sys-time">{timeAgo(item.modified)}</span>}
                    </button>
                ))}
            </div>
            <div class="w-actions">
                <button type="button" class="w-btn" onClick={() => panel.go('folders', address)}>
                    {tr.desk.allFiles}
                </button>
            </div>
        </div>
    );
}

// ─── «Что ушло из дома» ──────────────────────────────────────

export function ProjectAwayCard() {
    const panel = usePanel();
    // On a project's desk: that project. On a personal desk: the whole home.
    const thread = useDeskThread();
    const onProject = thread !== null;
    const [places, setPlaces] = useState<RouterPlaces | null>(null);
    const [hidden, setHidden] = useState(false);
    const [about, setAbout] = useState(false);
    const t = tr.desk;
    usePoll({
        version: panel.version,
        settle: 10_000,
        deps: [thread],
        read: (signal) =>
            api
                .routerPlaces(thread ?? undefined, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setPlaces(next);
                    setHidden(false);
                })
                .catch((error) => !signal.aborted && refused(error) && setHidden(true)),
    });
    useWidgetEmpty(hidden || !places);
    if (hidden || !places) return null;
    const money = places.money;
    return (
        <div class="flex flex-col gap-8">
            {places.total === 0 ? (
                <p class="w-cap m-0">{t.awayEmpty}</p>
            ) : (
                <>
                    <div class="desk-away-bar" role="img" aria-label={t.awayShares(places.places.map((entry) => `${placeWord(entry.place) ?? entry.place} ${entry.percent} %`).join(', '))}>
                        {places.places.map((entry) => entry.percent > 0 && <span key={entry.place} class={`is-${entry.place}`} style={{ flexGrow: entry.percent }} />)}
                    </div>
                    <div class="desk-away-legend">
                        {places.places.map((entry) => (
                            <span key={entry.place} class="desk-away-part">
                                <span class={`desk-away-dot is-${entry.place}`} aria-hidden="true" />
                                <span class="w-text">{placeWord(entry.place) ?? entry.place}</span>
                                <span class="w-cap">
                                    {entry.percent} % · {t.answersCount(entry.calls)}
                                </span>
                            </span>
                        ))}
                    </div>
                </>
            )}
            {money && (
                <div class="desk-away-money">
                    <span class="w-text">{t.spent(dollars(money.spentUsdMicro))}</span>
                    {money.savedUsdMicro !== null && (
                        <>
                            <span class="w-text">{t.saved(dollars(money.savedUsdMicro))}</span>
                            <span class="w-cap">{t.savedAgainst(money.compare.title, money.compare.model)}</span>
                        </>
                    )}
                    {money.unpriced > 0 && <span class="w-cap">{t.unpriced(money.unpriced)}</span>}
                </div>
            )}
            <div class="w-actions">
                <button type="button" class="w-btn" onClick={() => setAbout(true)}>
                    {t.howCounted}
                </button>
            </div>
            {about && (
                <Sheet title={t.howCounted} onClose={() => setAbout(false)}>
                    {t.howCountedText.map((line) => (
                        <p key={line} class="k-sub">
                            {line}
                        </p>
                    ))}
                    {onProject && <p class="k-sub">{t.howCountedProject}</p>}
                </Sheet>
            )}
        </div>
    );
}
