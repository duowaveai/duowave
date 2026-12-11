// A question's answers drawn one way in every place (the stage's hand check of 11.12, finding 9): a work in the chat,
// «Сейчас», a work's page in «Работы», the projects board. The answers are the hub's card of the work, as sent
// (cards/answers-model.ts): its buttons, a choice's own options, a field for words. A tap goes to the hub
// (`POST /api/v1/client/tap`), and its words come back to the place. A place may act on an answer before the hub does
// (the chat opens «Примерить» beside the talk), and may add its own way to answer after them (by voice), never in
// place of one. A place that has no card of the work reads it from the hub's feed (`useWorkCard`).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type ClientCardView, type ClientNowView } from '../api';
import { sendLine } from '../chat/send';
import { noteTalkChange, useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { Button, Input, type ButtonKind } from '../kit/parts';
import { answersOf, cardOfWork, type CardButton } from './answers-model';
import '../kit/areas/face.css';

/** Where a tap's outcome goes. */
export interface TapWays {
    /** The chat a phrase given back goes to («Ответить быстро»); none — the general chat. */
    thread?: string;
    /** The work's own place: a `panel` tap, or the hub's answer that only the panel gives it. */
    onOpen?: () => void;
    /** The hub's words about the tap. */
    onSaid?: (said: string) => void;
}

/** A tap on a card of the hub: which control waits for it, and what went wrong. */
export function useCardTap(item: ClientCardView | null | undefined, ways: TapWays): { busy: string | null; problem: string | null; tap: (key: string, fn: string, input?: unknown) => void } {
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const tap = (key: string, fn: string, input?: unknown) => {
        if (!item) return;
        if (fn === 'panel') return ways.onOpen?.();
        setBusy(key);
        setProblem(null);
        api.clientTap(item.id, fn, input ?? {})
            .then((tapped) => {
                if (tapped.open === 'panel') ways.onOpen?.();
                // «Ответить быстро»: the phrase again, now the face's (docs/plans/agent-first.md, decision 9).
                if (tapped.again) sendLine(tapped.again, ways.thread, undefined, true);
                ways.onSaid?.(tapped.said ?? '');
                noteTalkChange('talk.changed');
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    return { busy, problem, tap };
}

/**
 * The answers of a hub's card: its buttons in its order and words (the first dark when `main`), a choice's options, a
 * field. `onAnswer` sees a button before the hub does and may take it (true). `verb`: with no answers at all, the
 * card's one button («Сейчас»). `extra`: the place's own way to answer, after the hub's.
 */
export function Answers({
    item,
    main = true,
    verb = false,
    onAnswer,
    extra,
    ...ways
}: TapWays & {
    item: ClientCardView;
    main?: boolean;
    verb?: boolean;
    onAnswer?: (button: CardButton) => boolean;
    extra?: ComponentChildren;
}) {
    const answers = answersOf(item.card);
    const { busy, problem, tap } = useCardTap(item, ways);
    const [text, setText] = useState('');
    const label = typeof item.card.cap === 'string' ? item.card.cap : item.title;
    const press = (key: string, button: CardButton) => {
        if (onAnswer?.(button)) return;
        tap(key, button.tap, button.with ?? {});
    };
    const kind = (at: number): ButtonKind => (at === 0 ? (main ? 'dark' : 'plain') : 'outline');
    const none = answers.buttons.length === 0 && !answers.choice && !answers.input;
    // The place's own way stands last in the row of the hub's answers, or in a row of its own after a field.
    const extraAt = answers.buttons.length > 0 ? 'buttons' : answers.choice ? 'choice' : 'alone';
    return (
        <>
            {answers.buttons.length > 0 && (
                <div class="k-card-actions">
                    {answers.buttons.map((button, at) => (
                        <Button key={`b${at}`} kind={kind(at)} busy={busy === `b${at}`} disabled={busy !== null} onClick={() => press(`b${at}`, button)}>
                            {button.text}
                        </Button>
                    ))}
                    {extraAt === 'buttons' && extra}
                </div>
            )}
            {answers.choice && (
                <div class="k-card-actions" role="group" aria-label={label}>
                    {answers.choice.options.map((option) => (
                        <Button key={option.id} busy={busy === `c${option.id}`} disabled={busy !== null} onClick={() => tap(`c${option.id}`, answers.choice!.tap, { id: option.id })}>
                            {option.text}
                        </Button>
                    ))}
                    {extraAt === 'choice' && extra}
                </div>
            )}
            {answers.input && (
                <form
                    class="k-face-ask-field"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (text.trim()) tap('text', answers.input!.submit, { text: text.trim() });
                    }}
                >
                    <Input
                        value={text}
                        maxLength={answers.input.max ?? 2000}
                        placeholder={answers.input.placeholder ?? tr.face.answerHint}
                        aria-label={label}
                        disabled={busy !== null}
                        onInput={(event) => setText((event.currentTarget as HTMLInputElement).value)}
                    />
                    <Button type="submit" kind={main ? 'dark' : 'plain'} busy={busy === 'text'} disabled={!text.trim()}>
                        {tr.face.send}
                    </Button>
                </form>
            )}
            {extraAt === 'alone' && extra && <div class="k-card-actions">{extra}</div>}
            {none && verb && item.verb && (
                <div class="k-card-actions">
                    <Button kind={main ? 'dark' : 'plain'} busy={busy === 'verb'} disabled={busy !== null} onClick={() => tap('verb', item.verb!.tap, item.verb!.with ?? {})}>
                        {item.verb.text}
                    </Button>
                </div>
            )}
            {problem && (
                <p class="k-small k-face-trouble" role="alert">
                    {problem}
                </p>
            )}
        </>
    );
}

/** Reads of the hub's feed shared by all who ask at once: one read a change of the talk, kept for a few seconds. */
const FRESH_MS = 3_000;
let shared: { version: number; at: number; read: Promise<ClientNowView> } | null = null;

function readNow(version: number): Promise<ClientNowView> {
    if (!shared || shared.version !== version || Date.now() - shared.at > FRESH_MS) {
        const read = api.clientNow();
        shared = { version, at: Date.now(), read };
        read.catch(() => {
            if (shared?.read === read) shared = null;
        });
    }
    return shared.read;
}

/**
 * The hub's card of a work (`GET /api/v1/client/now`), for a place that has the work but not its card: a work's page,
 * the board, the desk. Read again with every change of the talk and the works. Null while it is read and when the feed
 * has none.
 */
export function useWorkCard(work: string | undefined): ClientCardView | null {
    const version = useTalkVersion();
    const [card, setCard] = useState<ClientCardView | null>(null);
    useEffect(() => {
        if (!work) {
            setCard(null);
            return;
        }
        let alive = true;
        readNow(version)
            .then((now) => alive && setCard(cardOfWork(now, work)))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [work, version]);
    return card;
}
