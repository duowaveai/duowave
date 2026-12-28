// The board's card of a row (docs/plans/projects-board.md, «The elements»; the look: docs/plans/projects-board-look.md):
// the work over the talk, folded a strip (S1) and unfolded the card in the talk's place (C1–C8), and «Результаты»
// (R1). One route gives the whole card (`GET /api/v1/board/{row}`), so the phone and the voice see the same thing. The
// plan's entries are the agent's words: plain text, never ticked by a person. A row never moves because its state
// changed: the order is the hub's. Every colour is the theme's: the kit's tokens and the state's marks (`--k-mark-*`).

import { useEffect, useState } from 'preact/hooks';

import { Answers, useWorkCard } from '../cards/answers';
import { PlacedParts, placesAny } from '../cards/line-card';
import {
    api,
    problemOf,
    type BoardCard,
    type BoardChip,
    type BoardLeader,
    type BoardRow,
    type BoardState,
    type ChatSheetCard,
    type WorkView,
} from '../api';
import { noteTalkChange, useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { Mark } from '../kit/frame';
import { KAgent, KApps, KCheck, KCode, KDown, KShieldCheck, KStop } from '../kit/icons';
import { Avatar, Button, ChipButton, IconButton, Plan, Progress, StatusDot, Toggle, type Tone } from '../kit/parts';
import { ScreenOrb } from '../kit/screen-orb';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { BrandMark } from '../ui/brand';
import { ask } from '../ui/confirm';
import { MoreMenu } from '../ui/sheet';
import { AskSheet, askLine, sheetCardOf } from './ask-sheet';

// ─── Words of a row ──────────────────────────────────────────

/** The dot of a row's state (§3): asks — amber, goes — green, failed — red, the rest stone. */
export function toneOf(state: BoardState): Tone {
    switch (state) {
        case 'asking':
            return 'warn';
        case 'working':
            return 'run';
        case 'done':
            return 'ok';
        case 'failed':
            return 'danger';
        default:
            return 'off';
    }
}

/**
 * A row's state in words with its count: «Идёт · 2 из 4», «Отвечает Лена · 3 из 4», «Начнётся в 18:52». Without the
 * count (`counted` false) the state alone, as the strip's bold word: «Ждёт вас».
 */
export function rowWords(row: BoardRow, counted = true): string {
    const t = tr.projects;
    const done = counted ? row.done : undefined;
    const total = counted ? row.total : undefined;
    switch (row.state) {
        case 'asking':
            // A ready thing waits for its keys or fields first: «Ждёт ключа» (talk/ready.rs, `ready_ask`).
            if (row.waits) return row.waits;
            return row.answers ? t.answers(row.answers, done, total) : t.asking(done, total);
        case 'working':
            return t.working(done, total);
        case 'queued':
            return row.waits ?? t.queued;
        case 'paused':
            // No person paused it: «Продолжится, когда агент будет готов» (talk/pause.rs, `stands_line`).
            return row.waits ?? t.paused(done, total);
        case 'done':
            return t.done(done, total);
        case 'failed':
            return t.failed(done, total);
        case 'stopped':
            return t.stopped(done, total);
        default:
            return row.last ?? t.quiet;
    }
}

/** The count after the state's word: «3 из 4»; none for a row without a plan or a quiet one. */
function countWords(row: BoardRow): string | null {
    if (!row.total || row.state === 'quiet' || row.state === 'queued') return null;
    return tr.projects.stepOf(row.done ?? 0, row.total);
}

/**
 * Who leads, as a mark (docs/plans/projects-board.md §7): a person's initial; the brand of a known system (Claude Code,
 * Codex) and of ScreenWave; DuoWave's own mark for the home itself and for a row no one leads yet (its talk is the
 * home's); the agent's mark for an agent; the apps' for what the Workshop makes; code for any other system. The mark is
 * the glyph alone, in the text's colour or the brand's.
 */
export function LeaderMark({ leader, size = 26 }: { leader?: BoardLeader | null; size?: number }) {
    if (leader?.kind === 'person') return <Avatar title={leader.title} kind="person" size={size} />;
    return (
        <span class="k-board-mark" style={{ width: `${size}px`, height: `${size}px` }} aria-hidden="true">
            {glyphOf(leader, size)}
        </span>
    );
}

function glyphOf(leader: BoardLeader | null | undefined, size: number) {
    const px = Math.round(size * 0.8);
    const mark = leader?.mark ?? 'duowave';
    if (mark === 'duowave') return <Mark size={size} />;
    if (mark.startsWith('claude')) return <BrandMark id="claude" size={px} />;
    if (mark === 'codex' || mark.startsWith('openai')) return <BrandMark id="openai" size={px} />;
    if (mark === 'touch') return <ScreenOrb size={px} />;
    if (mark === 'workshop' || mark.startsWith('plugin:')) return <KApps size={px} />;
    if (leader?.kind === 'agent' || mark === 'system' || /^(agent|hermes|freehand|simple)/.test(mark)) return <KAgent size={px} />;
    return <KCode size={px} />;
}

// ─── Reading ─────────────────────────────────────────────────

/** The board's rows, read again on every change of the talk and the works. */
export function useBoard(): { rows: BoardRow[] | null; many: boolean; problem: string | null; reread: () => void } {
    const version = useTalkVersion();
    const [rows, setRows] = useState<BoardRow[] | null>(null);
    const [many, setMany] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const reread = usePoll({
        version,
        settle: 500,
        read: (signal) =>
            api
                .board(signal)
                .then((board) => {
                    if (signal.aborted) return;
                    setRows(board.rows);
                    setMany(!!board.many);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    return { rows, many, problem, reread };
}

/** A row's card, read again on every change; `put` takes the card an action gave back. */
export function useCard(row: string | null): { card: BoardCard | null; problem: string | null; put: (card: BoardCard) => void } {
    const version = useTalkVersion();
    const [card, setCard] = useState<BoardCard | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        setCard(null);
        setProblem(null);
    }, [row]);
    usePoll({
        version,
        on: !!row,
        deps: [row],
        settle: 400,
        read: (signal) =>
            api
                .boardCard(row!, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setCard(next);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    return { card, problem, put: setCard };
}

/** The entry a plan is at: the working one, else the first pending. */
function currentEntry(card: BoardCard): string | null {
    const entries = card.plan?.entries ?? [];
    const at = entries.find((entry) => entry.state === 'working') ?? entries.find((entry) => entry.state === 'pending');
    return at?.text ?? null;
}

/** The entry the work's question holds (§4): its own `entry`, else the working one, else the first pending. */
export function heldEntry(card: BoardCard): number | undefined {
    if (card.row.state !== 'asking') return undefined;
    const entries = card.plan?.entries ?? [];
    const given = card.work?.question?.entry;
    if (given !== undefined && given < entries.length) return given;
    const working = entries.findIndex((entry) => entry.state === 'working');
    if (working >= 0) return working;
    const pending = entries.findIndex((entry) => entry.state === 'pending');
    return pending >= 0 ? pending : undefined;
}

const share = (row: BoardRow): number | undefined => (row.total ? (100 * (row.done ?? 0)) / row.total : undefined);

// ─── The work over the talk (S1, C1–C8) ─────────────────────

/**
 * The work of a row over its talk (docs/plans/projects-board-look.md, the drawing's frames 20–29): folded a strip, its
 * state, count and the entry it is at on one line, the bar under them; unfolded the card in the talk's place, the same
 * head and bar, then «Кто ведёт», the plan with the question under the entry it holds, what is made so far and the rule
 * line. One dark button at most: «Продолжить», else the question's yes. The stop is the chat's round one. A tap on the
 * line folds and unfolds; the focus stays on it.
 */
export function WorkPanel({
    card,
    open,
    onFold,
    onCard,
    unfold,
}: {
    card: BoardCard;
    open: boolean;
    onFold: (open: boolean) => void;
    onCard: (card: BoardCard) => void;
    unfold: { current: HTMLButtonElement | null };
}) {
    const t = tr.projects;
    const panel = usePanel();
    const { row, can } = card;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const act = (name: string, run: () => Promise<unknown>, next?: (card: BoardCard) => void) => {
        setBusy(name);
        setProblem(null);
        run()
            .then((got) => {
                if (next) next(got as BoardCard);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const pause = () => act('pause', () => api.boardDo(row.id, { action: 'pause' }), onCard);
    const resume = () => act('resume', () => api.boardDo(row.id, { action: 'resume' }), onCard);
    const stop = () => card.work && act('stop', () => api.workDo(card.work!.id, 'stop'));
    const asking = row.state === 'asking';
    const going = row.state === 'working' || row.state === 'queued';
    const counted = countWords(row);
    const held = heldEntry(card);
    const quiet = row.state === 'quiet';
    // The line after the state: the entry the question holds, the entry it is at, a quiet row's own line.
    const now = asking
        ? held !== undefined
            ? card.plan?.entries[held]?.text
            : card.work?.question && askLine(card.work.question)
        : quiet
          ? (row.sub ?? row.last)
          : row.state === 'done'
            ? null
            : (currentEntry(card) ?? card.work?.step);
    const main = can.resume ? (
        <Button size="sm" kind="dark" busy={busy === 'resume'} onClick={resume}>
            {t.resume}
        </Button>
    ) : can.pause ? (
        <Button size="sm" busy={busy === 'pause'} onClick={pause}>
            {t.pause}
        </Button>
    ) : null;
    const question = card.work && asking ? <Question work={card.work} row={row} /> : null;
    // Nothing goes: no strip at all, the talk gets its room (owner 18.12). The plan and the results stay one tap away
    // in «План и результаты», whose plan row unfolds this card.
    if (quiet && !open && row.more === 0 && !problem) return null;
    return (
        <section class={`k-board-work is-${row.state}${open ? ' is-open' : ''}`} aria-label={row.title}>
            <div class="k-board-work-head">
                <button type="button" class="k-board-work-sum" ref={unfold} aria-expanded={open} aria-label={`${open ? t.fold : t.unfold}. ${rowWords(row)}`} onClick={() => onFold(!open)}>
                    <span class="k-board-state">
                        {row.state === 'done' ? <KCheck size={14} class="k-board-tick" /> : !quiet && <StatusDot tone={toneOf(row.state)} />}
                        <b>{quiet ? t.quiet : rowWords(row, false)}</b>
                        {counted && <span class="k-num">{counted}</span>}
                    </span>
                    {!open && now && <span class="k-board-now">{now}</span>}
                </button>
                {open && row.more > 0 && <span class="k-board-more-tag">{t.more(row.more)}</span>}
                {open && main}
                {can.stop && (going || asking) && card.work && (
                    <button type="button" class="k-chat-round" aria-label={t.stop} title={t.stop} disabled={busy === 'stop'} onClick={stop}>
                        <KStop size={14} />
                    </button>
                )}
                {open && card.work && can.lead && <MoreMenu title={t.workMore} items={[{ label: t.openWork, act: () => panel.go('works', card.work!.id) }]} />}
                <IconButton kind="plain" class={`k-board-fold${open ? ' is-open' : ''}`} label={open ? t.fold : t.unfold} icon={KDown} onClick={() => onFold(!open)} />
            </div>
            {row.total ? <Progress value={share(row)} label={rowWords(row)} /> : row.state === 'working' ? <Progress busy label={rowWords(row)} /> : null}
            {!open && row.more > 0 && card.others[0] && <span class="k-board-other">{`${t.more(row.more)} · ${card.others[0].title}`}</span>}
            {!open && problem && (
                <p class="k-small k-board-problem" role="alert">
                    {problem}
                </p>
            )}
            {open && (
                <div class="k-board-work-body">
                    {problem && (
                        <p class="k-small k-board-problem" role="alert">
                            {problem}
                        </p>
                    )}
                    <Leaders card={card} onCard={onCard} />
                    {card.plan ? (
                        <div class="k-board-block is-plan">
                            {card.work?.question?.kind === 'plan' && <p class="k-board-cap">{t.planWaits}</p>}
                            <Plan
                                entries={card.plan.entries}
                                waits={held}
                                under={question}
                                label={t.steps}
                                words={{ working: t.entryWorking, waits: t.entryWaits, skipped: t.entrySkipped, yours: t.entryYours }}
                            />
                        </div>
                    ) : card.work?.step || question ? (
                        <div class="k-board-block is-now">
                            {card.work?.step && (
                                <p class="k-board-now-line">
                                    {row.state === 'working' && <span class="k-plan-mark is-turning" aria-hidden="true" />}
                                    {card.work.step}
                                </p>
                            )}
                            {question}
                        </div>
                    ) : null}
                    {card.week && (
                        // The week of a project on time (§9): a tile a day, «5 из 7».
                        <div class="k-board-block">
                            <p class="k-board-cap">{t.week}</p>
                            <PlacedParts parts={card.week} place="work" />
                        </div>
                    )}
                    <SoFar card={card} />
                    <RuleLine card={card} onCard={onCard} />
                    {card.others.length > 0 && (
                        <div class="k-board-others">
                            {card.others.map((work) => (
                                <button key={work.id} type="button" class="k-board-other-work" onClick={() => panel.go('works', work.id)}>
                                    <span class="k-board-more-tag">{t.more(1)}</span>
                                    <span>{work.title}</span>
                                </button>
                            ))}
                        </div>
                    )}
                </div>
            )}
        </section>
    );
}

/**
 * The question under the entry it holds (C5). A question with a sheet is the chat's own sheet (screens/ask-sheet.tsx):
 * its head, what the step is about, «Подробнее», «Не сейчас», «Отклонить» and the dark yes, one look on the board and
 * in the chat. Any other question is the hub's answers as sent, in the sheet's frame (cards/answers.tsx; the stage's
 * hand check of 11.12, finding 9). Who may not answer sees the head and «Отвечает Лена» instead (§10).
 */
function Question({ work, row }: { work: WorkView; row: BoardRow }) {
    const t = tr.projects;
    const panel = usePanel();
    const item = useWorkCard(row.mayAnswer ? work.id : undefined);
    const [said, setSaid] = useState<string | null>(null);
    const question = work.question;
    if (!question) return null;
    const sheet = row.mayAnswer ? sheetCardOf(work, question) : null;
    if (sheet) return <AskSheet card={sheet} task={work.task} />;
    const head = typeof question.sheet?.head === 'string' ? question.sheet.head : question.text;
    return (
        <section class="k-ask k-board-ask" role="group" aria-label={head}>
            <div class="k-ask-head">
                <KShieldCheck size={16} class="k-ask-icon" />
                <span>{head}</span>
            </div>
            {row.mayAnswer
                ? item && <Answers item={item} onOpen={() => panel.go('works', work.id)} onSaid={(words) => setSaid(words || null)} />
                : row.answers && <p class="k-ask-who">{t.answers(row.answers)}</p>}
            {said && (
                <p class="k-small" role="status">
                    {said}
                </p>
            )}
        </section>
    );
}

/** «Что уже сделано» (C6, §8): the work's card at the place of a work's row; a window stays the work's. */
export function SoFar({ card }: { card: BoardCard }) {
    const made = card.work?.card;
    if (!made || made.view || !placesAny(made.parts, 'work')) return null;
    return (
        <div class="k-board-block">
            <p class="k-board-cap">{made.title ?? tr.projects.soFar}</p>
            <PlacedParts parts={made.parts} place="work" />
        </div>
    );
}

/** «Кто ведёт» (C3, §7): the chips in the home's order; a tap with a work under way asks before it hands it over. */
export function Leaders({ card, onCard }: { card: BoardCard; onCard: (card: BoardCard) => void }) {
    const t = tr.projects;
    const [problem, setProblem] = useState<string | null>(null);
    if (card.leaders.length === 0) return null;
    const underWay = !!card.work && ['working', 'queued', 'paused', 'asking'].includes(card.row.state);
    const pick = async (chip: BoardChip) => {
        if (chip.leads || !card.can.lead) return;
        if (underWay && chip.kind !== 'person') {
            const yes = await ask({ title: t.handTitle(chip.title), text: t.handText, ok: t.hand, cancel: t.handNo });
            if (!yes) return;
        }
        setProblem(null);
        api.boardDo(card.row.id, { action: 'lead', to: chip.id })
            .then((next) => {
                onCard(next);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    return (
        <div class="k-board-block is-leaders" role="group" aria-label={t.whoLeads}>
            <p class="k-board-cap" aria-hidden="true">
                {t.whoLeads}
            </p>
            <div class="k-board-chips">
                {card.leaders.map((chip) => (
                    <ChipButton
                        key={chip.id}
                        selected={chip.leads}
                        disabled={!card.can.lead}
                        label={chip.ready ? chip.title : `${chip.title}, ${t.leaderAway}`}
                        icon={<LeaderMark leader={chip} size={20} />}
                        onClick={() => void pick(chip)}
                    >
                        {chip.title}
                    </ChipButton>
                ))}
            </div>
            {problem && (
                <p class="k-small k-board-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/**
 * The rule line (C7, §5): one switch. A project tied to a work folder asks before code is sent; the rest before
 * sending and paying. Off is an admin's tap after a sheet. With a person as the leader the line names them.
 */
export function RuleLine({ card, onCard }: { card: BoardCard; onCard: (card: BoardCard) => void }) {
    const t = tr.projects;
    const [problem, setProblem] = useState<string | null>(null);
    const code = card.work?.kind === 'folder';
    // The first line that fits (§5): the task's own timer, «Напоминать вслух» of a project on time, sending code,
    // sending and paying. Only the last two are questions, and only an admin switches a question off.
    const own = card.timer?.kind === 'own' ? card.timer : null;
    const aloud = !own && card.timer?.kind === 'every';
    const question = !own && !aloud;
    const rule = own ? 'timer' : aloud ? 'aloud' : code ? 'ask.publish' : 'ask.send';
    const on = own ? own.on : (card.rules?.[rule] ?? true);
    const person = card.row.leader?.kind === 'person' ? card.row.leader.title : null;
    const asked = person ? (code ? t.rulePublishBy(person) : t.ruleSendBy(person)) : code ? t.rulePublish : t.ruleSend;
    const words = own ? own.title : aloud ? t.ruleAloud : asked;
    const turn = async (next: boolean) => {
        if (!next && question) {
            if (!card.can.ruleOff) return setProblem(t.ruleAdminOnly);
            const yes = await ask({ title: t.ruleOffTitle, text: code ? t.ruleOffPublish : t.ruleOffSend, ok: t.ruleOff, cancel: t.ruleKeep, danger: true });
            if (!yes) return;
        }
        setProblem(null);
        api.boardDo(card.row.id, { action: 'rule', rule, on: next })
            .then((changed) => {
                onCard(changed);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    return (
        <div class="k-board-rule">
            <span class="k-board-rule-words">{words}</span>
            <Toggle checked={on} label={words} disabled={!(on && question ? card.can.ruleOff : card.can.ruleOn)} onChange={(next) => void turn(next)} />
            {problem && (
                <p class="k-small k-board-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}
