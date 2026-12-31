// «Чат» (docs/plans/own-agent/home-agent.md, этап 6; docs/plans/one-interface.md, stage 3; docs/plans/landing-chat-tasks.md,
// stages 3, 5 and 6): one general talk, a column of bubbles. The person's phrase is a dark bubble on the right, a mark
// at the end of its words says how it came in (a microphone and the room, a phone, Telegram); the character's answer is
// a bubble on the left with its mark at the foot, and the line under its words is where it was thought and when («☁
// 08:13»), the model only where it changed (the owner's choice of 16.12: marks, not words). A short
// card of the answer stands inside its bubble, a longer one under it at the bubble's width; the computer's timer under
// the answer that set it. A work is one card inside its line's bubble, whatever it does (chat/work.ts): its head the
// row, under it only what it has. A step that matters asks by a sheet (screens/ask-sheet.tsx). «⋯» at an answer, a card
// and a work opens their steps. At the bottom the pill «Напишите или скажите…» with a lime send; the microphone is the
// dock's. A project has the same talk (screens/projects.tsx).

import { Fragment, type ComponentChildren } from 'preact';
import { createPortal } from 'preact/compat';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import {
    ChatCardView,
    ChatDraft,
    ChatFieldNeed,
    ChatFileView,
    ChatLineView,
    ChatOfferItem,
    ChatResultCard,
    ClientCardView,
    DraftView,
    RequestView,
    ResultView,
    ShownCardView,
    TaskStep,
    TaskTalkView,
    ThreadView,
    api,
    can,
    fetchFolderPreview,
    fetchHeldPreview,
    problemOf,
    sessionStore,
    type AboutView,
    type TalkAt,
} from '../api';
import { Answers, useCardTap } from '../cards/answers';
import { FreshLines, Words, useFresh } from '../chat/markdown-view';
import { shownHere } from '../chat/private';
import { reducedMotion } from '../chat/reveal';
import { SettingsFields } from '../ui/settings-fields';
import { answerOf, answerable, answersOf, type CardButton } from '../cards/answers-model';
import { CardView, drawable, type CardData } from '../cards/card';
import { panelMedia } from '../cards/media';
import { CardMediaContext, CardParts } from '../cards/parts';
import { ResultLine, TimerLine, fitsInline } from '../cards/line-card';
import { foundInChat, useSought } from '../chat/focus';
import { answeredAfter, columnOf, metaOf, namedAnswers, newestWaitingQuestion, requestOf, saidOf, standsAbove, stepLinesOf, type AnswerGroup, type MetaView, type SaidMark, type StepLine } from '../chat/lines';
import { whoOf } from '../chat/who';
import { useMarkFile, useOpenResult, useOpenTask, type OpenResult } from '../chat/open';
import { intoKeyField, noteTalkChange, noteWorksShown, offerKeyField, onPhone, placeKey, taskLooked, useNarrow, useTalkAt, useTalkVersion } from '../chat/state';
import { chipsOf, countOf, endsToRead, foldAt, linesAbout, onlyAFile, rowsOf, runsAbout, saidByAgent, type TaskItem, withSteps } from '../chat/task';
import { workLookOf, workPlacesOf, type WorkBody, type WorkCardView, type WorkLook, type WorkPlace, type WorkSaid } from '../chat/work';
import { Pending, sendLine, stopAnswer, usePending } from '../chat/send';
import { addDropped, addFiles, answerChip, chipsReady, onDropped, pickFiles, readyToPick, removeChip, takeChips, useChips, waiting, type Chip as FileChipView } from '../chat/attach';
import { FileThumb } from '../kit/file-thumb';
import { locale, tr } from '../i18n';
import { Aside, Line, LineInput } from '../kit/frame';
import { KAgent, KCheck, KChevron, KChevronDown, KClock, KClose, KCloud, KCode, KComputer, KCopy, KDots, KDown, KDownload, KEdit, KExternal, KHistory, KHome, KList, KMic, KPause, KPhone, KPin, KPlus, KSave, KSend, KSpeaker, KSpot, KStop, KTasks, KWarn, type KIcon, type KIconProps } from '../kit/icons';
import { Button, CardActions, CardHead, Card, Chip, IconButton, Note, Stage } from '../kit/parts';
import { usePoll } from '../poll';
import { recordingSupport } from '../recorder';
import { OwnFiles } from '../results/own-file';
import { AboutChip, ResultChips } from '../results/parts';
import { saveResult } from '../results/save';
import { ShownThings, standsLarge, Unshown } from '../results/shown';
import { GoingMarks, SaidMarks } from '../marks/said';
import { usePanel } from '../shell/context';
import { useDevMode } from '../shell/dev';
import { deskKeyOf, type DeskKey } from '../shell/desk-repair';
import { onActs, useInSight } from '../shell/looked';
import { registeredPlugins } from '../shell/registry';
import { tookFor } from '../shell/spans';
import { deskActions } from '../shell/widgets';
import { dayTitle } from '../time';
import { assistant } from '../words';
import { copyText } from '../ui/copy';
import { Overlay, Sheet, useDialogFocus } from '../ui/sheet';
import { micOn, onMic, toggleListening } from '../voice/mic';
import { useTalk } from '../voice/phrase';
import { useMicHold } from '../voice/phrases';
import { CallEnd, CallMute, CallStage, useCallInLine } from './call-panel';
import { DictationCard, LineVoiceButtons } from './line-voice';
import { useCall } from '../voice/call';
import { type FieldDictationState, cancelFieldDictation, finishFieldDictation, startFieldDictation } from '../voice/field-dictation';
import { AskSheet } from './ask-sheet';
import { Example, faceWord } from './draft-tile';
import { CharacterMark } from '../face/mark';
import { McpView, McpViewGone } from '../mcp-view/view';
import { PinnedNote, pinToDesk } from './pinned-card';
import { RunPathCard } from './run-path';
import { LiveLine } from './live-line';
import { WaitingMarks, type LineMarks } from './marks';
import { TaskInChat } from './task-row';
import { seconds } from './trip';
import { StepsWindow } from './work-course';
import '../kit/areas/chat.css';
import '../kit/areas/tasks.css';
import '../kit/areas/results.css';
import '../kit/areas/marks.css';
// What is left of the old chat stylesheet styles other files (the former shell's places, «Сейчас»): see its header.
import '../ui/chat.css';

/** Пока дело идёт, разговор перечитывается: строка шага меняется. */
const GOING_MS = 4_000;

// ─── Общий чат ───────────────────────────────────────────────

/** Чаты человека: общий и проекты (`GET /api/v1/talk/threads`), по переменам чата. */
export function useThreads(): { main: ThreadView | null; projects: ThreadView[] | null; problem: string | null; reread: () => void } {
    const version = useTalkVersion();
    const [main, setMain] = useState<ThreadView | null>(null);
    const [projects, setProjects] = useState<ThreadView[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const reread = usePoll({
        version,
        settle: 600,
        read: (signal) =>
            api
                .talkThreads(signal)
                .then((threads) => {
                    if (signal.aborted) return;
                    setMain(threads.main);
                    setProjects(threads.projects);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    return { main, projects, problem, reread };
}

export function Problem({ text, onRetry }: { text: string; onRetry: () => void }) {
    return (
        <div class="k-chat-quiet" role="alert">
            <p class="k-text">{tr.chat.unavailable}</p>
            <p class="k-sub">{text}</p>
            <Button onClick={onRetry}>{tr.chat.retry}</Button>
        </div>
    );
}

// ─── Разговор ────────────────────────────────────────────────

/** Что открыто в примерке справа: черновик и его дело. */
export interface Fitting {
    draft: ChatDraft;
    work: string;
    title: string;
}

/** Where the talk is: its thread, the project whose talk it is (none for the general chat), the task it is of, the try-on. */
interface Where {
    thread: string;
    project?: string;
    /** The talk of this task alone (docs/plans/task-threads.md, section 1). */
    task?: string;
    onFit?: (fitting: Fitting) => void;
    /** Where each work's row stands on this page, and its card as it is now (chat/work.ts, D2). */
    works?: Map<string, WorkPlace>;
    /** The answers whose meta names who thought them: where that changed (chat/lines.ts, `namedAnswers`). */
    named?: Set<ChatLineView['id']>;
    /** The tasks whose row stands on this page (chat/task.ts, `rowsOf`): their other lines have none. */
    rows?: Set<string>;
    /** The result this talk is about: its own name is not said here, nor what else the run that made it has made. */
    about?: string;
    /** The runs begun by words about that result: all they made is of this talk. */
    begun?: Set<string>;
    /** The sheet pinned over the field stands there alone. */
    pinned?: ChatLineView | null;
    /** Opens a result from this talk: «Назад» leads here. */
    openResult: OpenResult;
}

/** Where words said from this talk go. */
const placeOf = (where: Where): TalkAt => ({ thread: where.project, task: where.task });

/** The general chat's name for the gateway, where its own id is not known. */
const GENERAL = 'main';

/** A page of a talk: a chat's, or a task's with the steps done between its lines. */
interface TalkPage {
    lines: ChatLineView[];
    steps: TaskStep[];
    more: boolean;
    kept: boolean;
    project?: string;
    /** A task's: the question it waits with, and the thing its last run makes. */
    talk?: TaskTalkView;
}

const readPage = (thread: string, task: string | undefined, about?: string, before?: number, signal?: AbortSignal): Promise<TalkPage> =>
    task
        ? api.taskTalk(task, before, signal).then((talk) => ({ lines: talk.lines.map(saidByAgent), steps: talk.steps, more: talk.more, kept: talk.kept, project: thread === GENERAL ? undefined : thread, talk }))
        : api.talkLines(thread, before, signal, about).then((page) => ({ lines: page.lines, steps: [], more: page.more, kept: page.kept, project: page.thread.kind === 'project' ? thread : undefined }));

/** When the last thing an item of the column draws was: the next day's chip compares with it. */
const lastOf = (item: TaskItem): number => {
    if (item.kind === 'steps') return item.steps[item.steps.length - 1].at;
    if (item.kind === 'line') return item.line.at;
    return Math.max(...[item.line, item.inline, item.correction, item.sheet, ...item.under].flatMap((line) => (line ? [line.at] : [])));
};

/**
 * Разговор одного чата: страница строк и набранное, что шлюз ещё не записал. Новые строки — внизу, и разговор едет к
 * ним, если читали низ; «Показать раньше» берёт страницу старше. A project's talk is the same column as the chat's.
 * On a narrow window the newest question's sheet that waits is pinned above the line (a file's sheet stays in the
 * talk), and the talk scrolls under it.
 *
 * With `task` it is that task's own talk (docs/plans/task-threads.md, section 10): `top` stands over the lines and
 * scrolls with them, with the task's question where it puts it; the steps stand between the lines by time; the
 * beginning of a long talk is folded; and it opens at its top, not at its end. `title`: what «Назад» of a result
 * opened from here says. With `about` it is what that talk says about one result, and it opens at its end.
 */
export function Conversation({
    thread,
    task,
    about,
    title,
    top,
    empty,
    onFit,
}: {
    thread: string;
    task?: string;
    about?: string;
    title?: string;
    top?: (question: ComponentChildren) => ComponentChildren;
    empty?: ComponentChildren;
    onFit?: (fitting: Fitting) => void;
}) {
    const t = tr.chat;
    const version = useTalkVersion();
    const narrow = useNarrow();
    const openResult = useOpenResult(title ?? tr.one.generalChat);
    // A task's own page is read from its head: what it asks, what it made, then what was said.
    const headed = !!task && !about;
    const [page, setPage] = useState<TalkPage | null>(null);
    const [older, setOlder] = useState<Pick<TalkPage, 'lines' | 'steps'>>({ lines: [], steps: [] });
    const [more, setMore] = useState(false);
    const [unfolded, setUnfolded] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const scroller = useRef<HTMLDivElement>(null);
    const atBottom = useRef(true);
    // Away from the end: a round «↓» takes the talk there, with a dot when something came meanwhile.
    const [away, setAway] = useState(false);
    const [news, setNews] = useState(false);
    // The newest line the chat opened with: lines after it came while it is open, and only they are typed.
    const openedWith = useRef<number | null>(null);
    // The talk is drawn: opening lands at the end at once, later lines glide there.
    const landed = useRef(false);
    const goes = (card?: ClientCardView) => card?.state === 'going' || card?.state === 'queued';
    const going = !!page && (goes(page.talk?.card) || page.lines.some((line) => line.card?.kind === 'work' && !line.card.folded && goes(line.card.card)));
    useEffect(() => {
        setPage(null);
        setOlder({ lines: [], steps: [] });
        setMore(false);
        setUnfolded(false);
        atBottom.current = true;
        openedWith.current = null;
        landed.current = false;
        setAway(false);
        setNews(false);
    }, [thread, task, about]);
    const reread = usePoll({
        version,
        deps: [thread, task, about],
        every: going ? GOING_MS : 0,
        settle: 400,
        read: (signal) =>
            readPage(thread, task, about, undefined, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    if (openedWith.current === null) openedWith.current = Math.max(0, ...next.lines.map((line) => line.id));
                    setPage(next);
                    setMore((known) => (older.lines.length > 0 ? known : next.more));
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    const waiting = usePending({ thread: page?.project, task });
    const pending = about ? waiting.filter((item) => item.about?.result === about || item.marks?.some(({ draft }) => draft.result === about)) : waiting;
    const read = [...older.lines.filter((line) => !page?.lines.some((known) => known.id === line.id)), ...(page?.lines ?? [])];
    // Of a talk with no task the hub has given only what is about it.
    const lines = about && task ? linesAbout(read, about) : read;
    // Набранное уходит, когда шлюз записал ту же фразу.
    // A phrase sent again by «Ответить быстро» has its line already: it goes when the answer is written.
    const lineOf = (item: Pending) =>
        lines.find((line) =>
            item.again
                ? line.who !== 'person' && line.at >= item.at
                : line.who === 'person' && (item.marks ? !!line.marks && (line.general ?? '') === item.text : line.text === item.text) && line.at >= item.at - 60_000,
        );
    const shown = pending.filter((item) => !lineOf(item));
    // A phrase whose answer is longer in the making stays above those sent after it, also when they are forgotten here:
    // `above` their line, one the hub wrote `since` the phrase was sent (the same words may stand higher up already).
    const places = useRef(new Map<number, { since: number; above?: number }>());
    for (const item of page ? shown : []) {
        const place = places.current.get(item.key) ?? { since: Math.max(0, ...lines.map((line) => line.id)) };
        places.current.set(item.key, place);
        const written = (later: Pending) => {
            const line = later.again ? undefined : lineOf(later);
            return line && line.id > place.since ? line.id : undefined;
        };
        if (!item.again) place.above ??= standsAbove(item, pending, written);
    }
    const loadOlder = () => {
        const first = read[0];
        if (!first) return;
        readPage(thread, task, about, first.id)
            .then((earlier) => {
                setOlder((known) => ({ lines: [...earlier.lines, ...known.lines], steps: [...earlier.steps, ...known.steps] }));
                setMore(earlier.more);
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    // The works whose card stands here with its answers: the strip does not ask over them (finding 24 of 11.12).
    const me = useRef({});
    const cards = lines.flatMap((line) => (line.card?.kind === 'work' && !line.card.folded ? [line.card.work] : [])).join();
    // A task's own page asks at its head.
    const asked = page?.talk ? [page.talk.card.from.id, ...(page.talk.sheet?.card?.kind === 'sheet' ? [page.talk.sheet.card.work] : [])] : [];
    const own = [...(cards ? cards.split(',') : []), ...asked].join();
    useEffect(() => noteWorksShown(me.current, own ? own.split(',') : []), [own]);
    useEffect(() => () => noteWorksShown(me.current, null), []);
    // The end of a task in words alone is looked at where it stands: it is in sight while the person scrolls, presses or
    // writes on here (docs/plans/task-threads.md, section 11).
    const ends = useRef(new Map<number, string>());
    ends.current = task || about ? new Map() : endsToRead(lines);
    const told = useRef(new Set<number>());
    const sight = useInSight(() => {
        const box = scroller.current;
        if (!box || ends.current.size === 0) return [];
        // The talk goes on under the bar and under the line (chat.css): what is only there is not in sight.
        const under = getComputedStyle(box);
        const seen = box.getBoundingClientRect();
        const top = seen.top + parseFloat(under.paddingTop);
        const bottom = seen.bottom - parseFloat(under.paddingBottom);
        return [...ends.current.keys()].filter((line) => {
            const at = box.querySelector(`[data-line="${line}"]`)?.getBoundingClientRect();
            return !!at && at.bottom > top && at.top < bottom;
        });
    });
    const lookAtEnds = () => {
        for (const line of sight.seen()) {
            const ended = ends.current.get(line);
            if (!ended || told.current.has(line)) continue;
            told.current.add(line);
            void taskLooked(ended).then((heard) => !heard && told.current.delete(line));
        }
    };
    useEffect(sight.rest, [[...ends.current.keys()].join()]);
    useEffect(() => (scroller.current ? onActs(scroller.current, lookAtEnds) : undefined), [page !== null]);
    // To the end (stick to bottom, as chat apps do): a glide, or a jump on opening and when less motion is asked.
    const toEnd = (glide: boolean) => {
        const box = scroller.current;
        if (!box) return;
        atBottom.current = true;
        setAway(false);
        setNews(false);
        box.scrollTo({ top: box.scrollHeight, behavior: glide && !reducedMotion() ? 'smooth' : 'auto' });
        // A glide that did not get there (a background tab, an answer that grew meanwhile) ends with a jump.
        if (glide)
            window.setTimeout(() => {
                if (atBottom.current && box.scrollHeight - box.scrollTop - box.clientHeight > 2) box.scrollTop = box.scrollHeight;
            }, 600);
    };
    const offEnd = (box: HTMLDivElement) => box.scrollHeight - box.scrollTop - box.clientHeight >= 80;
    // К низу — когда читали низ, и всегда после своей фразы. Read higher up: nothing pulls the talk, the «↓» gets a dot.
    // A task opens at its head, and nothing pulls it down until the person goes there.
    const count = lines.length + shown.length;
    const counted = useRef(0);
    useLayoutEffect(() => {
        const box = scroller.current;
        if (!box || !page) return;
        const grew = count > counted.current;
        counted.current = count;
        if (!landed.current) {
            landed.current = true;
            if (!headed) return toEnd(false);
            atBottom.current = false;
            setAway(offEnd(box));
        } else if (atBottom.current) toEnd(grew);
        else if (grew) setNews(true);
    }, [count, page !== null]);
    const sent = useRef(pending.length);
    useEffect(() => {
        if (pending.length > sent.current) {
            lookAtEnds();
            toEnd(true);
        }
        sent.current = pending.length;
    }, [pending.length]);
    // Карточка растёт и после прихода строк (живой виджет догружается): разговор, который читали внизу, остаётся у низа.
    const content = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const box = scroller.current;
        const inner = content.current;
        if (!box || !inner || typeof ResizeObserver === 'undefined') return;
        const keep = new ResizeObserver(() => {
            if (atBottom.current) box.scrollTop = box.scrollHeight;
            else if (headed) setAway(offEnd(box));
        });
        keep.observe(inner);
        return () => keep.disconnect();
    }, [page !== null]);
    // У низа — пока человек сам не поднялся: своя прокрутка к низу сюда тоже приходит, иногда уже после того, как
    // карточка выросла, — она не считается уходом вверх.
    const lastTop = useRef(0);
    const onScroll = () => {
        const box = scroller.current;
        if (!box) return;
        if (!offEnd(box)) atBottom.current = true;
        else if (box.scrollTop < lastTop.current) atBottom.current = false;
        lastTop.current = box.scrollTop;
        setAway(!atBottom.current);
        if (atBottom.current) setNews(false);
        sight.rest();
    };
    // The top bar's chip asked for a work's row or its sheet (§9): the talk goes to it once it is drawn.
    const sought = useSought();
    const pinned = narrow && !task ? newestWaitingQuestion(lines) : null;
    useEffect(() => {
        const box = scroller.current;
        if (!sought || !box) return;
        if (sought.sheet && pinned?.card?.kind === 'sheet' && pinned.card.work === sought.work) return foundInChat();
        const named = `[data-work="${CSS.escape(sought.work)}"]`;
        const node = (sought.sheet && box.querySelector(`${named}[data-sheet]`)) || box.querySelector(named);
        if (!node) return;
        // A jump, not a glide: a smooth scroll that starts at the bottom is taken for reading the bottom, and the next
        // card that grows would pull the talk back down.
        atBottom.current = false;
        setAway(true);
        node.scrollIntoView({ block: 'center' });
        foundInChat();
    });
    const quiet = page ? null : problem ? <Problem text={problem} onRetry={reread} /> : <p class="k-chat-quiet k-sub">{t.loading}</p>;
    if (quiet && !task) return quiet;
    const where: Where = { thread, project: page?.project, task, onFit, works: workPlacesOf(lines), named: namedAnswers(lines), rows: task ? undefined : rowsOf(lines), about, begun: about ? runsAbout(lines, about) : undefined, pinned, openResult };
    const answered = new Set(lines.filter((line, at) => line.who === 'person' && answeredAfter(lines, at)).map((line) => line.id));
    const items = columnOf(lines, (card) => fitsInline(card.parts));
    // A run whose card tells its path says its steps there (docs/plans/screen-path.md).
    const withPath = new Set(lines.flatMap((line) => (line.card?.kind === 'run' && line.card.path ? [line.card.work] : [])));
    const laid: TaskItem[] = headed ? withSteps(items, [...older.steps, ...(page?.steps ?? [])].filter((step) => !withPath.has(step.work))) : items;
    const foldable = headed ? foldAt(laid) : 0;
    const cut = unfolded ? 0 : foldable;
    const opened = openedWith.current;
    const fresh = (id: number) => opened !== null && id > opened;
    const seen = laid.slice(cut);
    const standing = new Set(seen.flatMap((item) => (item.kind === 'steps' ? [] : [item.line.id])));
    const placeOf = (item: Pending) => {
        const line = places.current.get(item.key)?.above;
        return line !== undefined && standing.has(line) ? line : undefined;
    };
    const drawn = (item: Pending) => <PendingLines key={`p${item.key}`} item={item} here={!!about} />;
    // One list: a phrase that gets its place above a line moves there as it is, and its words do not begin anew.
    const rows = seen.flatMap((item, at) => {
        const line = item.kind === 'steps' ? null : item.line;
        const when = line?.at ?? (item as { at: number }).at;
        const before = at > 0 ? lastOf(laid[cut + at - 1]) : null;
        const newDay = dayOf(when) !== (before ? dayOf(before) : null) && line?.card?.kind !== 'day';
        return [
            ...shown.filter((one) => line && placeOf(one) === line.id).map(drawn),
            <Fragment key={line?.id ?? `s${when}`}>
                {newDay && <DayMark at={when} />}
                {item.kind === 'steps' ? <Steps steps={item.steps} /> : item.kind === 'answer' ? <Answer group={item} where={where} /> : <Said line={item.line} where={where} answered={answered.has(item.line.id)} />}
            </Fragment>,
        ];
    });
    const column = page && (
        <div class="k-chat-lines is-bubbles" role="log" aria-live="polite" ref={headed ? undefined : content}>
            {more && !cut && (
                <div class="k-chat-older">
                    <Button size="sm" onClick={loadOlder}>
                        {t.older}
                    </Button>
                </div>
            )}
            {!page.kept && <Note>{t.notKept}</Note>}
            {lines.length === 0 && shown.length === 0 && (empty ?? <EmptyChat />)}
            {foldable > 0 && <Fold open={unfolded} held={more ? null : countOf(laid.slice(0, foldable))} onFold={() => setUnfolded(!unfolded)} />}
            {[...rows, about && page.talk && <TaskAsk key="ask" talk={page.talk} where={where} />, ...shown.filter((item) => placeOf(item) === undefined).map(drawn)]}
        </div>
    );
    return (
        <FreshLines.Provider value={fresh}>
            <div class={`k-chat-scroll${headed ? ' k-tk-in' : ''}`} ref={scroller} onScroll={onScroll}>
                {headed ? (
                    <div class="k-tk-col" ref={content}>
                        {top?.(page?.talk && <TaskAsk talk={page.talk} where={where} />)}
                        {quiet}
                        {column}
                    </div>
                ) : (
                    column
                )}
                {away && (
                    <div class="k-chat-down-at">
                        <button type="button" class="k-chat-down" aria-label={news ? t.toEndNew : t.toEnd} title={news ? t.toEndNew : t.toEnd} onClick={() => toEnd(true)}>
                            <KDown size={18} />
                            {news && <i class="k-chat-down-dot" aria-hidden="true" />}
                        </button>
                    </div>
                )}
            </div>
            {pinned?.card?.kind === 'sheet' && (
                <div class="k-chat-pinned" data-work={pinned.card.work} data-sheet="">
                    <AskSheet card={pinned.card} task={pinned.task} pinned />
                </div>
            )}
        </FreshLines.Provider>
    );
}

/** The beginning of a task's long talk in one line: what is in it, or that there is more. */
function Fold({ open, held, onFold }: { open: boolean; held: { said: number; steps: number } | null; onFold: () => void }) {
    const t = tr.tasks;
    return (
        <button type="button" class="k-tk-fold" aria-expanded={open} onClick={onFold}>
            {open ? <KChevronDown size={15} /> : <KChevron size={15} />}
            {open ? t.foldStart : held ? t.earlier(held.steps, held.said) : tr.chat.older}
        </button>
    );
}

/** Steps a task did between two lines of its talk, and how long each took: several ticked off at once say nothing of it. */
function Steps({ steps }: { steps: TaskStep[] }) {
    return (
        <div class="k-tk-steps">
            {steps.map((step) => (
                <p key={`${step.work}/${step.at}/${step.text}`}>
                    <KCheck size={14} />
                    <span>{step.text}</span>
                    {step.took >= 1000 && <em>{tookFor(step.took)}</em>}
                </p>
            ))}
        </div>
    );
}

/**
 * What a task waits for, over everything else on its page: the agent's sheet, a question with the hub's answers, a key
 * the Workshop's thing needs. A task that waits for nothing has none: a thing not on the desk is put there from the shelf.
 */
function TaskAsk({ talk, where }: { talk: TaskTalkView; where: Where }) {
    const sheet = talk.sheet?.card?.kind === 'sheet' ? talk.sheet.card : null;
    if (sheet)
        return (
            <div class="k-tk-ask" data-work={sheet.work} data-sheet="">
                <AskSheet card={sheet} task={talk.sheet?.task ?? talk.card.task} />
            </div>
        );
    const card: WorkCardView = { kind: 'work', work: talk.card.from.id, title: talk.card.title, then: 'working', folded: false, card: talk.card, draft: talk.draft, placed: talk.placed };
    const found = workLookOf(card, '', drawable).body;
    if (!found) return null;
    // Its words stand in the talk below, and its things on the shelf: here is only what can be answered.
    const shown = talk.card.shown;
    const body: WorkBody = { ...found, texts: [], puts: null, shown: found.shown && !!shown && !shown.replied && answerable(answersOf(shown.parts)) };
    if (!body.question && !body.shown && body.fields === 0) return null;
    return (
        <div class="k-tk-ask" data-work={card.work}>
            <section class="k-ask">
                {hasInside(card, body) && <WorkHolds card={card} body={body} place="inside" where={where} />}
                {standsUnder(card, body) && <WorkHolds card={card} body={body} place="under" where={where} />}
            </section>
        </div>
    );
}

/** Пустой общий чат: что можно сказать. A phrase goes into the line with one press: pills under the greeting. */
function EmptyChat() {
    const t = tr.chat;
    const demos = tr.onbTry.demos;
    const phrases = [demos.widget.phrase, demos.search.phrase, demos.memory.phrase];
    return (
        <div class="k-chat-empty">
            <p class="k-text">{t.empty}</p>
            <p class="k-sub">{t.emptyTry}</p>
            <div class="k-chat-starters">
                {phrases.map((phrase) => (
                    <button key={phrase} type="button" class="k-chat-starter" onClick={() => talkBoxes.get('')?.fill(phrase)}>
                        {phrase}
                    </button>
                ))}
            </div>
        </div>
    );
}

const dayOf = (at: number): string => new Date(at).toDateString();

/** «Сегодня», «Вчера», «17 ноября»: a chip in the middle. */
function DayMark({ at }: { at: number }) {
    return <div class="k-chat-day">{dayTitle(at)}</div>;
}

const timeOf = (at: number): string => new Date(at).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

/** Telegram's paper plane, drawn as the kit's icons (24 × 24, stroke 1.75). */
function KPlane({ size = 18, class: cls }: KIconProps) {
    return (
        <svg aria-hidden="true" class={cls} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            <path d="M21 3L10.5 13.5M21 3l-6.5 18-4-7.5L3 9.5 21 3z" />
        </svg>
    );
}

// ─── Bubbles ─────────────────────────────────────────────────

/** The head of a person's bubble: who said it, when it was not you. How it came in is a mark at the end of the words. */
function SaidHead({ by }: { by?: string }) {
    if (!by) return null;
    return <span class="k-chat-said">{by}</span>;
}

/**
 * Where a phrase came from, as a small picture at the end of its words (the owner, 28.12): the speaker, the computer or
 * its microphone, the phone, Telegram's plane. Its words come on hover, and on a phone or a press they open beside it.
 */
function SaidTag({ said }: { said: SaidMark }) {
    const t = tr.chat;
    const [open, setOpen] = useState(false);
    const Icon = said.device === 'speaker' ? KSpeaker : said.device === 'phone' ? KPhone : said.device === 'telegram' ? KPlane : said.aloud ? KMic : KComputer;
    const words = saidWords(said);
    return (
        <button type="button" class="k-chat-said-tag" title={words} aria-label={words} onClick={() => setOpen(!open)}>
            <Icon size={13} />
            {open && <span aria-hidden="true">{words}</span>}
        </button>
    );

    function saidWords({ device, aloud, place }: SaidMark): string {
        if (device === 'speaker') return place && place !== t.speaker ? t.saidSpeakerAt(place) : t.saidSpeaker;
        if (device === 'telegram') return t.saidTelegram;
        if (device === 'phone') return aloud ? t.saidPhone : t.typedPhone;
        return aloud ? t.saidComputer : t.typedComputer;
    }
}

/**
 * What became of words said into a work (docs/plans/continuous-talk-b9.md, step 5), as a mark at the end of the words:
 * a tick when it took them, a list when they became a step of its plan, the tick in green when done. The words are for
 * a hover and a screen reader only, as the said mark's.
 */
function WentTag({ went }: { went: NonNullable<ChatLineView['went']> }) {
    const t = tr.chat;
    const words = went === 'done' ? t.wentDone : went === 'placed' ? t.wentPlaced : t.wentAccepted;
    return (
        <span class={`k-chat-went is-${went}`} title={words}>
            {went === 'placed' ? <KList size={12} /> : <KCheck size={12} />}
            <span class="k-hide">{words}</span>
        </span>
    );
}

/**
 * The person's phrase: a dark bubble on the right, how it came in at its head, what it is about over the words, the
 * message's files under it, its time only when no answer followed. `more`: its «⋯» at the bubble's side; where there is
 * no pointer a tap on the bubble opens the same items, and the button stays for a screen reader.
 */
function Person({
    text,
    said,
    by,
    pending,
    files,
    time,
    went,
    about,
    marks,
    more,
}: {
    text: string;
    said: SaidMark | null;
    by?: string;
    pending?: boolean;
    files?: ComponentChildren;
    time?: string;
    went?: ChatLineView['went'];
    about?: ComponentChildren;
    /** The marks that went with it (marks/said.tsx). */
    marks?: ComponentChildren;
    more?: MoreView;
}) {
    const press = (event: MouseEvent) => {
        if (!more?.open || !noHover() || (event.target as HTMLElement).closest('button, a') || window.getSelection()?.toString()) return;
        more.open((event.currentTarget as HTMLElement).getBoundingClientRect());
    };
    return (
        <div class={`k-chat-msg is-person${pending ? ' is-pending' : ''}`}>
            {more?.button}
            <div class="k-chat-msg-body is-end">
                {(text || said || by || about || marks) && (
                    <div class="k-chat-bub" onClick={press}>
                        <SaidHead by={by} />
                        {about}
                        {text && marks && <p class="k-chat-words">{text}</p>}
                        {marks}
                        {(marks ? said || went : text || said) && (
                            <p class="k-chat-words">
                                {!marks && text}
                                {said && <SaidTag said={said} />}
                                {went && <WentTag went={went} />}
                            </p>
                        )}
                    </div>
                )}
                {files && <div class="k-chat-sent-files">{files}</div>}
                {time && <span class="k-chat-stamp">{time}</span>}
            </div>
            {more?.menu}
        </div>
    );
}

/**
 * The character's side: its mark at the foot, then the body, a bubble and what stands under it. `wide` gives the body
 * the bubble's widest, so a card under it takes that width; `full` the column's (a server's window).
 */
function CharMsg({ live, wide, full, line, work, sheet, fresh, children }: { live?: boolean; wide?: boolean; full?: boolean; line?: number; work?: string; sheet?: boolean; fresh?: boolean; children: ComponentChildren }) {
    // `fresh`: it came while the chat is open; its cards and pictures fade in (kit/areas/chat.css).
    return (
        <div class={`k-chat-msg is-char${full ? ' is-full' : ''}${fresh ? ' is-fresh' : ''}`} data-line={line} data-work={work} data-sheet={sheet ? '' : undefined}>
            <CharacterMark size={26} live={live} />
            <div class={`k-chat-msg-body${wide ? ' is-wide' : ''}`}>{children}</div>
        </div>
    );
}

/** A line's words, typed out when the line came while the chat is open. */
function FreshWords({ id, text }: { id: number; text: string }) {
    return <Words text={text} reveal={useFresh(id) ? 'new' : undefined} />;
}

/** A bubble of the character; a tone gives its ring: quiet, a failure. `wide`: it takes the body's widest (a work's card). */
function Bubble({ tone, wide, children }: { tone?: 'quiet' | 'error'; wide?: boolean; children: ComponentChildren }) {
    return <div class={`k-chat-bub${tone ? ` is-${tone}` : ''}${wide ? ' is-wide' : ''}`}>{children}</div>;
}

/** The mark of where an answer was thought: a house at home, a cloud out of it, the agent's face for an agent. */
const PLACE_MARK: Record<NonNullable<MetaView['dot']>, KIcon> = { own: KHome, out: KCloud, agent: KAgent };

/**
 * The line under an answer: the mark of where it was thought and its time, «☁ 08:13», and the message's one «⋯» at its
 * end. Who thought it is named only where that changed (`named`); the whole sentence is the hover's and a screen
 * reader's (the owner's choice of 16.12). A press on it opens the same items as «⋯» (on a phone, at the bottom of the
 * screen; docs/plans/chat-look.md, D3).
 */
function Meta({ line, at, named, onPress, more }: { line: ChatLineView; at: number; named?: boolean; onPress?: (at: DOMRect) => void; more?: ComponentChildren }) {
    const view = metaOf(line.thought);
    const who = whoOf(view);
    const words = [named ? who : '', timeOf(at)].filter(Boolean).join(' · ');
    const said = tr.chat.thoughtSaid(who, view.where ? tr.chat.thoughtWhere(view.where) : '', timeOf(at));
    const Mark = view.dot ? PLACE_MARK[view.dot] : null;
    const inner = (
        <>
            {Mark && <Mark size={13} class={`k-chat-where is-${view.dot}`} />}
            <span>{words}</span>
        </>
    );
    return (
        <div class="k-chat-meta">
            {onPress ? (
                <button
                    type="button"
                    class="k-chat-meta-words is-press"
                    aria-label={said}
                    title={said}
                    aria-haspopup="menu"
                    onClick={(event) => onPress(((event.currentTarget as HTMLElement).parentElement ?? (event.currentTarget as HTMLElement)).getBoundingClientRect())}
                >
                    {inner}
                </button>
            ) : (
                <span class="k-chat-meta-words" aria-label={said} title={said} role="note">
                    {inner}
                </span>
            )}
            {more}
        </div>
    );
}

// ─── «⋯» ─────────────────────────────────────────────────────

/** One item of «⋯»: its icon, words, a grey line under them, a mark of who it is for. */
interface MoreItem {
    icon: KIcon;
    title: string;
    sub?: string;
    only?: string;
    danger?: boolean;
    /** A thin line before it. */
    apart?: boolean;
    run: () => void;
}

/** The screen has no hover (a phone, a tablet): «⋯» opens at the bottom of the screen. */
const noHover = (): boolean => typeof matchMedia === 'function' && !matchMedia('(hover: hover)').matches;

/** Where «⋯» is open: at its button, or at the bottom of the screen (`null`). */
type MoreOpen = { at: DOMRect | null } | null;

function MoreButton({ label, open, onOpen }: { label: string; open: boolean; onOpen: (at: DOMRect) => void }) {
    return (
        <button
            type="button"
            class="k-chat-more"
            aria-label={label}
            aria-haspopup="menu"
            aria-expanded={open}
            onClick={(event) => onOpen((event.currentTarget as HTMLElement).getBoundingClientRect())}
        >
            <KDots size={16} />
        </button>
    );
}

const MENU_WIDTH = 300;

/** The items of «⋯»: by its button on a computer, a sheet at the bottom of a phone's screen. */
function MoreMenu({ label, items, at, onClose }: { label: string; items: MoreItem[]; at: DOMRect | null; onClose: () => void }) {
    const box = useRef<HTMLDivElement>(null);
    const bottom = !at || noHover();
    useEffect(() => {
        box.current?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus();
        if (bottom) return;
        const key = (event: KeyboardEvent) => {
            if (event.key === 'Escape') {
                event.preventDefault();
                onClose();
                return;
            }
            if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
            const all = [...(box.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
            const now = all.indexOf(document.activeElement as HTMLButtonElement);
            const next = all[(now + (event.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length];
            event.preventDefault();
            next?.focus();
        };
        window.addEventListener('keydown', key);
        return () => window.removeEventListener('keydown', key);
    }, [bottom]);
    const list = items.map((item, at) => (
        <Fragment key={at}>
            {item.apart && <div class="k-menu-line" role="separator" />}
            <button
                type="button"
                role="menuitem"
                class={`k-chat-menu-item${item.danger ? ' is-danger' : ''}`}
                onClick={() => {
                    onClose();
                    item.run();
                }}
            >
                <item.icon size={16} />
                <span class="k-chat-menu-words">
                    <span>{item.title}</span>
                    {item.sub && <span class="k-chat-menu-sub">{item.sub}</span>}
                </span>
                {item.only && <span class="k-chat-menu-only">{item.only}</span>}
            </button>
        </Fragment>
    ));
    if (bottom) return <MoreSheet label={label} onClose={onClose} box={box}>{list}</MoreSheet>;
    const left = Math.max(8, Math.min(at.right - MENU_WIDTH, window.innerWidth - MENU_WIDTH - 8));
    // Below its button when there is room, else above it.
    const room = window.innerHeight - at.bottom;
    const place = room > 64 + items.length * 56 ? { top: `${at.bottom + 6}px` } : { bottom: `${window.innerHeight - at.top + 6}px` };
    return createPortal(
        <>
            <div class="k-chat-menu-catch" onClick={onClose} />
            <div ref={box} class="k-chat-menu" role="menu" aria-label={label} style={{ left: `${left}px`, ...place }}>
                {list}
            </div>
        </>,
        document.body,
    );
}

/** «⋯» on a phone: the same items in a sheet at the bottom of the screen, a grabber over them. */
function MoreSheet({ label, onClose, box, children }: { label: string; onClose: () => void; box: preact.RefObject<HTMLDivElement>; children: ComponentChildren }) {
    useDialogFocus(box, onClose);
    return (
        <Overlay onDismiss={onClose} onClose={onClose} scrim="k-chat-menu-scrim">
            <div ref={box} class="k-chat-menu is-sheet" role="menu" aria-label={label}>
                <span class="k-chat-menu-grabber" aria-hidden="true" />
                {children}
            </div>
        </Overlay>
    );
}

/** A message's one «⋯»: its button, its open items, and the way to open them from elsewhere in the message. */
interface MoreView {
    open?: (at: DOMRect) => void;
    button: ComponentChildren;
    menu: ComponentChildren;
}

function useMore(label: string, items: MoreItem[]): MoreView {
    const [menu, setMenu] = useState<MoreOpen>(null);
    if (items.length === 0) return { button: null, menu: null };
    const open = (at: DOMRect) => setMenu({ at: noHover() ? null : at });
    return {
        open,
        button: <MoreButton label={label} open={!!menu} onOpen={open} />,
        menu: menu && <MoreMenu label={label} items={items} at={menu.at} onClose={() => setMenu(null)} />,
    };
}

/** What a message can become (docs/plans/task-threads.md, sections 1 and 5): a result that stays, a task, a copy. */
function keepItem(line: ChatLineView, where: Where, say: (words: string) => void, sub?: string): MoreItem {
    const t = tr.results;
    const kept = line.kept;
    if (kept) return { icon: KSave, title: t.kept, sub: sub ?? t.keptSub, run: () => where.openResult(kept) };
    const keep = () =>
        void api
            .keepResult(line.id)
            .then(() => {
                say(t.kept);
                noteTalkChange('talk.changed');
            })
            .catch((error) => say(problemOf(error)));
    return { icon: KSave, title: t.keep, sub: sub ?? t.keepSub, run: keep };
}

/** What is done with a thing the answer shows: kept in «Основное», saved. `named`: there are several. */
function shownItems(result: ResultView, named: boolean, say: (words: string) => void): MoreItem[] {
    const t = tr.results;
    const trouble = (error: unknown) => say(problemOf(error));
    const sub = named ? result.title : undefined;
    const items: MoreItem[] = [];
    const keep = () =>
        void api
            .keepShown(result.id)
            .then(() => {
                say(t.kept);
                noteTalkChange('talk.changed');
            })
            .catch(trouble);
    const save = () => void saveResult(result).then((said) => said && say(said)).catch(trouble);
    if (result.shown) items.push({ icon: KSave, title: t.keep, sub: sub ?? t.keepShownSub, run: keep });
    if (result.kind === 'file' && result.file?.there) items.push({ icon: KDownload, title: t.save, sub, run: save });
    return items;
}

function wordItems(line: ChatLineView, words: string, say: (words: string) => void): MoreItem[] {
    const items: MoreItem[] = [];
    const make = () =>
        void api
            .taskOfLine(line.id)
            .then(({ said }) => {
                // Its row stands at the end of the talk, which may be far from here.
                say(said);
                noteTalkChange('talk.changed');
            })
            .catch((error) => say(problemOf(error)));
    // Work is given to an agent by the home's admin; words said in a task belong to that task.
    if (can('settings.edit') && !line.task) items.push({ icon: KTasks, title: tr.tasks.make, sub: tr.tasks.makeSub, run: make });
    if (words) items.push({ icon: KCopy, title: tr.results.copy, run: () => void copyText(words).then((done) => done && say(tr.results.copied)) });
    return items;
}

/** A word about what «⋯» did, for a moment. */
function useWord(): [string | null, (words: string) => void] {
    const [word, setWord] = useState<string | null>(null);
    useEffect(() => {
        if (!word) return;
        const timer = window.setTimeout(() => setWord(null), 6_000);
        return () => window.clearTimeout(timer);
    }, [word]);
    return [word, setWord];
}

/** A window over the chat that «⋯» opened: the course of an answer or a work, a card's data. */
type Shown = { kind: 'steps'; request?: string; work?: string } | { kind: 'data'; card: ChatResultCard } | null;

function ShownWindow({ shown, onClose }: { shown: Shown; onClose: () => void }) {
    if (!shown) return null;
    if (shown.kind === 'steps') return <StepsWindow request={shown.request} work={shown.work} onClose={onClose} />;
    return (
        <Sheet title={tr.chat.cardData} about={shown.card.from ?? shown.card.appTitle} onClose={onClose}>
            <pre class="k-chat-data">{JSON.stringify(shown.card.parts, null, 2)}</pre>
        </Sheet>
    );
}

/** An app's card goes onto the desk the chat belongs to: the app's first card or widget lands there, marked «новый». */
function landApp(app: string, desk: DeskKey): boolean {
    const plugin = registeredPlugins().find((entry) => entry.id === `package.${app}`);
    const entry = plugin?.slots?.['home.cards']?.[0] ?? plugin?.slots?.['desk.widgets']?.[0];
    if (!plugin || !entry) return false;
    deskActions(desk).land(`${plugin.id}.${entry.id}`);
    return true;
}

// ─── «Шаги ответа» ───────────────────────────────────────────

const dotOfPlace = (by: StepLine['by']): string => (by === 'own' ? 'own' : by === 'agent' ? 'agent' : by ? 'out' : 'off');

/** «Подумала · Claude · облако», «Спросила «Погода» · дома». */
function stepWords(step: StepLine): string {
    const t = tr.chat;
    const place = step.by === 'own' ? t.placeOwn : step.by === 'cloud' ? t.placeCloud : step.by === 'yandex' ? t.placeYandex : step.by === 'agent' ? t.placeAgent : '';
    switch (step.phase) {
        case 'listen':
            return [t.stepListen, place].filter(Boolean).join(' · ');
        case 'recognize':
            return [t.stepRecognize, step.what, place].filter(Boolean).join(' · ');
        case 'think':
            return [t.stepThink, step.what, place].filter(Boolean).join(' · ');
        case 'tool':
            return [t.stepTool(step.app ?? step.what ?? ''), place].filter(Boolean).join(' · ');
        case 'speak':
            return [t.stepSpeak, step.what, place].filter(Boolean).join(' · ');
        default:
            return [t.stepPlay, step.what].filter(Boolean).join(' · ');
    }
}

/**
 * The steps of an answer under it (from `api.request`): a line a step, who did it, where, how long; the total; the
 * model's reasoning folded below, marked as the model's own words. «Все шаги» opens the course.
 */
function AnswerSteps({ request, onClose, onAll }: { request: string; onClose: () => void; onAll: () => void }) {
    const t = tr.chat;
    const [view, setView] = useState<RequestView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        const stop = new AbortController();
        setView(null);
        setProblem(null);
        api.request(request, stop.signal)
            .then((found) => !stop.signal.aborted && setView(found))
            .catch((error) => !stop.signal.aborted && setProblem(problemOf(error)));
        return () => stop.abort();
    }, [request]);
    const steps = view ? stepLinesOf(view.steps) : [];
    return (
        <div class="k-chat-steps" role="region" aria-label={t.workSteps}>
            <div class="k-chat-steps-head">
                <span class="k-chat-steps-title">{t.workSteps}</span>
                <button type="button" class="k-chat-steps-fold" onClick={onClose}>
                    {t.stepsFold} <span aria-hidden="true">▴</span>
                </button>
            </div>
            {!view && !problem && <p class="k-chat-steps-note">{t.stepsReading}</p>}
            {problem && (
                <p class="k-chat-steps-note" role="alert">
                    {problem}
                </p>
            )}
            {view && steps.length === 0 && <p class="k-chat-steps-note">{t.stepsNone}</p>}
            {steps.length > 0 && (
                <ol class="k-chat-steps-list">
                    {steps.map((step, at) => (
                        <li key={at}>
                            <span class={`k-chat-dot is-${dotOfPlace(step.by)}`} aria-hidden="true" />
                            <span class="k-chat-steps-what">{stepWords(step)}</span>
                            <span class="k-chat-steps-time">{step.ms !== undefined ? seconds(step.ms) : ''}</span>
                        </li>
                    ))}
                </ol>
            )}
            {view?.ms !== undefined && (
                <div class="k-chat-steps-total">
                    <span>{t.stepsTotal}</span>
                    <span class="k-chat-steps-time">{seconds(view.ms)}</span>
                </div>
            )}
            {view?.reasoning && (
                <details class="k-chat-reason">
                    <summary>
                        {t.reasoning} <span class="k-chat-said-chip">{t.reasoningMark}</span>
                    </summary>
                    <p>{view.reasoning}</p>
                </details>
            )}
            <button type="button" class="k-chat-steps-all" onClick={onAll}>
                {t.allSteps}
                <KExternal size={12} />
            </button>
        </div>
    );
}

// ─── An answer and what stands with it ───────────────────────

/**
 * An answer (chat/lines.ts `columnOf`; docs/plans/chat-look.md, D1–D3): one bubble with the words, at most one block
 * inside (a short card, a work's row, what a work's line holds that is small) and the meta; the correction right under
 * it, which takes the meta; then what stands under it at its width (a big card, a thing on its stage). One «⋯» per
 * message, at the meta, and a press on the meta opens the same items: «Шаги» open inside the bubble.
 */
function Answer({ group, where }: { group: AnswerGroup; where: Where }) {
    const t = tr.chat;
    const panel = usePanel();
    const dev = useDevMode();
    const small = useNarrow();
    const openTask = useOpenTask();
    const [steps, setSteps] = useState(false);
    const [shown, setShown] = useState<Shown>(null);
    const [said, setSaid] = useWord();
    const [pinned, setPinned] = useState(false);
    const line = group.line;
    const fresh = useFresh(line.id);
    const request = requestOf(group);
    const work = line.card?.kind === 'work' ? line.card : undefined;
    // In a task's own talk a run's line says the run's whole answer; its row and its question stand over the talk.
    const run = line.card?.kind === 'run' ? line.card : undefined;
    const workId = work?.work ?? run?.work;
    const alone = group.inline === line || group.under.includes(line);
    // A private answer: the chat has its line, and this page the words while it is open (chat/private.ts).
    const here = alone || group.sheet ? undefined : shownHere(line.request);
    const own = alone ? (line.card?.kind === 'result' ? line.card.text || line.text : line.text) : run?.answer || line.text;
    const words = group.sheet ? '' : (here?.words ?? own);
    // A task of this chat has one row here (docs/plans/task-threads.md, section 3): its other lines say only their own.
    const task = work?.row;
    // A screen run's first line has the run's path in the row's place (docs/plans/screen-path.md).
    const path = work?.path ?? run?.path;
    const itsRow = !!task || !!path || (!!line.task && !!where.rows?.has(line.task));
    // D2: a work's row stands once, on its first line here, and says the work as it is now (the latest line that carries
    // its card). The line that carries the card draws what it holds, as an answer without a row (chat/work.ts).
    const place = work ? where.works?.get(work.work) : undefined;
    const item = work && !work.folded ? work.card : undefined;
    const rowCard = work && !itsRow && (!place || place.first === line.id) ? (item ? work : (place?.live ?? work)) : undefined;
    const row = rowCard ? workLookOf(rowCard, words, drawable) : null;
    const holds = work && item ? workLookOf(work, words, drawable) : null;
    const made = (work?.results ?? run?.results ?? []).filter((result) => !where.about || result.id === where.about || (!!workId && !!where.begun?.has(workId)));
    // An agent's card that only hands a file over gives way to the file's own chip.
    const filed = !!item?.shown && onlyAFile(item.shown.parts) && made.some((result) => result.kind === 'file' || result.kind === 'page');
    const body = holds?.body ? { ...holds.body, shown: holds.body.shown && !filed } : null;
    const things = group.sheet ? [] : [...(line.results ?? []), ...(here?.things ?? [])];
    const chips = chipsOf(made.filter((one) => !things.some((thing) => thing.id === one.id)), { card: body?.shown, draft: body?.draft ? work?.draft?.id : undefined });
    const holdsUnder = !!work && !!body && standsUnder(work, body);
    const inline = group.inline?.card?.kind === 'result' ? group.inline.card : undefined;
    const under = group.under.filter((entry) => entry !== line || alone);
    const results = [inline, ...under.map((entry) => (entry.card?.kind === 'result' ? entry.card : undefined))].filter((card): card is ChatResultCard => !!card);
    const all = () => setShown({ kind: 'steps', request, work: workId });
    // The agent's card onto the desk of this chat, as it is now.
    const pin = () => {
        const agent = item?.from.system;
        if (!item?.shown || !agent) return;
        pinToDesk({ card: item.shown.parts, title: item.shown.title || item.title, agent, work: work!.work, project: where.project })
            .then(() => setPinned(true))
            .catch((error: unknown) => setSaid(problemOf(error)));
    };
    // «Поправить»: the question waits in the line; on a phone it is short, so it fits the field.
    const fix = () => talkBoxes.get(placeKey(placeOf(where)))?.ask(small ? t.fixHintShort : t.fixHint(item?.title ?? work?.title ?? ''));
    // A card's button says its words here, as if they were typed.
    const say = (phrase: string) => void sendLine(phrase, placeOf(where));
    const owner = can('plugins.manage') && sessionStore.get()?.role === 'admin';
    const items: MoreItem[] = [];
    if (request) items.push({ icon: KHistory, title: t.workSteps, sub: t.stepsOfAnswerSub, run: () => setSteps(true) });
    else if (workId) items.push({ icon: KHistory, title: t.workSteps, sub: t.workStepsSub, run: all });
    // A card kept is kept by its own line; an answer with no card, by its words.
    const cards = [group.inline, ...group.under].filter((entry): entry is ChatLineView => entry?.card?.kind === 'result');
    // What is seen comes first: its «В результаты» is the one meant, the words' own stands after it.
    for (const thing of things) items.push(...shownItems(thing, things.length > 1, setSaid));
    if (cards.length > 0) for (const entry of cards) items.push(keepItem(entry, where, setSaid, cards.length > 1 && entry.card?.kind === 'result' ? entry.card.title : undefined));
    else if (line.text && !group.sheet) items.push(keepItem(line, where, setSaid, things.length > 0 && !line.kept ? tr.results.keepWords : undefined));
    items.push(...wordItems(line, words, setSaid));
    if (workId && can('settings.edit')) items.push({ icon: KAgent, title: t.openWork, run: () => panel.go('works', workId) });
    if (workId && owner) items.push({ icon: KList, title: t.journal, sub: t.journalSub, only: t.forOwner, run: () => panel.openItem('works', workId, 'journal') });
    if (holds?.more.pin && !pinned) items.push({ icon: KPin, title: t.putOnDesk, run: pin });
    for (const card of results)
        if (card.app && card.onDesk === false)
            items.push({
                icon: KPin,
                title: t.putOnDesk,
                sub: results.length > 1 ? card.title : undefined,
                run: () => setSaid(landApp(card.app!, deskKeyOf(panel.role.role, where.project)) ? t.putOnDeskDone : t.putOnDeskNone),
            });
    if (holds?.more.fix) items.push({ icon: KEdit, title: t.fix, run: fix });
    if (dev)
        for (const card of results)
            items.push({ icon: KCode, title: t.cardData, sub: card.from ? t.cardDataSub(card.from) : card.appTitle ? t.cardDataSub(card.appTitle) : t.cardDataOwn, only: t.forDevelopers, run: () => setShown({ kind: 'data', card }) });
    const more = useMore(t.moreAnswer, items);
    const metaLine = group.correction ?? line;
    const meta = <Meta line={line} at={metaLine.at} named={where.named?.has(line.id)} onPress={more.open} more={more.button} />;
    const opened = steps && request && <AnswerSteps request={request} onClose={() => setSteps(false)} onAll={all} />;
    const bubble = !!words || !!inline || !!row || !!task || !!path || chips.length > 0 || things.length > 0 || !!line.unshown || !!line.off || (!!work && !!body && hasInside(work, body));
    const wide = under.length > 0 || holdsUnder || !!opened || !!task || !!path || standsLarge(things);
    if (group.sheet && !bubble && !holdsUnder) return <SheetLine line={group.sheet} where={where} alone />;
    return (
        <>
            <CharMsg wide={wide} line={line.id} work={task?.work ?? workId} fresh={fresh}>
                {bubble && (
                    <Bubble wide={wide}>
                        {words && <Words text={words} reveal={fresh ? 'new' : undefined} />}
                        {here && <p class="k-chat-only">{t.onlyNow}</p>}
                        {inline && <ResultLine card={inline} place="inline" onPhrase={say} />}
                        {row && rowCard && <WorkRow card={rowCard} look={row} where={where} />}
                        {path && <RunPathCard line={path} row={task} current={!!work && panel.link.query.task === path.task} onOpen={work ? () => openTask(path.task) : undefined} open={where.openResult} />}
                        {task && !path && <TaskInChat row={task} current={panel.link.query.task === task.id} onOpen={() => openTask(task.id)} />}
                        {work && body && <WorkHolds card={work} body={body} place="inside" where={where} />}
                        <ResultChips results={chips} open={where.openResult} />
                        <OwnFiles results={chips} />
                        <ShownThings results={things} open={where.openResult} />
                        <Unshown line={line} />
                        {line.off && <OffProgram system={line.off.id} title={line.off.title} />}
                        {!group.correction && meta}
                        {!group.correction && opened}
                    </Bubble>
                )}
                {group.correction && (
                    <Bubble wide={wide}>
                        <span class="k-chat-said">{t.correctionMark}</span>
                        <Words text={group.correction.text} />
                        {meta}
                        {opened}
                    </Bubble>
                )}
                {!bubble && !group.correction && items.length > 0 && (
                    <div class="k-chat-meta-alone">
                        {meta}
                        {opened}
                    </div>
                )}
                {work && body && holdsUnder && <WorkHolds card={work} body={body} place="under" where={where} />}
                {under.map((entry) =>
                    entry.card?.kind === 'timer' ? (
                        <TimerLine key={entry.id} card={entry.card} />
                    ) : entry.card?.kind === 'result' ? (
                        <ResultLine key={entry.id} card={entry.card} place="under" onPhrase={say} />
                    ) : null,
                )}
                {pinned && <PinnedNote project={where.project} />}
                {said && (
                    <p class="k-small" role="status">
                        {said}
                    </p>
                )}
                {more.menu}
                <ShownWindow shown={shown} onClose={() => setShown(null)} />
            </CharMsg>
            {group.sheet && <SheetLine line={group.sheet} where={where} />}
            {line.give && where.task && <Give task={where.task} line={line.id} />}
        </>
    );
}

/** A sheet's line; `alone`: with nothing drawn of its question's own line over it, it is the character's message itself. */
function SheetLine({ line, where, alone }: { line: ChatLineView; where: Where; alone?: boolean }) {
    if (line.card?.kind !== 'sheet' || line === where.pinned) return null;
    return (
        <div class="k-chat-msg is-char is-ask" data-work={line.card.work} data-sheet="">
            {alone ? <CharacterMark size={26} /> : <span class="k-chat-msg-gap" aria-hidden="true" />}
            <AskSheet card={line.card} task={line.task} />
        </div>
    );
}

/** «Codex выключен. Включить его можно в настройках.»: the way there, to the program's own window. */
function OffProgram({ system, title }: { system: string; title: string }) {
    const panel = usePanel();
    if (!can('settings.edit')) return null;
    return (
        <div class="k-rs-unshown">
            <Button size="sm" aria-label={tr.chat.offSettingsOf(title)} onClick={() => panel.go('settings', 'connections', `system:${system}`)}>
                {tr.chat.offSettings}
            </Button>
        </div>
    );
}

/** Under a quick answer inside a task: the words were meant for its agent. «Чутьё» learns from it. */
function Give({ task, line }: { task: string; line: number }) {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const give = () => {
        setBusy(true);
        setProblem(null);
        api.taskGive(task, line)
            .then(() => noteTalkChange('talk.changed'))
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <div class="k-tk-give">
            <button type="button" class="k-tk-go is-seen" aria-busy={busy} disabled={busy} onClick={give}>
                <KAgent size={14} />
                {tr.tasks.give}
            </button>
            {problem && (
                <p class="k-small" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** A person's saved line, with its «⋯». */
function PersonLine({ line, where, answered }: { line: ChatLineView; where: Where; answered: boolean }) {
    const [said, say] = useWord();
    const markFile = useMarkFile(tr.one.generalChat);
    const files = line.card?.kind === 'files' ? line.card.files : [];
    // A sent file opens to have places marked on it: from then on the talk is about it.
    const marks = files.map((file): MoreItem => ({
        icon: KSpot,
        title: files.length > 1 ? tr.marks.startOn(file.name) : tr.marks.start,
        run: () => void markFile(file.address).catch((error) => say(problemOf(error))),
    }));
    const more = useMore(tr.tasks.moreSaid, [...marks, ...wordItems(line, line.text, say)]);
    return (
        <>
            <Person
                text={line.marks ? (line.general ?? '') : line.text}
                said={saidOf(line)}
                went={line.went}
                by={line.by}
                files={files.length > 0 && <SentFiles files={files} />}
                marks={line.marks && <SaidMarks line={line.id} marks={line.marks} open={(mark) => where.openResult(mark.result, mark.version, `${mark.line}.${mark.n}`)} />}
                time={answered ? undefined : timeOf(line.at)}
                about={line.about && <AboutChip about={line.about} here={line.about.result === where.about} open={where.openResult} />}
                more={more}
            />
            {said && (
                <p class="k-small k-chat-word" role="status">
                    {said}
                </p>
            )}
        </>
    );
}

/** A tool's window under the answer (docs/plans/mcp-apps.md, stage 2): its words go into this talk, as typed. */
function ViewLine({ line, card, where }: { line: ChatLineView; card: Extract<ChatCardView, { kind: 'view' }>; where: Where }) {
    const [said, say] = useWord();
    const more = useMore(tr.chat.moreAnswer, [keepItem(line, where, say)]);
    return (
        <CharMsg full>
            <McpView id={card.view} alive={card.alive} text={card.text} server={card.server} tool={card.tool} onPhrase={(phrase) => sendLine(phrase, placeOf(where))} />
            <div class="k-chat-meta-alone">
                <Meta line={line} at={line.at} named={where.named?.has(line.id)} onPress={more.open} more={more.button} />
            </div>
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
            {more.menu}
        </CharMsg>
    );
}

/** One line of the talk that is not an answer: a day, a word of the hub, the person, a window, a sheet, the outbox. */
function Said({ line, where, answered }: { line: ChatLineView; where: Where; answered: boolean }) {
    if (line.card?.kind === 'day') return <DayLine day={line.card.day} text={line.text} />;
    if (line.who === 'system') {
        if (line.card?.kind === 'key') return <Folded title={line.card.said ?? tr.chat.keySaved(line.card.title)} />;
        return <p class="k-chat-system">{line.text}</p>;
    }
    if (line.who === 'person') return <PersonLine line={line} where={where} answered={answered} />;
    const card = line.card;
    if (card?.kind === 'sheet') return <SheetLine line={line} where={where} />;
    if (card?.kind === 'view') return <ViewLine line={line} card={card} where={where} />;
    if (card?.kind === 'outbox') {
        const marked = card.quiet || !!card.card?.wish || !!card.card?.ask;
        return (
            <CharMsg>
                <Bubble tone={card.quiet ? 'quiet' : undefined}>
                    <FreshWords id={line.id} text={outboxText(card, line.text)} />
                    {marked && <OutboxMarks card={card} />}
                    <Meta line={line} at={line.at} named={where.named?.has(line.id)} />
                </Bubble>
            </CharMsg>
        );
    }
    if (card?.kind === 'offers')
        // An answered card is one line: the greeting above it has done its work.
        return (
            <CharMsg wide>
                {!card.answer && line.text && (
                    <Bubble>
                        <Words text={line.text} />
                    </Bubble>
                )}
                <OffersCard line={line} card={card} />
            </CharMsg>
        );
    // Anything else the character said: its words in a bubble.
    return (
        <CharMsg>
            <Bubble>
                {line.text && <FreshWords id={line.id} text={line.text} />}
                {card?.kind === 'promoted' && <ToProject id={card.project} title={card.title} />}
                <Meta line={line} at={line.at} named={where.named?.has(line.id)} />
            </Bubble>
        </CharMsg>
    );
}

/** The way to the project a task of this chat became. */
function ToProject({ id, title }: { id: string; title: string }) {
    const panel = usePanel();
    return (
        <button type="button" class="k-tk-go" aria-label={tr.tasks.openChat(title)} onClick={() => panel.go('chat', id)}>
            {tr.common.open}
        </button>
    );
}

/** «files/project/Ремонт/смета.csv» → «files/project/Ремонт»: «Папки» open the folder the file lies in. */
const folderOfFile = (address: string) => address.slice(0, Math.max(address.lastIndexOf('/'), 0)) || undefined;

/** A sent message's files: the same thumbnails as on the line; a tap opens the file's folder in «Папки». */
function SentFiles({ files }: { files: ChatFileView[] }) {
    const panel = usePanel();
    return (
        <>
            {files.map((file) => (
                <FileThumb
                    key={file.address}
                    name={file.name}
                    size={file.size}
                    kind={file.kind}
                    picture={file.kind === 'picture' ? () => fetchFolderPreview(file.address) : undefined}
                    onOpen={() => panel.go('folders', folderOfFile(file.address))}
                />
            ))}
        </>
    );
}

/**
 * Набранная фраза и растущий ответ, пока шлюз их не записал. While no word came, the live line stands in the answer's
 * place; a search after the first words brings it back under them (docs/plans/chat-flow.md, section 1).
 */
function PendingLines({ item, here }: { item: Pending; here?: boolean }) {
    const t = tr.chat;
    const going = item.state === 'going';
    return (
        <>
            {!item.again && (
                <Person
                    pending
                    text={item.text}
                    said={{ device: onPhone() ? 'phone' : 'computer', aloud: false }}
                    about={item.about && <AboutChip about={item.about} here={here} />}
                    marks={item.marks && <GoingMarks marks={item.marks} />}
                    files={
                        item.files &&
                        item.files.map((file) => (
                            <FileThumb
                                key={file.id}
                                name={file.name}
                                size={file.size}
                                kind={file.kind}
                                picture={file.local ?? (file.kind === 'picture' ? () => fetchHeldPreview(file.id) : undefined)}
                            />
                        ))
                    }
                />
            )}
            <CharMsg live={going} wide={!!item.things && standsLarge(item.things)}>
                {item.state === 'failed' ? (
                    <Bubble tone="error">
                        <p class="k-chat-words">{t.failed(item.error ?? '')}</p>
                    </Bubble>
                ) : item.answer ? (
                    <Bubble>
                        <Words text={item.answer} live={going && !item.doing} reveal="stream" />
                        {item.things && <ShownThings results={item.things} open={() => undefined} going />}
                        {item.private?.shown && item.state === 'done' && <p class="k-chat-only">{t.onlyNow}</p>}
                    </Bubble>
                ) : null}
                {going && (item.doing || !item.answer) && <LiveLine doing={item.doing} since={item.at} />}
            </CharMsg>
        </>
    );
}

/** День общего чата одной строкой (D2): слова старше недели свёрнуты в итог дня. */
function DayLine({ day, text }: { day: string; text: string }) {
    const at = Date.parse(`${day}T12:00:00`);
    const words = Number.isFinite(at) ? dayTitle(at) : day;
    return (
        <div class="k-chat-dayline" aria-label={tr.chat.dayFolded(words)}>
            <span class="k-chat-rule" aria-hidden="true" />
            <span class="k-chat-daypill">
                <b>{words}</b> {text}
            </span>
            <span class="k-chat-rule" aria-hidden="true" />
        </div>
    );
}

function Folded({ title, label }: { title: string; label?: string }) {
    return (
        <div class="k-chat-folded">
            <span class="k-chat-folded-mark" aria-hidden="true">
                <KCheck size={14} />
            </span>
            <span class="k-chat-folded-title">{title}</span>
            {label && <span class="k-small">{label}</span>}
        </div>
    );
}

// ─── What the outbox said ────────────────────────────────────

type OutboxCardView = Extract<ChatCardView, { kind: 'outbox' }>;

/**
 * A line of the outbox with buttons in the panel's language (hand check 45): «Распределитель»'s question and the
 * suggested wish are said from their card; the hub's text, in the home's language, stays for the speaker, the phone and
 * a card of an older hub.
 */
function outboxText(card: OutboxCardView, text: string): string {
    const t = tr.chat;
    const own = card.card;
    if (own?.ask && own.agent !== undefined) return own.agent || !own.title ? t.askAgent : t.askOther(own.title);
    if (own?.wish && own.topic) return t.wishAsk(own.topic);
    return text;
}

/**
 * Under a line of the outbox (docs/plans/always-on.md, section 5): a line «Чутьё» kept quiet is marked «Промолчал»,
 * with «Это надо было сказать», which says it now and tells the judge. A suggested wish has «Да», which keeps it in
 * «Пожелания». «Распределитель»'s question (section 6) has «Да», «Нет», «Всегда так». The answer stays on the line,
 * and the buttons do not come back.
 */
function OutboxMarks({ card }: { card: OutboxCardView }) {
    const t = tr.chat;
    const [reaction, setReaction] = useState(card.reaction ?? null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => setReaction(card.reaction ?? null), [card.reaction]);
    const wish = card.card?.wish;
    const run = (work: () => Promise<unknown>, after: string) => {
        setBusy(true);
        setProblem(null);
        work()
            .then(() => setReaction(after))
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const said = problem && (
        <p class="k-small" role="status">
            {problem}
        </p>
    );
    if (wish) {
        if (reaction) return <Folded title={t.wishKept} />;
        if (!can('memory.manage')) return null;
        // The wish is kept first; the line's mark is second, and an older gateway without it changes nothing.
        const keep = () => api.addMemoryWish(wish).then(() => api.outboxReaction(card.id, 'heard').catch(() => undefined));
        return (
            <>
                <CardActions>
                    <Button kind="dark" size="sm" busy={busy} disabled={busy} onClick={() => run(keep, 'heard')}>
                        {t.wishYes}
                    </Button>
                </CardActions>
                {said}
            </>
        );
    }
    if (reaction === 'should_have_said') return <p class="k-small k-chat-outbox-mark">{t.outboxNoted}</p>;
    return (
        <div class="k-chat-outbox">
            <span class="k-small k-chat-outbox-mark">{t.outboxQuiet}</span>
            {can('journal.view') && (
                <Button kind="plain" size="sm" busy={busy} disabled={busy} onClick={() => run(() => api.outboxReaction(card.id, 'should_have_said'), 'should_have_said')}>
                    {t.outboxSayIt}
                </Button>
            )}
            {said}
        </div>
    );
}

// ─── Дела на сегодня ─────────────────────────────────────────

type OffersCardView = Extract<ChatCardView, { kind: 'offers' }>;

/** An answered card in one line: what came of it. */
function offerFolded(card: OffersCardView): string {
    const t = tr.chat;
    const answer = card.answer ?? {};
    if (answer.started !== undefined) {
        const item = card.items[answer.started];
        return t.offerStarted(item?.threadTitle ?? null, item?.title ?? '');
    }
    if (answer.declined) return t.offerDeclined;
    if (answer.resume) return t.offerResumed;
    return t.offerSkipped;
}

/**
 * Things to do today from an app (docs/plans/day-offers.md): up to three rows, each with its chat, why and «Начать»;
 * under them «Не сегодня» and «Настроить». «Начать» says the item's phrase into its chat first, as if typed, then
 * answers the card; a project's item opens the project. The silence card has «Включить снова». Answered, it folds.
 */
function OffersCard({ line, card }: { line: ChatLineView; card: OffersCardView }) {
    const t = tr.chat;
    const panel = usePanel();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    if (card.answer) return <Folded title={offerFolded(card)} />;
    const answer = (body: Parameters<typeof api.answerOffer>[1]) => {
        setBusy(true);
        setProblem(null);
        api.answerOffer(line.id, body)
            .then(() => noteTalkChange('talk.changed'))
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const start = (item: ChatOfferItem, at: number) => {
        // The general chat is the line's own (no thread): the phrase shows at once where the card is.
        sendLine(item.phrase, { thread: item.threadTitle ? item.thread : undefined });
        answer({ start: at });
        if (item.threadTitle) panel.go('projects', item.thread);
    };
    const settings = () => panel.go('apps', 'list', card.app);
    const said = problem && (
        <p class="k-small" role="status">
            {problem}
        </p>
    );
    if (card.ask === 'resume')
        return (
            <Card label={t.offersLabel(card.title)}>
                <CardActions>
                    <Button kind="dark" disabled={busy} onClick={() => answer({ resume: true })}>
                        {t.offerResume}
                    </Button>
                    <Button kind="ghost" onClick={settings}>
                        {t.offerSettings}
                    </Button>
                </CardActions>
                {said}
            </Card>
        );
    return (
        <Card label={t.offersLabel(card.title)}>
            <ul class="k-chat-offers">
                {card.items.map((item, at) => (
                    <li key={at} class="k-chat-offer">
                        <div class="k-chat-offer-text">
                            <span class="k-chat-offer-title">{item.title}</span>
                            <span class="k-small">{[item.threadTitle ?? t.offerGeneral, item.why].filter(Boolean).join(' · ')}</span>
                        </div>
                        {item.closed ? (
                            <span class="k-small">{item.closed === 'archived' ? t.offerArchived : t.offerGone}</span>
                        ) : (
                            <Button kind={at === 0 ? 'dark' : 'plain'} size="sm" disabled={busy} title={t.offerPhrase(item.phrase)} onClick={() => start(item, at)}>
                                {t.offerStart}
                            </Button>
                        )}
                    </li>
                ))}
            </ul>
            {card.note && <p class="k-small k-chat-offer-note">{card.note}</p>}
            <CardActions>
                <Button disabled={busy} onClick={() => answer({ decline: true })}>
                    {t.offerNotToday}
                </Button>
                <Button kind="ghost" onClick={settings}>
                    {t.offerSettings}
                </Button>
            </CardActions>
            {said}
        </Card>
    );
}

// ─── A work ──────────────────────────────────────────────────

/** A state of a work in the panel's words: the chat's for its state and what it was then, «Работы»' for how it ended. */
function saidWords(said: WorkSaid): string {
    const t = tr.chat;
    const ended = tr.router;
    switch (said) {
        case 'asking':
            return t.stateAsking;
        case 'going':
            return t.stateGoing;
        case 'queued':
            return t.stateQueued;
        case 'paused':
            return t.statePaused;
        case 'unchanged':
            return t.stateUnchanged;
        case 'unfinished':
            return t.stateUnfinished;
        case 'failed':
            return t.stateFailed;
        case 'stopped':
            return t.stateStopped;
        case 'desk':
            return ended.endDesk;
        case 'fitting':
            return ended.endFitting;
        case 'parked':
            return ended.endParked;
        case 'declined':
            return ended.endDeclined;
        case 'removed':
            return ended.endRemoved;
        case 'handback':
            return ended.endHandback;
        case 'thingGone':
            return t.thingRemoved;
        case 'offDesk':
            return t.offDesk;
        case 'notOn':
            return t.notOn;
        case 'handed':
            return t.foldedWorking;
        case 'asked':
            return t.foldedAsked;
        case 'old':
            return t.foldedOld;
        case 'gone':
            return t.foldedGone;
        default:
            return t.stateDone;
    }
}

/**
 * The states a work's row says by a mark alone (the owner's choice of 16.12): done, queued, failed, stopped. Their words
 * are the hover's and the row's label. «Ждёт вас» keeps its words, as it asks for you; how a work ended («На столе»,
 * «Отложено») keeps them too, as no mark says it.
 */
const STATE_MARK: Partial<Record<WorkSaid, KIcon>> = { done: KCheck, queued: KClock, paused: KPause, failed: KWarn, stopped: KStop };

/** A line under a title starts with a capital: «Готово», «Ждёт вас». */
const upFirst = (text: string): string => text.charAt(0).toLocaleUpperCase(locale()) + text.slice(1);

function useListening(): boolean {
    const [on, setOn] = useState(micOn);
    useEffect(() => onMic(setOn), []);
    return on;
}

/**
 * A work's row (chat/work.ts; docs/plans/chat-look.md, D2 and D3): it stands once, on the line where the work was
 * handed, and says the work as it is now. While it goes: the title, the hub's step and its bar, the hub's words for the
 * work as chips («Ответить быстро») and the round stop at the end. Once it does not go: its state as a word on the
 * right, a colour only for «Готово», «Ждёт вас» and «Не вышло», and the hub's words on their own line under it. The
 * round stop sends the hub's own stop of the work.
 */
function WorkRow({ card, look, where }: { card: WorkCardView; look: WorkLook; where: Where }) {
    const t = tr.chat;
    const panel = usePanel();
    const [said, setSaid] = useState<string | null>(null);
    const [stopping, setStopping] = useState(false);
    const { head } = look;
    const { busy, problem, tap } = useCardTap(card.card, { ...placeOf(where), onOpen: () => panel.go('works', card.work), onSaid: (words) => setSaid(words || null) });
    const named = 'state' in head.says ? saidWords(head.says.state) : head.says.step;
    const Mark = 'state' in head.says ? STATE_MARK[head.says.state] : undefined;
    // A work that is gone has no title: the words of its state stand in its place, and begin as a title does.
    const title = head.title || upFirst(named);
    const says = head.title ? named : '';
    const stop = head.stop;
    // A work waiting for the person keeps its «Ждёт вас», and the round stop stands after it.
    const going = !!stop && !head.waits;
    const halt = () => {
        if (stop && stop !== 'work') return tap('stop', stop.tap, stop.with ?? {});
        setStopping(true);
        api.workDo(card.work, 'stop')
            .then(() => noteTalkChange('talk.changed'))
            .catch((error: unknown) => setSaid(problemOf(error)))
            .finally(() => setStopping(false));
    };
    const tone = head.waits ? 'wait' : (head.tone ?? 'none');
    // The hub's words: at the stop while the work goes, on their own line under the head once it does not.
    const verbs = head.verbs.map((verb, at) => (
        <button key={`v${at}`} type="button" class="k-chat-verb" aria-busy={busy === `v${at}`} disabled={busy !== null} onClick={() => tap(`v${at}`, verb.tap, verb.with ?? {})}>
            {verb.text}
        </button>
    ));
    const round = stop && (
        <button type="button" class="k-chat-round" aria-label={t.stopIt} title={t.stopIt} aria-busy={busy === 'stop' || stopping} disabled={busy !== null || stopping} onClick={halt}>
            <KStop size={14} />
        </button>
    );
    return (
        <div class={`k-chat-work${going ? ' is-going' : ''}`} role="group" aria-label={t.workLabel(title, says)}>
            <div class="k-chat-work-head">
                <span class="k-chat-work-text">
                    <span class="k-chat-work-title">{title}</span>
                    {going && says && <span class="k-chat-work-step">{upFirst(says)}</span>}
                    {head.progress !== null && (
                        <span class="k-chat-work-bar" aria-hidden="true">
                            <i style={{ width: `${head.progress * 100}%` }} />
                        </span>
                    )}
                </span>
                {going && verbs}
                {going
                    ? round
                    : says &&
                      (Mark ? (
                          <span class={`k-chat-work-state is-${tone} is-mark`} title={upFirst(says)}>
                              <Mark size={15} />
                          </span>
                      ) : (
                          <span class={`k-chat-work-state is-${tone}`}>
                              {tone === 'ok' && <KCheck size={14} />}
                              {upFirst(says)}
                          </span>
                      ))}
                {!going && round}
            </div>
            {!going && verbs.length > 0 && <div class="k-chat-work-verbs">{verbs}</div>}
            {(problem || said) && (
                <p class="k-small" role={problem ? 'alert' : 'status'}>
                    {problem ?? said}
                </p>
            )}
        </div>
    );
}

/** Whether the agent's card stands under the answer: a big one (not a number or up to three rows), a server's window. */
function shownUnder(shown: ShownCardView): boolean {
    if (shown.replied) return false;
    if (shown.view) return true;
    return !shown.text && !fitsInline(shown.parts as CardData);
}

/** Whether a work's line has something under its answer (D1): a big card of the agent, a thing of the workshop on its stage. */
function standsUnder(card: WorkCardView, body: WorkBody): boolean {
    const shown = body.shown ? card.card?.shown : undefined;
    return (!!shown && shownUnder(shown)) || (body.draft && !!card.draft);
}

/** Whether a work's line has something inside its bubble: words of its end, a small card, a question, the form, «Поставить снова». */
function hasInside(card: WorkCardView, body: WorkBody): boolean {
    const shown = body.shown ? card.card?.shown : undefined;
    const stage = body.draft && !!card.draft;
    return body.texts.length > 0 || (!!shown && !shownUnder(shown)) || !!body.ask || !!body.parts || body.fields > 0 || (body.question && !stage) || !!body.puts;
}

/**
 * What a line of a work holds, drawn as an answer without a row (D1). `inside` the bubble: the words of its end that
 * the line has not said, a small card of the agent (a number, up to three rows) as one block, the question's words and
 * the hub's answers (and «Ответить голосом» where there is a microphone), the form of what the thing waits for,
 * «Поставить снова».
 * `under` the bubble, at its width: a big card of the agent or a server's window, the thing of the workshop on its stage
 * with the question's answers under it.
 */
function WorkHolds({ card, body, place, where }: { card: WorkCardView; body: WorkBody; place: 'inside' | 'under'; where: Where }) {
    const t = tr.chat;
    const panel = usePanel();
    const listening = useListening();
    const [said, setSaid] = useState<string | null>(null);
    const item = card.card;
    const open = () => panel.go('works', card.work);
    const { busy, problem, tap } = useCardTap(item, { ...placeOf(where), onOpen: open, onSaid: (words) => setSaid(words || null) });
    if (!item) return null;
    // «Примерить» on a wide screen stands beside the talk, not in a window.
    const onAnswer = (button: CardButton): boolean => {
        if (!card.draft || !where.onFit || answerOf(button) !== 'fit') return false;
        where.onFit({ draft: card.draft, work: card.work, title: item.title });
        return true;
    };
    const shown = body.shown ? item.shown : undefined;
    const big = !!shown && shownUnder(shown);
    const stage = body.draft && !!card.draft;
    // A question can be answered by voice where this panel has a microphone (board `PcQuestions`).
    const voice = body.question && recordingSupport().ok;
    const answers = body.question && (
        <Answers
            item={item}
            main={body.fields === 0}
            {...placeOf(where)}
            onOpen={open}
            onSaid={(words) => setSaid(words || null)}
            onAnswer={onAnswer}
            extra={
                voice && (
                    <Button kind="outline" icon={<KMic size={16} />} aria-pressed={listening} onClick={toggleListening}>
                        {t.answerByVoice}
                    </Button>
                )
            }
        />
    );
    const note = (problem || said) && (
        <p class="k-small" role={problem ? 'alert' : 'status'}>
            {problem ?? said}
        </p>
    );
    const cardTap = (fn: string, input?: unknown) => tap('shown', fn, input);
    if (place === 'under')
        return (
            <div class="k-chat-under">
                {big && shown && <ShownCard shown={shown} tap={cardTap} busy={busy !== null} where={where} />}
                {/* The card shown is the thing itself, with its real data: its example on the stage under it would be a
                    second, different one (the owner's check of 19.12). */}
                {stage && !big && <DraftStage draft={card.draft!} title={item.title} />}
                {stage && answers}
                {note}
            </div>
        );
    return (
        <>
            {body.texts.map((text, at) => (
                <p key={at} class="k-chat-text">
                    {text}
                </p>
            ))}
            {shown && !big && <ShownCard shown={shown} tap={cardTap} busy={busy !== null} where={where} />}
            {body.ask && <p class="k-chat-text">{body.ask}</p>}
            {body.parts &&
                (drawable(body.parts) ? (
                    <div class="k-cards-inline">
                        <CardMediaContext.Provider value={panelMedia('client')}>
                            <CardParts card={body.parts} tap={(fn, input) => tap('parts', fn, input)} busy={busy !== null} density="inline" />
                        </CardMediaContext.Provider>
                    </div>
                ) : (
                    <p class="k-sub">{body.parts.empty}</p>
                ))}
            {!!card.draft?.fields.length && <FillForm thread={where.thread} draft={card.draft.id} fields={card.draft.fields} />}
            {!stage && answers}
            {body.puts && <PutOn work={card.work} face={card.draft?.face} puts={body.puts} />}
            {note}
        </>
    );
}

/**
 * An agent's card (docs/plans/own-agent/result-cards.md): what it found, as things, numbers or a file, in the card's
 * parts. A small one is one block inside the answer at the inline size; a big one stands under it (D1). A button sends
 * the agent its words. Once replied to, the card folds into a line with a tick and the reply's words. A server's window
 * at the work (docs/plans/mcp-apps.md) stands in place of the parts while it is open, and its words go to the agent.
 * Once the window is gone: the tool's words and «Окно закрыто». «Поставить на стол» of the card is in the message's «⋯».
 */
function ShownCard({ shown, tap, busy, where }: { shown: ShownCardView; tap: (fn: string, input?: unknown) => void; busy: boolean; where: Where }) {
    if (shown.replied) return <Folded title={shown.replied} label={shown.title} />;
    if (shown.view || shown.text)
        return (
            <>
                {/* An open window has its own head, with the tool and the server. */}
                {shown.title && !shown.view && <p class="k-chat-card-title">{shown.title}</p>}
                {shown.view ? (
                    <McpView id={shown.view} text={shown.text} flat onPhrase={(phrase) => sendLine(phrase, placeOf(where))} onSent={() => noteTalkChange('talk.changed')} />
                ) : (
                    <McpViewGone text={shown.text!} flat />
                )}
            </>
        );
    const parts = shown.parts as CardData;
    if (!shownUnder(shown))
        return (
            <div class="k-cards-inline">
                {shown.title && <p class="k-chat-card-title">{shown.title}</p>}
                <CardMediaContext.Provider value={panelMedia('client')}>
                    <CardParts card={parts} tap={tap} busy={busy} density="inline" />
                </CardMediaContext.Provider>
            </div>
        );
    return (
        <>
            {shown.title && <p class="k-chat-card-title">{shown.title}</p>}
            <CardView app="client" card={parts} tap={tap} busy={busy} />
        </>
    );
}

/**
 * A workshop thing taken off the desk, or never put there: «Поставить снова», «Поставить на стол»; one with nothing to
 * stand there (a theme, a skill, a game) is turned on. Its draft waits in the workshop; putting it on goes the way
 * «Поставить на стол» goes, the consent sheet included. A key the app had went with it, so the card asks for it again
 * once the app is back.
 */
function PutOn({ work, face, puts }: { work: string; face?: string; puts: 'again' | 'first' }) {
    const t = tr.chat;
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const put = () => {
        setBusy(true);
        setSaid(null);
        api.workDo(work, 'desk')
            .then((answer) => {
                setSaid(answer.said);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <>
            <CardActions>
                <Button kind="outline" busy={busy} onClick={put}>
                    {face && face !== 'widget' ? tr.fitting.enable : puts === 'again' ? t.putBack : t.toDesk}
                </Button>
            </CardActions>
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
        </>
    );
}

/**
 * Вещь мастерской живым видом: как встанет на стол (пример, в сеть до «да» не ходит). The widget alone on the dotted
 * ground, as it will stand on the desk, with no line «виджет» over it (docs/plans/chat-look.md); on a phone in a quiet
 * grey box (board `PhChat`).
 */
function DraftStage({ draft, title, framed }: { draft: ChatDraft; title: string; framed?: boolean }) {
    const small = useNarrow();
    const [view, setView] = useState<DraftView | null>(null);
    // A large card stands as wide as on the desk, two columns: at a small one's width its rows broke letter by letter
    // (the owner's check of 19.12).
    const [large, setLarge] = useState(false);
    useEffect(() => {
        let alive = true;
        api.workshopDraft(draft.id)
            .then((found) => alive && setView(found))
            .catch(() => alive && setView(null));
        return () => {
            alive = false;
        };
    }, [draft.id, draft.nonce]);
    if (!view) return null;
    if (small && !framed)
        return (
            <div class="k-chat-preview">
                <Example draft={view} />
            </div>
        );
    return (
        <Stage>
            <div class={`k-chat-widget${large ? ' is-large' : ''}`} role="group" aria-label={`${view.title?.trim() || title} · ${faceWord(view)}`}>
                <Example draft={view} onLarge={setLarge} />
            </div>
        </Stage>
    );
}

/**
 * Форма того, чего ждёт вещь мастерской (решение владельца 12.12): ключи и обязательные поля разом. Ключ уходит прямо в
 * хранилище секретов, в разговор и в модель не попадает; пока поле ключа в фокусе, микрофон выключен. Сохраняется
 * вписанное; что ещё ждёт, остаётся полем, а когда ничего не ждёт — работа спрашивает «На стол или примерить?».
 */
function FillForm({ thread, draft, fields }: { thread: string; draft: string; fields: ChatFieldNeed[] }) {
    const t = tr.chat;
    // Список начинается с того, что в нём уже есть: элементы правят, а не вписывают заново.
    const initial = (): Record<string, unknown> =>
        Object.fromEntries(fields.filter((field) => field.type === 'list').map((field) => [field.key, Array.isArray(field.value) ? field.value : []]));
    const [values, setValues] = useState<Record<string, unknown>>(initial);
    const [privateOpen, setPrivateOpen] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useMicHold(privateOpen);
    const keyed = fields.map((field) => field.key).join(' ');
    useEffect(() => setValues(initial()), [keyed, JSON.stringify(fields.map((field) => field.value ?? null))]);
    // Ключ, набранный в строку внизу, встаёт в первое поле ключа (risk «a key typed into the line»).
    useEffect(() => {
        const first = fields.find((field) => field.secret);
        offerKeyField(first ? (typed) => setValues((now) => ({ ...now, [first.key]: typed })) : null);
        return () => offerKeyField(null);
    }, [keyed]);
    const given = (field: ChatFieldNeed) => {
        const value = values[field.key];
        if (field.type === 'list') return Array.isArray(value) && value.length > 0 && JSON.stringify(value) !== JSON.stringify(field.value ?? []);
        return field.type === 'boolean' ? typeof value === 'boolean' : value != null && String(value).trim() !== '';
    };
    const filled = fields.filter(given);
    const keys = fields.every((field) => field.secret);
    const head = keys ? (fields.length === 1 ? t.keyHead : t.keysHead) : t.fillHead;
    const save = () => {
        if (!filled.length) return;
        const sent = Object.fromEntries(filled.map((field) => [field.key, typeof values[field.key] === 'string' ? String(values[field.key]).trim() : values[field.key]]));
        setBusy(true);
        setProblem(null);
        api.saveChatFields(thread, draft, sent)
            .then(() => {
                setValues(initial());
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <div class="k-chat-key">
            <div class="k-chat-key-head">
                <span class="k-chat-key-title">{head}</span>
                <Chip tone="warn">{t.fillCount(fields.length)}</Chip>
            </div>
            <form
                class="k-chat-fill"
                onSubmit={(event) => {
                    event.preventDefault();
                    save();
                }}
            >
                <SettingsFields fields={fields} values={values} busy={busy} onChange={setValues} onPrivate={setPrivateOpen} />
                <div class="k-chat-fill-foot">
                    <Button kind="dark" type="submit" busy={busy} disabled={!filled.length}>
                        {t.keySave}
                    </Button>
                </div>
            </form>
            {fields.some((field) => field.secret || field.fields?.some((sub) => sub.secret)) && <p class="k-small">{t.keyNote}</p>}
            {problem && (
                <p class="k-small k-chat-error" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

// ─── Примерка справа ─────────────────────────────────────────

/** «Примерить» на широком экране: виджет справа, «Поставить на стол» и вся «Примерка» окном. */
export function FittingPane({ fitting, onClose }: { fitting: Fitting; onClose: () => void }) {
    const t = tr.chat;
    const panel = usePanel();
    const [said, setSaid] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const toDesk = () => {
        setBusy(true);
        api.workDo(fitting.work, 'desk')
            .then((answer) => {
                setSaid(answer.said);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <Aside label={t.fitting}>
            <CardHead title={t.fitting} sub={fitting.title} end={<IconButton label={t.fittingClose} icon={KClose} onClick={onClose} />} />
            <DraftStage draft={fitting.draft} title={fitting.title} framed />
            <p class="k-sub">{t.fittingHint}</p>
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
            <CardActions>
                <Button kind="dark" busy={busy} onClick={toDesk}>
                    {t.toDesk}
                </Button>
                <Button onClick={() => panel.go('fitting', fitting.draft.id)}>{t.fittingFull}</Button>
            </CardActions>
        </Aside>
    );
}

// ─── Строка внизу ────────────────────────────────────────────

/** The line at the bottom, for the parts of the talk: an example of the empty chat fills it, «Поправить» asks in it. */
/** The lines on the screen by their place (chat/state.ts, `placeKey`): what a button of the talk puts into its own line. */
interface TalkBox {
    fill: (text: string) => void;
    ask: (hint: string) => void;
}
const talkBoxes = new Map<string, TalkBox>();

/** What was typed and not sent, by its place: another task opened and closed does not lose it. */
const typed = new Map<string, string>();

/**
 * The line «Напишите или скажите…» (board `Main`, docs/plans/landing-chat-tasks.md, §8): a pill with «+» for files
 * (docs/plans/chat-attach.md), the field and a round lime «Отправить», at 40% while there is nothing to send. What is typed goes to the general chat or to the open project; a key typed here goes into the key field
 * that waits for it. What is said goes by the dock's microphone into the same place (chat/state.ts `talkAt`,
 * voice/speak.ts). Files come by «+» (the system's window), a paste, or a drop; they stand as chips over the line.
 *
 * With `task` the words go into that task, with `about` they are about a result, with `timer` about a regular task
 * (docs/plans/task-threads.md, sections 1, 9 and 10); `named` is the result's name for the bubble, `words` are the line's own. A chat and its task may stand side by
 * side: a call and a drop belong to the line opened or touched last.
 */
export function TalkLine({
    thread,
    task,
    about,
    timer,
    named,
    title,
    words: own,
    over,
    wrap,
    marks,
    onSent,
}: {
    thread?: string;
    task?: string;
    about?: TalkAt['about'];
    timer?: string;
    named?: Pick<AboutView, 'title' | 'kind'>;
    title?: string;
    words?: { placeholder: string; label: string };
    /** What stands over the line besides its files: ideas, the place shown. */
    over?: ComponentChildren;
    /** The words as they go to the chat: a page about one thing names it. Such a line starts no call. */
    wrap?: (words: string) => string;
    /** The marks of the thing it stands under (screens/marks.tsx). */
    marks?: LineMarks;
    /** What was sent, by its key in `usePending`. */
    onSent?: (key: number) => void;
}) {
    const t = tr.chat;
    const at: TalkAt = { thread, task, about, timer };
    const key = placeKey(at);
    const { here, touch } = useTalkAt(at);
    const making = usePending({ thread, task }).filter((item) => item.state === 'going' && (!about || item.about?.result === about.result));
    const [text, setText] = useState(() => typed.get(key) ?? '');
    const fill = marks?.fill;
    useEffect(() => void (fill || (text ? typed.set(key, text) : typed.delete(key))), [key, text]);
    const [note, setNote] = useState<string | null>(null);
    const [hint, setHint] = useState<string | null>(null);
    const input = useRef<HTMLTextAreaElement>(null);
    const picker = useRef<HTMLInputElement>(null);
    const chips = useChips(key);
    const call = useCall();
    const talk = useTalk();
    useCallInLine();
    // A call that could not listen says why under the line.
    useEffect(() => {
        if (here && !call.on && call.problem) setNote(call.problem);
    }, [here, call.on, call.problem]);
    // Dictation into the field (simpler-hub.md, decision 8): the card stands where the field was.
    const [dictation, setDictation] = useState<FieldDictationState | null>(null);
    const [finishing, setFinishing] = useState(false);
    // The microphone is one: leaving stops only a dictation of this very line.
    const dictates = useRef(false);
    useEffect(() => () => void (dictates.current && cancelFieldDictation()), []);
    const dictate = () => {
        setFinishing(false);
        setDictation({ phase: 'starting', level: 0, text: '', pending: 0 });
        dictates.current = true;
        void startFieldDictation(setDictation, () => {
            dictates.current = false;
            setDictation(null);
        });
    };
    const dropDictation = () => {
        dictates.current = false;
        cancelFieldDictation();
        setDictation(null);
        input.current?.focus();
    };
    /** «Готово» puts the words into the field after what is there; «Отправить» sends field and words at once. */
    const endDictation = async (sendNow: boolean) => {
        setFinishing(true);
        const said = await finishFieldDictation();
        dictates.current = false;
        setDictation(null);
        setFinishing(false);
        const value = [text.trim(), said].filter(Boolean).join(' ');
        if (sendNow && value) return send(value);
        setText(value);
        input.current?.focus();
    };
    // The words of a mark that is changed take the field; what stood there comes back after.
    const aside = useRef<string | null>(null);
    useEffect(() => {
        if (fill) {
            aside.current ??= text;
            setText(fill.text);
            if (!onPhone()) input.current?.focus();
        } else if (aside.current !== null) {
            setText(aside.current);
            aside.current = null;
        }
        setNote(null);
    }, [fill?.key]);
    // On a phone the keyboard would cover the place that was just shown.
    useEffect(() => {
        if (marks?.place && !onPhone()) input.current?.focus({ preventScroll: true });
    }, [marks?.place]);
    const add = (files: File[]) => setNote(addFiles(key, files));
    useEffect(readyToPick, []);
    const pick = () => {
        pickFiles(key, () => picker.current?.click())
            .then(setNote)
            .catch((error) => setNote(problemOf(error)));
    };
    useEffect(() => {
        if (!here) return;
        return onDropped((ids) => {
            addDropped(key, ids)
                .then(setNote)
                .catch((error) => setNote(problemOf(error)));
            input.current?.focus();
        });
    }, [here, key]);
    useEffect(() => {
        input.current?.setAttribute('enterkeyhint', 'send');
        const box: TalkBox = {
            fill: (value) => {
                setText(value);
                input.current?.focus();
            },
            ask: (asked) => {
                setHint(asked);
                input.current?.focus();
            },
        };
        talkBoxes.set(key, box);
        return () => void (talkBoxes.get(key) === box && talkBoxes.delete(key));
    }, [key]);
    const held = chips.filter((chip) => chip.held);
    const ready = (text.trim().length > 0 || held.length > 0) && chipsReady(key);
    const send = (words?: string) => {
        const value = (words ?? text).trim();
        // While marks are made the words go into their list, and nothing is sent.
        if (marks?.on) {
            if (!value) return;
            const problem = marks.take(value);
            setNote(problem);
            if (!problem) setText('');
            return;
        }
        if (!ready) {
            if (chips.some(waiting)) setNote(chips.some((chip) => chip.part !== undefined) ? t.filesGoing : t.filesAsk);
            return;
        }
        if (value && held.length === 0 && intoKeyField(value)) {
            setText('');
            setHint(null);
            setNote(t.keyInLine);
            return;
        }
        setText('');
        setHint(null);
        setNote(null);
        const sent = sendLine(wrap && value ? wrap(value) : value, at, { taken: takeChips(key), named, typed: value });
        onSent?.(sent);
    };
    /** «Стоп»: words that got no answer come back into the field, unless a task had begun by them. */
    const stop = (item: Pending) => {
        const back = stopAnswer(item.key);
        if (!onPhone()) input.current?.focus();
        if (!back) return;
        setText(back.text);
        if (back.files.length > 0) add(back.files);
        void back.begun.then((begun) => begun && setText((now) => (now === back.text ? '' : now)));
    };
    const cloud = held.some((chip) => chip.held!.cloud);
    const empty = text.trim().length === 0 && held.length === 0;
    const stopping = useStopping(making[making.length - 1], empty);
    const clear = () => setText('');
    const basket = marks ? marks.bar?.(text, clear) : !wrap && !timer && !about && <WaitingMarks at={at} words={text} clear={clear} onSent={onSent} />;
    return (
        <Line
            shape="pill"
            ringed={marks?.on}
            label={own?.label ?? (title ? t.lineProjectLabel(title) : t.lineLabel)}
            onDropFiles={add}
            onUse={touch}
            over={here && talk.on && <CallStage call={talk} />}
            beside={
                here &&
                talk.on && (
                    <>
                        {!talk.phrase && <CallMute call={talk} />}
                        <CallEnd call={talk} />
                    </>
                )
            }
            chips={
                (chips.length > 0 || over || basket) && (
                    <>
                        {basket}
                        {over}
                        {chips.map((chip) => (
                            <FileChip key={chip.key} chip={chip} place={key} />
                        ))}
                        {cloud && <p class="k-small k-chat-line-cloud">{t.filesCloud}</p>}
                    </>
                )
            }
            files={
                note && (
                    <p class="k-small k-chat-line-note" role="status">
                        {note}
                    </p>
                )
            }
        >
            {dictation ? (
                <DictationCard before={text} state={dictation} finishing={finishing} onCancel={dropDictation} onDone={() => void endDictation(false)} onSend={() => void endDictation(true)} />
            ) : (
                <>
                    {marks?.on ? marks.lead : <IconButton label={t.attach} icon={KPlus} kind="plain" onClick={pick} />}
                    <input
                        ref={picker}
                        type="file"
                        multiple
                        hidden
                        onChange={(event) => {
                            const node = event.currentTarget;
                            add([...(node.files ?? [])]);
                            node.value = '';
                        }}
                    />
                    <LineInput
                        inputRef={input}
                        value={text}
                        onInput={(value) => {
                            if (marks?.on && value && !text) marks.typing();
                            setText(value);
                        }}
                        onEnter={() => send()}
                        onPasteFiles={add}
                        placeholder={marks?.on ? marks.placeholder : hint ?? own?.placeholder ?? (title ? t.projectPlaceholder(title) : t.placeholder(assistant()))}
                        label={marks?.on ? marks.label : (own?.label ?? (title ? t.projectMessage(title) : t.message))}
                    />
                    {/* While a call goes on its microphone is the only one: the line stays for typing. */}
                    {!call.on && <LineVoiceButtons empty={empty && !wrap && !stopping && !marks?.on} onDictate={dictate} at={at} />}
                    {stopping ? (
                        <button type="button" class="k-send is-stop" aria-label={t.stop} title={t.stop} aria-disabled={!stopping.item || undefined} onClick={() => stopping.press(stop)}>
                            <KStop size={18} />
                        </button>
                    ) : (
                        !empty && (
                            <button type="button" class="k-send" aria-label={marks?.on ? tr.marks.toList : t.send} title={marks?.on ? tr.marks.toList : undefined} aria-disabled={(marks?.on ? !text.trim() : !ready) || undefined} onClick={() => send()}>
                                {marks?.on ? <KCheck size={18} /> : <KSend size={18} />}
                            </button>
                        )
                    )}
                </>
            )}
        </Line>
    );
}

/** A press this soon after the buttons changed places was meant for the one before. */
const SAME_PRESS_MS = 500;

/**
 * «Стоп» stands where «Отправить» stood while an answer is made and the field is empty. A second quick press on
 * «Отправить» does not stop the answer it has just asked for, and «Стоп» stays for a moment after the answer, doing
 * nothing: a press that comes late does not begin a call or send the phrase again.
 */
function useStopping(making: Pending | undefined, empty: boolean): { item?: Pending; press: (stop: (item: Pending) => void) => void } | null {
    const [, draw] = useState(0);
    const [pressed, setPressed] = useState(0);
    const last = useRef<{ key: number; until: number } | null>(null);
    const pressedAt = useRef(0);
    const key = making?.key;
    const before = useRef(key);
    if (before.current !== key) {
        if (before.current !== undefined && key === undefined) last.current = { key: before.current, until: Date.now() + SAME_PRESS_MS };
        before.current = key;
    }
    const lingers = making === undefined && last.current !== null && Date.now() < last.current.until;
    useEffect(() => {
        if (!lingers) return;
        const timer = window.setTimeout(() => draw((count) => count + 1), SAME_PRESS_MS + 20);
        return () => window.clearTimeout(timer);
    }, [lingers]);
    if (!(making ? empty : lingers && (empty || pressed === last.current?.key))) return null;
    return {
        item: making,
        press: (stop) => {
            const now = Date.now();
            if (!making || now - making.at < SAME_PRESS_MS || now - pressedAt.current < SAME_PRESS_MS) return;
            pressedAt.current = now;
            setPressed(making.key);
            stop(making);
        },
    };
}

/** One file over the line: its thumbnail, a cross, and the question for a file of a closed home folder. */
export function FileChip({ chip, place }: { chip: FileChipView; place: string }) {
    const t = tr.chat;
    const id = chip.held?.id;
    const picture = chip.local ?? (id && chip.kind === 'picture' ? () => fetchHeldPreview(id) : undefined);
    const pictureNote = chip.held?.sees ? t.pictureSeen : t.pictureUnseen;
    const note =
        chip.error ?? (chip.answer === 'keep' ? t.fileKept : chip.kind === 'picture' && chip.held ? pictureNote : undefined);
    return (
        <div class={`k-chat-chip${chip.error ? ' is-failed' : ''}`}>
            <FileThumb name={chip.name} size={chip.size} kind={chip.kind} picture={picture} part={chip.part} note={note}>
                <IconButton label={t.removeFile(chip.name)} icon={KClose} kind="plain" size={14} class="k-chat-chip-x" onClick={() => removeChip(place, chip.key)} />
            </FileThumb>
            {chip.held?.ask && !chip.answer && (
                <div class="k-chat-chip-ask" role="group" aria-label={t.giveFile}>
                    <span>{t.giveFile}</span>
                    <Button kind="dark" size="sm" onClick={() => answerChip(place, chip.key, true)}>
                        {t.giveYes}
                    </Button>
                    <Button size="sm" onClick={() => answerChip(place, chip.key, false)}>
                        {t.giveNo}
                    </Button>
                </div>
            )}
        </div>
    );
}
