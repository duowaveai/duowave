// «Чат» (docs/plans/own-agent/home-agent.md, этап 6; docs/plans/one-interface.md, stage 3; boards `Main`, `PhChat`,
// `PcFace`): one general talk. In it, by time, everything said to a speaker or the computer, typed here or in
// Telegram, the character's answers and the cards of works: the same as «Работы» in the character's panel and on the
// phone (`card_of` of the client protocol). The last line of a work draws its whole card, earlier ones fold into a
// row; a thing of the workshop stands live on the dotted ground with «Поставить на стол · Примерить · Поправить», a
// key it waits for is a field: the key goes straight to the secrets. At the bottom the line «Напишите или скажите…»;
// the microphone is the dock's. How many things wait and run says the face on top. The character's panel stands on
// the right when it is open, the try-on of a widget too. A project has the same talk (screens/projects.tsx).

import { Fragment, type ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { ChatCardView, ChatDraft, ChatFileView, ChatLineView, ChatOfferItem, ChatPageView, ClientCardView, DispatchAnswer, DraftView, ShownCardView, ThreadView, api, can, fetchFolderPreview, fetchHeldPreview, problemOf } from '../api';
import { CardView, drawable, type CardData } from '../cards/card';
import { intoKeyField, noteTalkChange, offerKeyField, onPhone, talkThread, useNarrow, useTalkVersion } from '../chat/state';
import { Pending, sendLine, usePending } from '../chat/send';
import { addDropped, addFiles, answerChip, chipsReady, onDropped, removeChip, takeChips, useChips, waiting, type Chip as FileChipView } from '../chat/attach';
import { FileThumb } from '../kit/file-thumb';
import { closeFace } from '../face/state';
import { locale, tr } from '../i18n';
import { Aside, Line, LineInput } from '../kit/frame';
import { KCheck, KClose, KComputer, KMic, KPhone, KPlus, KSend, KSpeaker, type KIconProps } from '../kit/icons';
import { Button, CardActions, CardHead, Card, Chip, IconButton, Input, Note, Progress, Stage, StatusDot, type ButtonKind } from '../kit/parts';
import { usePoll } from '../poll';
import { recordingSupport } from '../recorder';
import { usePanel } from '../shell/context';
import { dayTitle, timeAgo } from '../time';
import { micOn, onMic, toggleListening } from '../voice/mic';
import { useMicHold } from '../voice/phrases';
import { Example, faceWord } from './draft-tile';
import { CharacterMark } from '../face/mark';
import { McpView, McpViewGone } from '../mcp-view/view';
import { PinToDesk } from './pinned-card';
import '../kit/areas/chat.css';
// What is left of the old chat stylesheet styles other files (the former shell's places, «Сейчас»): see its header.
import '../ui/chat.css';

/** Пока дело идёт, разговор перечитывается: строка шага меняется. */
const GOING_MS = 4_000;
/** С этой ширины примерка открывается справа от разговора. */
export const PANE_WIDE = '(min-width: 1100px)';

export function useWide(query = PANE_WIDE): boolean {
    const [wide, setWide] = useState(() => matchMedia(query).matches);
    useEffect(() => {
        const list = matchMedia(query);
        const update = () => setWide(list.matches);
        update();
        list.addEventListener('change', update);
        return () => list.removeEventListener('change', update);
    }, [query]);
    return wide;
}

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

/**
 * The place «Чат»: the talk and the line under it. On the right, when open, the try-on of a widget. The character's
 * panel slides in over it (the shell draws it).
 */
export function ChatPlace() {
    const { main, problem, reread } = useThreads();
    const wide = useWide();
    const [fitting, setFitting] = useState<Fitting | null>(null);
    const pane = wide ? fitting : null;
    const fit = (next: Fitting) => {
        closeFace();
        setFitting(next);
    };
    const talk = (
        <div class="k-chat-talk">
            {main ? (
                <Conversation thread={main.id} onFit={wide ? fit : undefined} />
            ) : problem ? (
                <Problem text={problem} onRetry={reread} />
            ) : (
                <p class="k-chat-quiet k-sub">{tr.chat.loading}</p>
            )}
            <TalkLine />
        </div>
    );
    return (
        <Beside on={!!pane} pane={pane && <FittingPane fitting={pane} onClose={() => setFitting(null)} />}>
            {talk}
        </Beside>
    );
}

/**
 * A place with a pane on the right (the kit's `.k-with-aside`): the try-on of a widget. The talk keeps its
 * place in the tree when the pane comes and goes: it is not read again and keeps its scroll.
 */
export function Beside({ on, pane, children }: { on: boolean; pane: ComponentChildren; children: ComponentChildren }) {
    return (
        <div class={on ? 'k-with-aside' : 'k-chat-place'}>
            <div class={on ? 'k-with-aside-main' : 'k-chat-main'}>{children}</div>
            {on && pane}
        </div>
    );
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

/**
 * Разговор одного чата: страница строк и набранное, что шлюз ещё не записал. Новые строки — внизу, и разговор едет к
 * ним, если читали низ; «Показать раньше» берёт страницу старше. A project's talk is the same column as the chat's.
 */
export function Conversation({ thread, empty, onFit }: { thread: string; empty?: ComponentChildren; onFit?: (fitting: Fitting) => void }) {
    const t = tr.chat;
    const version = useTalkVersion();
    const [page, setPage] = useState<ChatPageView | null>(null);
    const [older, setOlder] = useState<ChatLineView[]>([]);
    const [more, setMore] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const scroller = useRef<HTMLDivElement>(null);
    const atBottom = useRef(true);
    const going = !!page?.lines.some((line) => line.card?.kind === 'work' && !line.card.folded && (line.card.card?.state === 'going' || line.card.card?.state === 'queued'));
    useEffect(() => {
        setPage(null);
        setOlder([]);
        setMore(false);
        atBottom.current = true;
    }, [thread]);
    const reread = usePoll({
        version,
        deps: [thread],
        every: going ? GOING_MS : 0,
        settle: 400,
        read: (signal) =>
            api
                .talkLines(thread, undefined, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setPage(next);
                    setMore((known) => (older.length > 0 ? known : next.more));
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    const pending = usePending(page?.thread.kind === 'project' ? thread : undefined);
    const lines = [...older.filter((line) => !page?.lines.some((known) => known.id === line.id)), ...(page?.lines ?? [])];
    // Набранное уходит, когда шлюз записал ту же фразу.
    const shown = pending.filter((item) => !lines.some((line) => line.who === 'person' && line.text === item.text && line.at >= item.at - 60_000));
    const loadOlder = () => {
        const first = lines[0];
        if (!first) return;
        api.talkLines(thread, first.id)
            .then((earlier) => {
                setOlder((known) => [...earlier.lines, ...known]);
                setMore(earlier.more);
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    // К низу — когда читали низ, и всегда после своей фразы.
    useLayoutEffect(() => {
        const box = scroller.current;
        if (box && atBottom.current) box.scrollTop = box.scrollHeight;
    }, [lines.length, shown.length, shown.map((item) => item.answer.length).join()]);
    useEffect(() => {
        if (pending.length > 0) atBottom.current = true;
    }, [pending.length]);
    // Карточка растёт и после прихода строк (живой виджет догружается): разговор, который читали внизу, остаётся у низа.
    const content = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const box = scroller.current;
        const inner = content.current;
        if (!box || !inner || typeof ResizeObserver === 'undefined') return;
        const keep = new ResizeObserver(() => {
            if (atBottom.current) box.scrollTop = box.scrollHeight;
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
        if (box.scrollHeight - box.scrollTop - box.clientHeight < 80) atBottom.current = true;
        else if (box.scrollTop < lastTop.current) atBottom.current = false;
        lastTop.current = box.scrollTop;
    };
    if (!page && problem) return <Problem text={problem} onRetry={reread} />;
    if (!page) return <p class="k-chat-quiet k-sub">{t.loading}</p>;
    return (
        <div class="k-chat-scroll" ref={scroller} onScroll={onScroll}>
            <div class="k-chat-lines" role="log" aria-live="polite" ref={content}>
                {more && (
                    <div class="k-chat-older">
                        <Button size="sm" onClick={loadOlder}>
                            {t.older}
                        </Button>
                    </div>
                )}
                {!page.kept && <Note>{t.notKept}</Note>}
                {lines.length === 0 && shown.length === 0 && (empty ?? <EmptyChat />)}
                {lines.map((line, at) => (
                    <Fragment key={line.id}>
                        {dayOf(line.at) !== (at > 0 ? dayOf(lines[at - 1].at) : null) && line.card?.kind !== 'day' && <DayMark at={line.at} />}
                        <Said line={line} thread={thread} project={page.thread.kind === 'project' ? thread : undefined} onFit={onFit} />
                    </Fragment>
                ))}
                {shown.map((item) => (
                    <PendingLines key={`p${item.key}`} item={item} />
                ))}
            </div>
        </div>
    );
}

/** Пустой общий чат: что можно сказать. A phrase put into the line with one press. */
function EmptyChat() {
    const t = tr.chat;
    const demos = tr.onbTry.demos;
    const phrases = [demos.widget.phrase, demos.search.phrase, demos.memory.phrase];
    return (
        <div class="k-chat-empty">
            <p class="k-text">{t.empty}</p>
            <p class="k-sub">{t.emptyTry}</p>
            <CardActions>
                {phrases.map((phrase) => (
                    <Button key={phrase} size="sm" onClick={() => talkBox.fill?.(phrase)}>
                        «{phrase}»
                    </Button>
                ))}
            </CardActions>
        </div>
    );
}

const dayOf = (at: number): string => new Date(at).toDateString();

/** «Сегодня», «Вчера», «17 ноября». */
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

/** Где сказано: «Кухня», «Telegram», «Компьютер», «Телефон». */
function whereOf(line: ChatLineView): { where: string; Icon: (props: KIconProps) => preact.JSX.Element } {
    const t = tr.chat;
    switch (line.channel) {
        case 'speaker':
            return { where: line.place ?? t.speaker, Icon: KSpeaker };
        case 'phone':
            return { where: t.phone, Icon: KPhone };
        case 'telegram':
            return { where: t.telegram, Icon: KPlane };
        default:
            return { where: t.computer, Icon: line.channel === 'computer' ? KComputer : KMic };
    }
}

/** The person's phrase: a grey bubble on the right, the message's files under it, where and when it was said last. */
function Person({ text, from, pending, files }: { text: string; from: ComponentChildren; pending?: boolean; files?: ComponentChildren }) {
    return (
        <div class={`k-chat-person${pending ? ' is-pending' : ''}`}>
            {text && <p class="k-chat-bubble">{text}</p>}
            {files && <div class="k-chat-sent-files">{files}</div>}
            <span class="k-chat-from">{from}</span>
        </div>
    );
}

/** The character's words at its small mark; a work's card under them. */
function Character({
    text,
    live,
    tone,
    mark = true,
    children,
}: {
    text?: string;
    live?: boolean;
    tone?: 'quiet' | 'error';
    /** No mark: the line goes on from the answer above it (a tool's window under the answer). */
    mark?: boolean;
    children?: ComponentChildren;
}) {
    return (
        <div class="k-chat-char">
            {mark && <CharacterMark size={24} live={live} />}
            {text && <p class={`k-chat-char-text${tone ? ` is-${tone}` : ''}`}>{text}</p>}
            {children && <div class="k-chat-char-card">{children}</div>}
        </div>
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
 * One line of the talk. `project` — the project whose talk it is (none — the general chat): a window's words go there.
 */
function Said({ line, thread, project, onFit }: { line: ChatLineView; thread: string; project?: string; onFit?: (fitting: Fitting) => void }) {
    if (line.card?.kind === 'day') return <DayLine day={line.card.day} text={line.text} />;
    if (line.who === 'system') {
        if (line.card?.kind === 'key') return <Folded title={tr.chat.keySaved(line.card.title)} />;
        return <p class="k-chat-system">{line.text}</p>;
    }
    if (line.who === 'person') {
        const { where, Icon } = whereOf(line);
        return (
            <Person
                text={line.text}
                files={line.card?.kind === 'files' && line.card.files.length > 0 && <SentFiles files={line.card.files} />}
                from={
                    <>
                        <Icon size={14} />
                        {line.by ? `${line.by} · ` : ''}
                        {tr.chat.saidAt(where, timeOf(line.at))}
                    </>
                }
            />
        );
    }
    if (line.card?.kind === 'view') {
        // A tool's window under the answer (docs/plans/mcp-apps.md, stage 2): its words go into this talk, as typed.
        const view = line.card;
        return (
            <Character mark={false}>
                <McpView id={view.view} alive={view.alive} text={view.text} server={view.server} tool={view.tool} onPhrase={(phrase) => sendLine(phrase, project)} />
            </Character>
        );
    }
    if (line.card?.kind === 'result') {
        // A one-time look under the answer (Thinking's `show_card`): the kit draws it, and no app stands behind it.
        const card = line.card;
        return (
            <Character mark={false} text={card.text || line.text || undefined}>
                <ResultCard title={card.title} parts={card.parts} />
            </Character>
        );
    }
    if (line.card?.kind === 'outbox') {
        const card = line.card;
        const marked = card.quiet || !!card.card?.wish || !!card.card?.ask;
        return <Character text={outboxText(card, line.text)}>{marked && <OutboxMarks card={card} />}</Character>;
    }
    if (line.card?.kind === 'offers') {
        // An answered card is one line: the greeting above it has done its work.
        return (
            <Character text={line.card.answer ? undefined : line.text}>
                <OffersCard line={line} card={line.card} />
            </Character>
        );
    }
    return (
        <Character text={line.text}>
            {line.card?.kind === 'work' && <WorkCard card={line.card} thread={thread} project={project} at={line.at} onFit={onFit} />}
        </Character>
    );
}

/** Набранная фраза и растущий ответ, пока шлюз их не записал. */
function PendingLines({ item }: { item: Pending }) {
    const phone = onPhone();
    const Icon = phone ? KPhone : KComputer;
    return (
        <>
            <Person
                pending
                text={item.text}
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
                from={
                    <>
                        <Icon size={14} />
                        {tr.chat.saidAt(phone ? tr.chat.phone : tr.chat.computer, timeOf(item.at))}
                    </>
                }
            />
            <Character
                live={item.state === 'going'}
                text={item.state === 'failed' ? tr.chat.failed(item.error ?? '') : item.answer || tr.chat.thinking}
                tone={item.state === 'failed' ? 'error' : item.answer ? undefined : 'quiet'}
            />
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

// ─── A one-time look ─────────────────────────────────────────

/** Nothing to call: a result card has no app behind it, so its taps do nothing. */
const noTap = (): void => undefined;

/** Thinking's result card in the chat (docs/plans/widgets-apps.md, §4, `card`): the kit's parts, nothing installed. */
function ResultCard({ title, parts }: { title?: string; parts: CardData }) {
    if (!title && !drawable(parts)) return null;
    return (
        <Card label={title}>
            {title && <CardHead title={title} />}
            {drawable(parts) && <CardView app="client" card={parts} tap={noTap} />}
        </Card>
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
    const ask = card.card?.ask;
    if (ask) {
        if (reaction?.startsWith('answer:')) {
            const answer = reaction.slice('answer:'.length);
            // A question about making a desk, an app or a service: the Workshop makes it, nothing is handed over.
            if (card.card?.shape) return <Folded title={answer === 'yes' ? t.shapeGiven : answer === 'always' ? t.shapeAlwaysGiven : t.shapeKept} />;
            return <Folded title={answer === 'yes' ? t.askGiven : answer === 'always' ? t.askAlwaysGiven : t.askKept} />;
        }
        const answer = (given: DispatchAnswer) => () => run(() => api.answerDispatch(ask, given), `answer:${given}`);
        return (
            <>
                <CardActions>
                    <Button kind="dark" size="sm" busy={busy} disabled={busy} onClick={answer('yes')}>
                        {t.askYes}
                    </Button>
                    <Button kind="plain" size="sm" disabled={busy} onClick={answer('no')}>
                        {t.askNo}
                    </Button>
                    <Button kind="plain" size="sm" disabled={busy} onClick={answer('always')}>
                        {t.askAlways}
                    </Button>
                </CardActions>
                {said}
            </>
        );
    }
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
        sendLine(item.phrase, item.threadTitle ? item.thread : undefined);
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

// ─── Карточка дела ───────────────────────────────────────────

type WorkCardView = Extract<ChatCardView, { kind: 'work' }>;
type CardButton = NonNullable<CardData['buttons']>[number];

function stateWords(state?: string): string {
    const t = tr.chat;
    switch (state) {
        case 'asking':
            return t.stateAsking;
        case 'going':
            return t.stateGoing;
        case 'queued':
            return t.stateQueued;
        case 'failed':
            return t.stateFailed;
        default:
            return t.stateDone;
    }
}

/** Свёрнутая строка: каким дело было тогда. */
function foldedWords(card: WorkCardView): string {
    const t = tr.chat;
    if (!card.title) return t.foldedGone;
    if (card.draft || card.then === 'ready') return t.foldedOld;
    switch (card.then) {
        case 'working':
        case 'queued':
            return t.foldedWorking;
        case 'failed':
        case 'interrupted':
            return t.foldedFailed;
        case 'stopped':
            return t.foldedStopped;
        default:
            return t.foldedDone;
    }
}

/** How long a work goes: «меньше минуты», «2 мин», «1 ч 5 мин». */
function ranFor(ms: number): string {
    const minutes = Math.floor(Math.max(0, ms) / 60_000);
    return minutes < 60 ? tr.chat.ranMinutes(minutes) : tr.chat.ranHours(Math.floor(minutes / 60), minutes % 60);
}

/** The clock of a running work: once in 15 s is enough for minutes. */
function useTick(on: boolean): number {
    const [now, setNow] = useState(Date.now);
    useEffect(() => {
        if (!on) return;
        setNow(Date.now());
        const timer = window.setInterval(() => setNow(Date.now()), 15_000);
        return () => window.clearInterval(timer);
    }, [on]);
    return now;
}

function useListening(): boolean {
    const [on, setOn] = useState(micOn);
    useEffect(() => onMic(setOn), []);
    return on;
}

const answerOf = (button: CardButton): string | undefined => (button.with as { answer?: string } | undefined)?.answer;

/** Rows that are only words (a result, the brief of a work): read as the card's text. */
const plainRows = (rows: CardData['rows']): boolean => !!rows?.length && rows.every((row) => !row.value && !row.time && !row.delta && !row.mark && !row.tap);

/**
 * The card of a work in the talk (boards `Main`, `PcProjects`, `PcQuestions`): a work that goes has its step, its time,
 * «Стоп» and a line of progress; a question has its words, the answers and «Ответить голосом»; a widget stands on the
 * dotted ground with «Поставить на стол · Примерить · Поправить»; a result says «готово». The main button is dark.
 */
function WorkCard({
    card,
    thread,
    project,
    at,
    onFit,
}: {
    card: WorkCardView;
    thread: string;
    project?: string;
    at: number;
    onFit?: (fitting: Fitting) => void;
}) {
    const t = tr.chat;
    const panel = usePanel();
    const small = useNarrow();
    const listening = useListening();
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const item: ClientCardView | undefined = card.card;
    const state = item?.state;
    const going = state === 'going' || state === 'queued';
    const now = useTick(state === 'going' && !small);
    if (card.folded || !item) return <Folded title={card.title || t.foldedGone} label={card.title ? foldedWords(card) : undefined} />;
    // The thing as it is now, not as the work left it: deleted, or taken off the desk (07.12, variant А).
    if (card.placed === 'gone' && !going) return <Folded title={item.title} label={t.thingRemoved} />;
    if (card.placed === 'draft' && state === 'done') return <OffDesk work={card.work} title={item.title} />;
    const parts = item.card as CardData;
    const draft = card.draft && card.draft.stage !== 'working' ? card.draft : null;
    const keys = card.draft?.keys ?? [];
    const tap = (fn: string, input?: unknown) => {
        // «Примерить» на широком экране — справа от разговора, не окном.
        const answer = (input as { answer?: string } | undefined)?.answer;
        if (card.draft && onFit && fn === 'answer' && answer === 'fit') return onFit({ draft: card.draft, work: card.work, title: item.title });
        setBusy(true);
        setSaid(null);
        api.clientTap(item.id, fn, input)
            .then((tapped) => {
                if (tapped.open === 'panel') panel.go('works', card.work);
                if (tapped.said) setSaid(tapped.said);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const press = (button: CardButton) => tap(button.tap, button.with ?? {});
    const all = parts.buttons ?? [];
    // «Стоп» of a running work stands in the card's head (the row's verb says it short).
    const stop = going ? (item.verb?.tap === 'stop' ? (item.verb as CardButton) : all.find((button) => button.tap === 'stop')) : undefined;
    // «Весь ответ» opens the work's page: a small underlined line under the card, not a button (hand check 05.12).
    const links = all.filter((button) => button.tap === 'panel');
    const buttons = all.filter((button) => !(stop && button.tap === 'stop') && button.tap !== 'panel');
    // A widget ready on the try-on: the board's three, in the board's words.
    const ready = !!draft && state === 'asking' && buttons.some((button) => answerOf(button) === 'fit');
    // The answers of a question stand in one row with «Ответить голосом», as on the board `PcQuestions`.
    const choice = state === 'asking' ? parts.choice : undefined;
    // What the card's own parts still draw below: a field, a picture, rows with values.
    const textRows = plainRows(parts.rows) ? parts.rows! : [];
    const rest: CardData = {
        ...parts,
        cap: undefined,
        buttons: undefined,
        choice: choice ? undefined : parts.choice,
        rows: textRows.length ? undefined : parts.rows,
        progress: going ? undefined : parts.progress,
    };
    const head =
        state === 'asking' ? (
            draft ? (
                <Chip>{faceWordOf(draft.face)}</Chip>
            ) : (
                <span class="k-chat-time">{timeAgo(new Date(item.updatedAt).toISOString())}</span>
            )
        ) : going ? (
            <>
                {/* How long it goes: on a phone the head keeps «Стоп» in its row instead (board `PhChat`). */}
                {state === 'going' && !small && <span class="k-chat-time">{ranFor(now - at)}</span>}
                {stop && (
                    <Button disabled={busy} onClick={() => press(stop)}>
                        {stop.text}
                    </Button>
                )}
            </>
        ) : (
            <Chip tone={state === 'failed' ? 'warn' : 'ok'}>
                <StatusDot tone={state === 'failed' ? 'warn' : 'ok'} />
                {stateWords(state)}
            </Chip>
        );
    // The question waits in the line; on a phone it is short, so it fits the field.
    const fix = () => talkBox.ask?.(small ? t.fixHintShort : t.fixHint(item.title));
    const dark = keys.length === 0;
    // A question can be answered by voice where this panel has a microphone (board `PcQuestions`).
    const voice = state === 'asking' && !draft && recordingSupport().ok;
    return (
        <Card label={t.cardLabel(item.title, stateWords(state))} class={ready ? 'k-chat-ready' : undefined}>
            <CardHead title={item.title} sub={going && parts.cap ? <span class="k-chat-step">{parts.cap}</span> : undefined} end={head} />
            {state === 'going' && (
                <Progress value={parts.progress ? Math.min(1, Math.max(0, parts.progress.value)) * 100 : undefined} busy={!parts.progress} label={t.progressLabel(item.title)} />
            )}
            {!going && !draft && parts.cap && <p class="k-chat-text">{parts.cap}</p>}
            {textRows.map((row, index) => (
                <p key={index} class={going ? 'k-sub' : 'k-chat-text'}>
                    {row.text}
                </p>
            ))}
            {item.shown && <ShownCard shown={item.shown} tap={tap} busy={busy} project={project} item={item} />}
            {draft && <DraftStage draft={draft} title={item.title} />}
            {drawable(rest) ? <CardView app="client" card={rest} tap={tap} busy={busy} /> : parts.empty && <p class="k-sub">{parts.empty}</p>}
            {keys.map((need) => (
                <KeyField key={need.key} thread={thread} draft={card.draft!.id} need={need} />
            ))}
            {ready ? (
                <CardActions>
                    {buttons.map((button) => {
                        const answer = answerOf(button);
                        if (answer === 'yes')
                            return (
                                <Button key="yes" kind={dark ? 'dark' : 'plain'} disabled={busy} onClick={() => press(button)}>
                                    {draft!.face === 'widget' ? t.toDesk : button.text}
                                </Button>
                            );
                        // On a phone the widget stands in the card already: «Примерить» and «Не сейчас» stay in the
                        // character's panel («Ждёт вас»), as on the board `PhChat`.
                        if (answer === 'fit')
                            return small ? null : (
                                <Button key="fit" disabled={busy} onClick={() => press(button)}>
                                    {t.tryOn}
                                </Button>
                            );
                        if (answer === 'no') return null;
                        return (
                            <Button key={button.text} disabled={busy} onClick={() => press(button)}>
                                {button.text}
                            </Button>
                        );
                    })}
                    <Button kind={small ? 'plain' : 'outline'} onClick={fix}>
                        {t.fix}
                    </Button>
                </CardActions>
            ) : (
                (buttons.length > 0 || !!choice || voice) && (
                    <CardActions>
                        {buttons.map((button, index) => (
                            <Button key={index} kind={index === 0 && dark ? ('dark' as ButtonKind) : 'plain'} disabled={busy} onClick={() => press(button)}>
                                {button.text}
                            </Button>
                        ))}
                        {choice?.options.slice(0, 8).map((option) => (
                            <Button key={`c${option.id}`} disabled={busy} onClick={() => tap(choice.tap, { id: option.id })}>
                                {option.text}
                            </Button>
                        ))}
                        {voice && (
                            <Button kind="outline" icon={<KMic size={16} />} aria-pressed={listening} onClick={toggleListening}>
                                {t.answerByVoice}
                            </Button>
                        )}
                    </CardActions>
                )
            )}
            {links.map((link) => (
                <button key={link.text} type="button" class="k-link k-small k-link-button" disabled={busy} onClick={() => press(link)}>
                    {link.text}
                </button>
            ))}
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
        </Card>
    );
}

/**
 * An agent's card under its work's phrase (docs/plans/own-agent/result-cards.md): what it found, as things, numbers or
 * a file, in the card's parts. A button sends the agent its words. Once replied to, the card folds into a line with a
 * tick and the reply's words. A server's window at the work (docs/plans/mcp-apps.md) stands in place of the parts while
 * it is open, and its words go to the agent. Once the window is gone: the tool's words and «Окно закрыто».
 */
function ShownCard({
    shown,
    tap,
    busy,
    project,
    item,
}: {
    shown: ShownCardView;
    tap: (fn: string, input?: unknown) => void;
    busy: boolean;
    project?: string;
    item: ClientCardView;
}) {
    if (shown.replied) return <Folded title={shown.replied} label={shown.title} />;
    // «Поставить на стол» (docs/plans/widgets-apps.md, §9): the card's parts as they are now, with the agent's id. Not
    // for a server's window: it is not the kit's parts.
    const agent = item.from.system;
    const pinnable = !!agent && !shown.view && !shown.text && drawable(shown.parts as CardData);
    return (
        <>
            {shown.title && (
                <p class="k-chat-text">
                    <b>{shown.title}</b>
                </p>
            )}
            {shown.view ? (
                <McpView id={shown.view} text={shown.text} flat onPhrase={(phrase) => sendLine(phrase, project)} onSent={() => noteTalkChange('talk.changed')} />
            ) : shown.text ? (
                <McpViewGone text={shown.text} flat />
            ) : (
                <CardView app="client" card={shown.parts as CardData} tap={tap} busy={busy} />
            )}
            {pinnable && (
                <PinToDesk
                    card={shown.parts}
                    title={shown.title || item.title}
                    agent={agent}
                    work={item.from.kind === 'work' ? item.from.id : undefined}
                    project={project}
                />
            )}
        </>
    );
}

/**
 * A workshop thing taken off the desk (or never put there): one line, «Убрано со стола», and «Поставить снова». Its
 * draft waits in the workshop; putting it back goes the way «Поставить на стол» goes, the consent sheet included. A key
 * the app had went with it, so the card asks for it again once the app is back.
 */
function OffDesk({ work, title }: { work: string; title: string }) {
    const t = tr.chat;
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const putBack = () => {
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
        <div class="k-chat-off-desk">
            <div class="k-chat-folded">
                <span class="k-chat-folded-title">{title}</span>
                <span class="k-small">{t.offDesk}</span>
            </div>
            <CardActions>
                <Button busy={busy} onClick={putBack}>
                    {t.putBack}
                </Button>
            </CardActions>
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
        </div>
    );
}

/** The face of a workshop thing in words: «виджет», «навык», «игра», «тема». */
function faceWordOf(face: string): string {
    const t = tr.drafts;
    return face === 'game' ? t.faceGame : face === 'theme' ? t.faceTheme : face === 'skill' ? t.faceSkill : t.faceWidget;
}

/**
 * Вещь мастерской живым видом: как встанет на стол (пример, в сеть до «да» не ходит). On the dotted ground in a frame
 * of a widget (board `Main`); on a phone in a quiet grey box (board `PhChat`).
 */
function DraftStage({ draft, title, framed }: { draft: ChatDraft; title: string; framed?: boolean }) {
    const small = useNarrow();
    const [view, setView] = useState<DraftView | null>(null);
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
            <div class="k-chat-widget">
                <div class="k-chat-widget-head">
                    <span class="k-chat-widget-title">{view.title?.trim() || title}</span>
                    <span class="k-chat-widget-word">{faceWord(view)}</span>
                </div>
                <Example draft={view} />
            </div>
        </Stage>
    );
}

/** Поле ключа: ключ уходит прямо в хранилище секретов; пока поле в фокусе, микрофон выключен. */
function KeyField({ thread, draft, need }: { thread: string; draft: string; need: { key: string; title: string; description?: string } }) {
    const t = tr.chat;
    const [value, setValue] = useState('');
    const [focused, setFocused] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useMicHold(focused);
    // Ключ, набранный в строку внизу, встаёт сюда (risk «a key typed into the line»).
    useEffect(() => {
        offerKeyField((typed) => setValue(typed));
        return () => offerKeyField(null);
    }, []);
    const save = () => {
        const key = value.trim();
        if (!key) return;
        setBusy(true);
        setProblem(null);
        api.saveChatKey(thread, draft, need.key, key)
            .then(() => {
                setValue('');
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <div class="k-chat-key">
            <div class="k-chat-key-head">
                <span class="k-chat-key-title">{t.keyTitle(need.title)}</span>
                <Chip tone="warn">{t.keyNeeded}</Chip>
            </div>
            {need.description && <p class="k-sub">{need.description}</p>}
            <form
                class="k-chat-key-row"
                onSubmit={(event) => {
                    event.preventDefault();
                    save();
                }}
            >
                <Input
                    type="password"
                    autocomplete="off"
                    aria-label={t.keyTitle(need.title)}
                    placeholder={t.keyPlaceholder}
                    value={value}
                    onFocus={() => setFocused(true)}
                    onBlur={() => setFocused(false)}
                    onInput={(event) => setValue((event.target as HTMLInputElement).value)}
                />
                <Button kind="dark" type="submit" busy={busy} disabled={!value.trim()}>
                    {t.keySave}
                </Button>
            </form>
            <p class="k-small">{t.keyNote}</p>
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
const talkBox: { fill: ((text: string) => void) | null; ask: ((hint: string) => void) | null } = { fill: null, ask: null };

/**
 * The line «Напишите или скажите…» (board `Main`): «+» adds files (docs/plans/chat-attach.md), the field, the dark
 * «Отправить». What is typed goes to the general chat or to the open project; a key typed here goes into the key field
 * that waits for it. What is said goes by the dock's microphone into the same chat (chat/state.ts `talkThread`,
 * voice/speak.ts). Files come by «+» (the system's window), a paste, or a drop; they stand as chips over the line.
 */
export function TalkLine({ thread, title }: { thread?: string; title?: string; folder?: string }) {
    const t = tr.chat;
    // On a phone the field is narrow: the short words of the board `PhChat`, in a project too.
    const small = useNarrow();
    const [text, setText] = useState('');
    const [note, setNote] = useState<string | null>(null);
    const [hint, setHint] = useState<string | null>(null);
    const input = useRef<HTMLTextAreaElement>(null);
    const picker = useRef<HTMLInputElement>(null);
    const chips = useChips(thread);
    const add = (files: File[]) => setNote(addFiles(thread, files));
    useEffect(() => {
        onDropped((ids) => {
            addDropped(thread, ids)
                .then(setNote)
                .catch((error) => setNote(problemOf(error)));
            input.current?.focus();
        });
        return () => onDropped(null);
    }, [thread]);
    useEffect(() => {
        input.current?.setAttribute('enterkeyhint', 'send');
        talkBox.fill = (value) => {
            setText(value);
            input.current?.focus();
        };
        talkBox.ask = (asked) => {
            setHint(asked);
            input.current?.focus();
        };
        return () => {
            talkBox.fill = null;
            talkBox.ask = null;
        };
    }, []);
    // The field grows with the words and shrinks back when they are sent.
    useLayoutEffect(() => {
        const node = input.current;
        if (!node) return;
        node.style.height = 'auto';
        node.style.height = `${Math.min(node.scrollHeight, 200)}px`;
    }, [text]);
    const held = chips.filter((chip) => chip.held);
    const ready = (text.trim().length > 0 || held.length > 0) && chipsReady(thread);
    const send = () => {
        const value = text.trim();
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
        sendLine(value, thread ?? talkThread(), takeChips(thread));
    };
    const cloud = held.some((chip) => chip.held!.cloud);
    return (
        <Line
            label={title ? t.lineProjectLabel(title) : t.lineLabel}
            onDropFiles={add}
            chips={
                chips.length > 0 && (
                    <>
                        {chips.map((chip) => (
                            <FileChip key={chip.key} chip={chip} thread={thread} />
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
            <IconButton label={t.attach} icon={KPlus} onClick={() => picker.current?.click()} />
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
                onInput={setText}
                onEnter={send}
                onPasteFiles={add}
                placeholder={hint ?? (title && !small ? t.projectPlaceholder : t.placeholder)}
                label={title ? t.projectMessage(title) : t.message}
            />
            <IconButton label={t.send} icon={KSend} kind={ready ? 'dark' : 'chip'} aria-disabled={!ready || undefined} onClick={send} />
        </Line>
    );
}

/** One file over the line: its thumbnail, a cross, and the question for a file of a closed home folder. */
function FileChip({ chip, thread }: { chip: FileChipView; thread?: string }) {
    const t = tr.chat;
    const id = chip.held?.id;
    const picture = chip.local ?? (id && chip.kind === 'picture' ? () => fetchHeldPreview(id) : undefined);
    const pictureNote = chip.held?.sees ? t.pictureSeen : t.pictureUnseen;
    const note =
        chip.error ?? (chip.answer === 'keep' ? t.fileKept : chip.kind === 'picture' && chip.held ? pictureNote : undefined);
    return (
        <div class={`k-chat-chip${chip.error ? ' is-failed' : ''}`}>
            <FileThumb name={chip.name} size={chip.size} kind={chip.kind} picture={picture} part={chip.part} note={note}>
                <IconButton label={t.removeFile(chip.name)} icon={KClose} kind="plain" size={14} class="k-chat-chip-x" onClick={() => removeChip(thread, chip.key)} />
            </FileThumb>
            {chip.held?.ask && !chip.answer && (
                <div class="k-chat-chip-ask" role="group" aria-label={t.giveFile}>
                    <span>{t.giveFile}</span>
                    <Button kind="dark" size="sm" onClick={() => answerChip(thread, chip.key, true)}>
                        {t.giveYes}
                    </Button>
                    <Button size="sm" onClick={() => answerChip(thread, chip.key, false)}>
                        {t.giveNo}
                    </Button>
                </div>
            )}
        </div>
    );
}
