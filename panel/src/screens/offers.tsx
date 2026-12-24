// «Могу сделать» in the list of «Задачи» (docs/plans/task-threads.md, section 10): today's things to do from an app
// (docs/plans/day-offers.md), the same card that stands in the general chat, while nobody has answered it. «Начать» says
// the thing's phrase into its chat, as the card does there.

import { useState } from 'preact/hooks';

import { api, problemOf, type ChatCardView, type ChatOfferItem } from '../api';
import { sendLine } from '../chat/send';
import { noteTalkChange, useTalkVersion } from '../chat/state';
import { offerTab } from '../chat/task';
import { tr } from '../i18n';
import { KBackIcon, KBulb } from '../kit/icons';
import { Button } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { clock } from '../time';

type Card = Extract<ChatCardView, { kind: 'offers' }>;

export interface Offers {
    /** The line of the general chat that holds the card. */
    line: number;
    at: number;
    card: Card;
}

/** The things offered today and not answered yet; `on`: the list has a place for them. */
export function useOffers(on: boolean): { offers: Offers | null; said: string | null; busy: boolean; start: (at: number) => void; decline: () => void } {
    const version = useTalkVersion();
    const [offers, setOffers] = useState<Offers | null>(null);
    const [said, setSaid] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    usePoll({
        on,
        version,
        settle: 400,
        read: (signal) =>
            api
                .talkLines('main', undefined, signal)
                .then((page) => {
                    if (signal.aborted) return;
                    const line = [...page.lines].reverse().find((one) => one.card?.kind === 'offers');
                    const card = line?.card?.kind === 'offers' ? line.card : null;
                    // Yesterday's card nobody answered is about yesterday; the silence card has nothing to begin.
                    const waits = !!line && !!card && !card.answer && !card.ask && new Date(line.at).toDateString() === new Date().toDateString();
                    setOffers(waits ? { line: line.id, at: line.at, card } : null);
                })
                .catch(() => undefined),
    });
    const answer = (body: Parameters<typeof api.answerOffer>[1], words: string | null) => {
        if (!offers || busy) return;
        setBusy(true);
        setSaid(null);
        api.answerOffer(offers.line, body)
            .then(() => {
                setSaid(words);
                setOffers(null);
                noteTalkChange('talk.changed');
            })
            .catch((error) => setSaid(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const start = (at: number) => {
        const item = offers?.card.items[at];
        if (!item || busy) return;
        sendLine(item.phrase, { thread: item.threadTitle ? item.thread : undefined });
        answer({ start: at }, tr.chat.offerStarted(item.threadTitle ?? null, item.title));
    };
    return { offers: on ? offers : null, said, busy, start, decline: () => answer({ decline: true }, null) };
}

/** One thing as a row: a bulb in the place of the state, why it is offered, and «Начать». */
export function OfferLine({ item, line, at, current, busy, onStart }: { item: ChatOfferItem; line: number; at: number; current: boolean; busy: boolean; onStart: () => void }) {
    const panel = usePanel();
    return (
        <li class={`k-tk-row has-go${current ? ' is-current' : ''}`}>
            <span class="k-tk-ic">
                <KBulb size={18} />
            </span>
            <button type="button" class="k-tk-open" aria-current={current ? 'true' : undefined} onClick={() => panel.openItem('tasks', offerTab(line, at), null)}>
                <span class="k-tk-title">{item.title}</span>
                <span class="k-tk-line">{[item.threadTitle, item.why].filter(Boolean).join(' · ')}</span>
            </button>
            <span class="k-tk-end">
                <button type="button" class="k-tk-go" aria-disabled={busy || undefined} onClick={onStart}>
                    {tr.tasks.offerStart}
                </button>
            </span>
        </li>
    );
}

/** One thing opened: who offers it and why, and what will be said into which chat. */
export function OfferPane({ offers, at, busy, onStart, onDecline, onClose }: { offers: Offers; at: number; busy: boolean; onStart: () => void; onDecline: () => void; onClose: () => void }) {
    const t = tr.tasks;
    const item = offers.card.items[at];
    return (
        <section class="k-tk-pane" aria-label={item.title}>
            <div class="k-tk-bar1">
                <button type="button" class="k-tk-back" onClick={onClose}>
                    <KBackIcon size={18} />
                    <span>{t.tabTasks}</span>
                </button>
            </div>
            <div class="k-chat-scroll k-tk-in">
                <div class="k-tk-col">
                    <header class="k-tk-name">
                        <h2>{item.title}</h2>
                        <p>
                            <KBulb size={16} />
                            <span>{t.offer(clock(new Date(offers.at).toISOString()))}</span>
                            <span>{t.offerFrom(offers.card.title)}</span>
                        </p>
                    </header>
                    {item.why && <p class="k-tk-why">{item.why}</p>}
                    <h3 class="k-tk-h">{t.offerSays(item.threadTitle ?? tr.one.generalChat)}</h3>
                    <blockquote class="k-tk-quote">{item.phrase}</blockquote>
                    <div class="k-tk-verbs">
                        <Button kind="dark" busy={busy} onClick={onStart}>
                            {t.offerStart}
                        </Button>
                        <Button disabled={busy} onClick={onDecline}>
                            {tr.chat.offerNotToday}
                        </Button>
                    </div>
                </div>
            </div>
        </section>
    );
}
