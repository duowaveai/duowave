// The sheet that asks before a step that matters (docs/plans/landing-chat-tasks.md, §5–§8; boards 26–28 of the
// drawings): a line of its own in the work's chat. Its head is the hub's «{кто} хочет …», then what the step is about
// (the kit's parts at the inline size, or a command in mono), the total, what is paid from, «Подробнее» with what the
// hub itself knows, and two capsules: «Отклонить» and the dark yes. The yes's words are the hub's: «Разрешить» lets a
// step through, «Открыть» opens a file a work made. After the answer a capsule takes the buttons' place with the hub's
// first word and the agent's tail. A later line of the work folds the sheet into its head and its capsule; a tap
// unfolds it. On a wide window it stands in the talk, on a narrow one the newest waiting sheet is pinned above the line
// (screens/chat.tsx).

import { useRef, useState } from 'preact/hooks';

import { ChatSheetCard, WorkView, api, problemOf } from '../api';
import { openHomeFile } from '../cards/file-part';
import { PeekParts } from '../cards/line-card';
import { useSheetShown } from '../chat/asks-shown';
import { outcomeOf, type OutcomeView } from '../chat/lines';
import { noteTalkChange } from '../chat/state';
import { tr } from '../i18n';
import { openTaskInApp } from '../phone-app';
import { KCart, KCheck, KCommand, KFile, KFolder, KLetter, KShieldCheck, KTicket, KTrip, type KIcon } from '../kit/icons';

const ICONS: Record<NonNullable<ChatSheetCard['sheet']['icon']>, KIcon> = {
    ticket: KTicket,
    cart: KCart,
    trip: KTrip,
    file: KFile,
    letter: KLetter,
    command: KCommand,
};

/** What the person did here, before the chat is read again: the capsule shows it at once. */
type Done = { tone: OutcomeView['tone']; text: string; tail?: string };

/** The sheet of a work's question where the work itself is at hand: the projects board, the work's own page. */
export function sheetCardOf(work: WorkView, question: NonNullable<WorkView['question']>): ChatSheetCard | null {
    const raw = question.sheet as Partial<ChatSheetCard['sheet']> & { ask?: string; always?: boolean };
    if (!raw || typeof raw.head !== 'string') return null;
    return {
        kind: 'sheet',
        work: work.id,
        ask: typeof raw.ask === 'string' ? raw.ask : '',
        state: 'waiting',
        sheet: { ...raw, head: raw.head, yes: raw.yes === 'open' ? 'open' : 'allow', facts: Array.isArray(raw.facts) ? raw.facts : [] },
        folded: false,
        dangerous: !!question.dangerous,
        q: question.id,
        gives: work.gives,
        always: !!raw.always,
        later: !question.laterAt,
        asks: true,
    };
}

/** A work's question in one line, after the word that somebody waits: its sheet's head, else the question alone. Its `text` is said aloud. */
export const askLine = (question: NonNullable<WorkView['question']>): string =>
    typeof question.sheet?.head === 'string' ? question.sheet.head : (question.bare ?? question.text);

/** A command of more lines or signs than this is folded: its beginning stands there, the rest opens in place. */
const LONG_LINES = 12;
const LONG_SIGNS = 900;

/** `task`: whose sheet it is. The phone's app opens it when this page cannot give the yes itself. */
export function AskSheet({ card, task, pinned }: { card: ChatSheetCard; task?: string; pinned?: boolean }) {
    const t = tr.ask.sheet;
    const sheet = card.sheet;
    const [details, setDetails] = useState(false);
    const [unfolded, setUnfolded] = useState(false);
    const [whole, setWhole] = useState(false);
    const [busy, setBusy] = useState(false);
    const [done, setDone] = useState<Done | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const Icon = sheet.icon ? ICONS[sheet.icon] : sheet.yes === 'open' ? KFile : KShieldCheck;
    const waiting = card.state === 'waiting' && !done;
    const folded = card.folded && !unfolded;
    const outcome = done ?? capsuleOf(outcomeOf(card));
    const long = !!sheet.code && (sheet.code.length > LONG_SIGNS || sheet.code.split('\n').length > LONG_LINES);
    // A yes by voice to the most dangerous counts only while the question is seen whole (docs/plans/dangerous-yes.md).
    const place = useRef<HTMLElement>(null);
    useSheetShown(place, waiting && !folded && card.dangerous ? (card.q ?? null) : null, !sheet.cut && (!long || whole));
    // Where the home lets no such yes: it is said, and «Отклонить» stands alone. A page in the phone's app opens it there.
    const elsewhere = card.gives === 'elsewhere' || card.gives === 'unlock' || (card.gives === 'app' && !task);

    const answer = (send: () => Promise<unknown>, after: Done) => {
        setBusy(true);
        setProblem(null);
        send()
            .then(() => {
                setDone(after);
                setDetails(false);
                noteTalkChange('talk.changed');
            })
            .catch((error) => {
                setProblem(problemOf(error));
                // Another question may stand there by now, or the home lets no such yes from here any more.
                noteTalkChange('talk.changed');
            })
            .finally(() => setBusy(false));
    };
    const allow = () => {
        if (card.gives === 'app' && openTaskInApp(task)) return;
        answer(() => api.workAnswer(card.work, 'yes', card.q), { tone: 'ok', text: t.allowed });
    };
    const decline = () => answer(() => api.workAnswer(card.work, 'no', card.q), { tone: 'no', text: t.declined });
    const always = () => answer(() => api.workReply(card.work, { choice: 1 }, card.q), { tone: 'ok', text: t.allowed });
    // «Не сейчас» (docs/plans/projects-board.md, §4): the question stays, the work pauses if it can.
    const later = () => answer(() => api.workAnswer(card.work, 'later', card.q), { tone: 'quiet', text: t.putOff });
    const file = sheet.file;
    const open = () => {
        if (!file) return;
        setProblem(null);
        // As a card's file opens (cards/file-part.tsx): the computer's own program, or a picture in the viewer. Then the
        // yes tells the hub it was opened: the capsule says «Открыто», as the card's file does (one file view).
        openHomeFile(file.path, sheet.head)
            .then((word) => answer(() => api.workAnswer(card.work, 'yes', card.q).catch(() => undefined), { tone: 'ok', text: word ?? tr.cards.fileOpened }))
            .catch((error: unknown) => setProblem(error instanceof Error ? error.message : problemOf(error)));
    };
    const keep = () => {
        if (!file) return;
        setBusy(true);
        setProblem(null);
        api.workKeepFile(card.work, file.path)
            .then((kept) => {
                // The card's file's words, by the copy's own name (cards/file-part.tsx).
                setDone({ tone: 'ok', text: tr.cards.fileSaved(kept.name ?? kept.saved.split('/').pop() ?? kept.saved) });
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };

    const head = (
        <>
            <Icon size={16} class="k-ask-icon" />
            <span class="k-ask-title">{sheet.head}</span>
        </>
    );
    return (
        <section ref={place} class={`k-ask${folded ? ' is-folded' : ''}${pinned ? ' is-pinned' : ''}`} role="group" aria-label={sheet.head}>
            {folded ? (
                <button type="button" class="k-ask-head is-button" aria-expanded="false" aria-label={t.unfold(sheet.head)} onClick={() => setUnfolded(true)}>
                    {head}
                </button>
            ) : (
                <div class="k-ask-head">{head}</div>
            )}
            {!folded && (
                <>
                    {sheet.code ? (
                        <>
                            <pre class={`k-ask-code${long && !whole ? ' is-cut' : ''}${whole ? ' is-whole' : ''}`}>{sheet.code}</pre>
                            {long && (
                                <button type="button" class="k-ask-more" aria-expanded={whole} onClick={() => setWhole(!whole)}>
                                    {whole ? tr.run.fold : tr.run.whole}
                                </button>
                            )}
                            {/* Even here it is not all: its length stands over the buttons, not under «Подробнее». */}
                            {sheet.cut && waiting && sheet.facts[0] && <p class="k-small k-ask-cut">{sheet.facts[0].join(': ')}</p>}
                        </>
                    ) : file?.lines?.length ? (
                        <div class="k-ask-peek is-lines">
                            {file.lines.slice(0, 4).map((line, at) => (
                                <p key={at}>{line}</p>
                            ))}
                        </div>
                    ) : (
                        sheet.peek && (
                            <div class="k-ask-peek">
                                <PeekParts parts={sheet.peek} />
                            </div>
                        )
                    )}
                    {sheet.total && (
                        <div class="k-ask-total">
                            <span>{sheet.total.label}</span>
                            <b>{sheet.total.sum}</b>
                        </div>
                    )}
                    {sheet.from && <div class="k-ask-row">{sheet.from}</div>}
                    {sheet.yes === 'open' && file && (
                        <div class="k-ask-row">
                            <KFolder size={16} class="k-ask-icon" />
                            <span class="k-ask-row-main">
                                {t.savedHere}
                                <small>{file.folder}</small>
                            </span>
                        </div>
                    )}
                    {waiting && (sheet.facts.length > 0 || card.always || card.later) && (
                        <div class="k-ask-more-row">
                            {(sheet.facts.length > 0 || card.always) && (
                                <button type="button" class="k-ask-more" aria-expanded={details} onClick={() => setDetails(!details)}>
                                    {details ? t.fewer : t.details}
                                    <span aria-hidden="true">{details ? ' ▴' : ' ▾'}</span>
                                </button>
                            )}
                            {card.later && (
                                <button type="button" class="k-ask-more k-ask-later" disabled={busy} onClick={later}>
                                    {t.later}
                                </button>
                            )}
                        </div>
                    )}
                    {waiting && details && (
                        <>
                            {sheet.facts.length > 0 && (
                                <dl class="k-ask-facts">
                                    {sheet.facts.map(([label, value]) => (
                                        <div key={label}>
                                            <dt>{label}</dt>
                                            <dd>{value}</dd>
                                        </div>
                                    ))}
                                </dl>
                            )}
                            {card.always && !elsewhere && card.gives !== 'app' && (
                                <button type="button" class="k-ask-always" disabled={busy} onClick={always} title={t.alwaysNote}>
                                    {t.always}
                                </button>
                            )}
                        </>
                    )}
                </>
            )}
            {waiting && !folded ? (
                sheet.yes === 'open' ? (
                    <div class="k-ask-actions is-open">
                        <button type="button" class="k-ask-btn" disabled={busy || !file} onClick={keep}>
                            {t.keep}
                        </button>
                        <button type="button" class="k-ask-btn is-yes" disabled={busy} onClick={open}>
                            {t.open}
                        </button>
                    </div>
                ) : (
                    <>
                        {elsewhere && <p class="k-small k-ask-home">{t.onlyHome}</p>}
                        <div class="k-ask-actions">
                            <button type="button" class="k-ask-btn" disabled={busy} onClick={decline}>
                                {t.decline}
                            </button>
                            {!elsewhere && (
                                <button type="button" class="k-ask-btn is-yes" disabled={busy} onClick={allow}>
                                    {t.allow}
                                </button>
                            )}
                        </div>
                    </>
                )
            ) : (
                outcome && (
                    <p class={`k-ask-done is-${outcome.tone}`} role="status" aria-live="polite">
                        {outcome.tone === 'ok' && <KCheck size={16} />}
                        <span>
                            {outcome.text}
                            {outcome.tail && <span class="k-ask-done-tail">{outcome.tail}</span>}
                        </span>
                    </p>
                )
            )}
            {problem && (
                <p class="k-small k-ask-problem" role="alert">
                    {problem}
                </p>
            )}
        </section>
    );
}

/**
 * The capsule's words from what the hub wrote: its first word in the tone of what the hub knows, and the agent's own
 * words on a grey line under it, so «Сделано» is not green about a thing that did not play (docs/plans/chat-look.md).
 */
function capsuleOf(outcome: OutcomeView | null): Done | null {
    const t = tr.ask.sheet;
    if (!outcome) return null;
    const first = outcome.text ?? (outcome.later ? t.putOff : outcome.tone === 'quiet' ? t.noAnswer : outcome.tone === 'no' ? t.declined : outcome.tone === 'fail' ? t.failed : t.allowed);
    return { tone: outcome.tone, text: first, tail: outcome.tail };
}
