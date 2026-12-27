// Cards in the chat by the rules of a card (docs/architecture/cards.md, «The places»): a card under an answer, inside
// its bubble when it is short, the computer's timer under the answer that set it, and a sheet's peek. The chat's
// column (screens/chat.tsx) places them; this file draws them, so the chat, the kit's page and a sheet draw one card
// one way.
//
// The interface below is what screens/chat.tsx and screens/ask-sheet.tsx use. Its insides are the cards' own:
// - in the chat a card follows the theme, its `look` is the desk's alone;
// - which part is drawn where is the table of places (places.ts), the words of the rest are place-words.ts;
// - a ring past its end says «Таймер до 08:17», and stands still when less motion is asked for (parts.tsx).

import { createContext, type ComponentChildren } from 'preact';
import { useContext, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { api, problemOf, type ChatCardView, type ChatResultCard } from '../api';
import { noteTalkChange, usePlace } from '../chat/state';
import { tr } from '../i18n';
import { Button, Card, CardHead } from '../kit/parts';
import { PanelContext, type PanelState } from '../shell/context';
import { appPageOf } from '../shell/sections';
import { deskActions, deskKeyOf, deskLayout, onDesk, useWidgets } from '../shell/widgets';
import { panelMedia } from './media';
import { CardMediaContext, CardParts, CardSettingContext, CardSizeContext, clockOf, drawable, type CardData, type CardMedia, type Tap } from './parts';
import { inPlace } from './place-words';
import { fitsInline as fitsInlineSet, type Place } from './places';

/** The computer's timer line. */
export type ChatTimerCard = Extract<ChatCardView, { kind: 'timer' }>;

/** Where a card stands in the chat. */
export type ChatPlace = 'inline' | 'under' | 'peek';

/** A card in the chat is shown, not used: its taps do nothing (a thing's link still opens outside). */
const noTap: Tap = () => undefined;

/**
 * The one tap a card under an answer has: `say`, the button's own words as the person's next phrase (docs/plans/
 * chat-flow.md, section 2). The hub wrote them from what the button reads. An app's and a server's card has none.
 */
function sayTap(card: ChatResultCard, onPhrase?: (phrase: string) => void): Tap {
    if (!onPhrase || card.app || card.from) return noTap;
    return (fn, input) => {
        const text = fn === 'say' && isObject(input) && typeof input.text === 'string' ? input.text.trim() : '';
        if (text) onPhrase(text);
    };
}

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);

/** Whether a place has anything of the card to draw: a part, or the words a card says when it has none. */
const shows = (parts: CardData): boolean => drawable(parts) || (typeof parts.empty === 'string' && parts.empty.trim() !== '');

/**
 * Where a tap of the computer's timer goes: the hub, as «Сейчас» sends it. The kit's page answers its own made-up
 * timers here, so they never reach the hub.
 */
export const TimerTapContext = createContext<(card: string, tap: string, input?: unknown) => Promise<unknown>>(api.clientTap);

/** A card's parts without its look: in the chat a card follows the theme (cards.md, «The places»). */
function plain(card: unknown): CardData {
    if (!isObject(card)) return {};
    const { look: _look, ...parts } = card as CardData;
    return parts;
}

/** The place's own pictures when it gave them (the kit's page), else the panel's of this app. */
function useMedia(app: string): CardMedia {
    const outer = useContext(CardMediaContext);
    return outer.Picture || outer.Thumb || outer.Model || outer.File ? outer : panelMedia(app);
}

/** Whether a card goes inside the answer's bubble (cards.md, «Inside an answer»): else it stands under it. */
export function fitsInline(card: CardData): boolean {
    return fitsInlineSet(card);
}

/** Whether the box is narrower than 320: a narrow card puts a thing's value and button under its title. */
function useNarrow(): [{ current: HTMLDivElement | null }, boolean] {
    const ref = useRef<HTMLDivElement>(null);
    const [narrow, setNarrow] = useState(false);
    useLayoutEffect(() => {
        const box = ref.current;
        if (!box || typeof ResizeObserver !== 'function') return;
        const observer = new ResizeObserver((entries) => {
            const width = entries[0]?.contentRect.width ?? 0;
            if (width > 0) setNarrow(width < 320);
        });
        observer.observe(box);
        return () => observer.disconnect();
    }, []);
    return [ref, narrow];
}

/** The section of an app's window in the panel; none, its page in «Навыки». */
function openApp(app: string, panel: PanelState): void {
    const page = appPageOf(app);
    if (page) panel.go(page.id);
    else panel.go('skills', 'installed', app);
}

/**
 * An app's doors on the hub's line: «Открыть», and «Поставить на стол» when the app was not on the desk. The desk is
 * the one beside this chat (a project's, else the person's). It puts the app's card widget there the way «+» does.
 */
function AppDoors({ app, wasOnDesk, withDesk, panel }: { app: string; wasOnDesk?: boolean; withDesk: boolean; panel: PanelState }) {
    const { place, project } = usePlace();
    const role = panel.role.role;
    const desk = deskKeyOf(role, place === 'projects' ? project : null);
    const widgets = useWidgets(role, panel.health, desk).filter((widget) => widget.plugin === `package.${app}` || widget.plugin === app);
    const [put, setPut] = useState<'done' | 'none' | null>(null);
    const standing = widgets.some((widget) => onDesk(widget, deskLayout(desk), desk));
    const land = () => {
        const widget = widgets.find((entry) => entry.key.includes('.card.')) ?? widgets[0];
        if (!widget) return setPut('none');
        deskActions(desk).land(widget.key);
        setPut('done');
    };
    const offer = withDesk && wasOnDesk === false && !standing && put === null;
    return (
        <>
            {put && (
                <span class="k-cards-from-note" role="status">
                    {put === 'done' ? tr.cards.onDeskNow : tr.cards.noWidgetHere}
                </span>
            )}
            <Button size="sm" onClick={() => openApp(app, panel)}>
                {tr.cards.open}
            </Button>
            {offer && (
                <Button size="sm" onClick={land}>
                    {tr.cards.toDesk}
                </Button>
            )}
        </>
    );
}

/** The hub's line of an app's or a server's card: «из «Кино»», the app's doors, and «⋯» at its end. */
function SourceLine({ card, source, more, alone }: { card: ChatResultCard; source: string; more?: ComponentChildren; alone: boolean }) {
    const panel = useContext(PanelContext);
    const doors = !!card.app && !!panel;
    return (
        <div class={`k-cards-from${alone ? ' is-alone' : ''}`}>
            <span class="k-cards-from-who">{tr.cards.fromSource(source)}</span>
            {(doors || more) && (
                <span class="k-cards-from-acts">
                    {doors && panel && card.app && <AppDoors app={card.app} wasOnDesk={card.onDesk} withDesk={!alone} panel={panel} />}
                    {more}
                </span>
            )}
        </div>
    );
}

/** Words that stand for the parts this place does not draw. */
function Words({ words }: { words: string[] }) {
    return words.length > 0 ? <p class="k-cards-words">{words.join(' · ')}</p> : null;
}

/**
 * A card under an answer or inside its bubble: the character's own (no line of the hub), an app's or a server's (the
 * hub's line «из «…»» closes it; an app adds «Открыть», and «Поставить на стол» when it was not on the desk). `inline`
 * draws the inline block alone, `under` the card at the answer's width, `peek` the inline parts with no ground of
 * their own. `more`, the chat's «⋯»: at the end of the hub's line, else small at the card's top right. `onPhrase`: where
 * its buttons' words go.
 */
export function ResultLine({ card, place, more, onPhrase }: { card: ChatResultCard; place: ChatPlace; more?: ComponentChildren; onPhrase?: (phrase: string) => void }) {
    const media = useMedia(card.app ?? 'client');
    const [ref, narrow] = useNarrow();
    const { parts, words } = inPlace(plain(card.parts), place);
    const source = card.from?.trim() || (card.app ? card.appTitle?.trim() || card.app : '');
    const drawn = shows(parts);
    const empty = !drawn && words.length === 0;
    if (empty && !card.title && !card.app) return null;
    const label = card.title || (source ? tr.cards.cardOf(source) : undefined);
    const tap = sayTap(card, onPhrase);
    const corner = !source && more ? <span class="k-cards-corner">{more}</span> : null;
    let body: ComponentChildren;
    if (place === 'under') {
        body = (
            <Card class={`k-cards-under${card.title ? ' has-head' : ''}${corner ? ' has-corner' : ''}`} label={label}>
                {card.title && <CardHead title={card.title} end={source ? undefined : more} />}
                {!card.title && corner}
                {drawn && <CardParts card={parts} tap={tap} />}
                <Words words={words} />
                {source && <SourceLine card={card} source={source} more={more} alone={empty} />}
            </Card>
        );
    } else {
        body = (
            <div class={place === 'inline' ? `k-cards-inline${corner ? ' has-corner' : ''}` : 'k-cards-peek'} role="group" aria-label={label}>
                {corner}
                {drawn && <CardParts card={parts} tap={tap} density="inline" />}
                <Words words={words} />
                {source && <SourceLine card={card} source={source} more={more} alone={empty} />}
            </div>
        );
    }
    return (
        <CardSettingContext.Provider value="chat">
            <CardMediaContext.Provider value={media}>
                <div ref={ref} class={`k-cards-at${narrow ? ' is-narrow' : ''}`}>
                    {body}
                </div>
            </CardMediaContext.Provider>
        </CardSettingContext.Provider>
    );
}

/** The time of the hub's `endAt`: milliseconds, or seconds from an older hub. */
const endOf = (at: number): number => (at < 1e12 ? at * 1000 : at);

/** How the computer's timer ended: «Прозвенел в 08:17», «Отменён», «Не прозвенел». */
function endWords(card: ChatTimerCard): string | null {
    if (card.end === 'rang') return card.endAt ? tr.cards.timerRangAt(clockOf(endOf(card.endAt))) : tr.cards.timerRang;
    if (card.end === 'cancelled') return tr.cards.timerCancelled;
    if (card.end === 'missed') return tr.cards.timerMissed;
    return null;
}

type TimerButton = { text: string; tap: string; with?: unknown };

/**
 * The computer's timer under the answer that set it (docs/plans/landing-chat-tasks.md, §4.4): the card «Сейчас» draws,
 * at the inline size, read live. It counts with «Отменить», says «На паузе, осталось …», or «Время вышло» with «Стоп»
 * while it rings; a tap is «Сейчас»'s. Once it is gone: its title and how it ended.
 */
export function TimerLine({ card }: { card: ChatTimerCard }) {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const send = useContext(TimerTapContext);
    const live = card.card;
    const title = card.title || live?.title || '';
    if (!live) {
        const end = endWords(card);
        return (
            <div class="k-cards-inline k-cards-timer is-gone" role="group" aria-label={title}>
                <div class="k-cards-timer-main">
                    {title && <span class="k-cards-timer-title">{title}</span>}
                    {end && <span class="k-cards-timer-cap">{end}</span>}
                </div>
            </div>
        );
    }
    const parts = plain(live.card);
    const buttons: TimerButton[] = Array.isArray(parts.buttons) ? parts.buttons.filter((button): button is TimerButton => isObject(button) && typeof button.text === 'string' && typeof button.tap === 'string') : [];
    const { buttons: _buttons, say: _say, cap, ...rest } = parts;
    const rings = Array.isArray(rest.rings) ? rest.rings : [];
    // One ring: it is named by the timer's title, as «Сейчас» names it.
    const counted = rings.length === 1 && title ? { ...rest, rings: [{ ...rings[0], label: title }] } : rest;
    const ringing = live.state === 'asking';
    const tap = (button: TimerButton) => {
        setBusy(true);
        setProblem(null);
        send(live.id, button.tap, button.with ?? {})
            .then(() => noteTalkChange('talk.changed'))
            .catch((error: unknown) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <CardSettingContext.Provider value="chat">
            <div class="k-cards-inline k-cards-timer" role="group" aria-label={title}>
                <div class="k-cards-timer-main">
                    {rings.length > 0 ? (
                        <CardParts card={counted} tap={noTap} density="inline" />
                    ) : (
                        <>
                            {title && <span class="k-cards-timer-title">{title}</span>}
                            {cap && <span class={`k-cards-timer-cap${ringing ? ' is-ringing' : ''}`}>{cap}</span>}
                            {drawable(rest) && <CardParts card={rest} tap={noTap} density="inline" />}
                        </>
                    )}
                </div>
                {buttons.length > 0 && (
                    <div class="k-cards-timer-acts">
                        {buttons.map((button) => (
                            <Button key={button.tap} size="sm" kind={ringing ? 'dark' : 'outline'} busy={busy} disabled={busy} onClick={() => tap(button)}>
                                {button.text}
                            </Button>
                        ))}
                    </div>
                )}
            </div>
            {problem && (
                <p class="k-small k-cards-error" role="alert">
                    {problem}
                </p>
            )}
        </CardSettingContext.Provider>
    );
}

/** A sheet's peek: the kit's parts at the inline size, `items` too (two at most, then «и ещё N»). No ground of its own. */
export function PeekParts({ parts }: { parts: CardData }) {
    const media = useMedia('client');
    const { parts: drawn, words } = inPlace(plain(parts), 'peek');
    if (!shows(drawn) && words.length === 0) return null;
    return (
        <CardSettingContext.Provider value="chat">
            <CardMediaContext.Provider value={media}>
                <div class="k-cards-peek">
                    {shows(drawn) && <CardParts card={drawn} tap={noTap} density="inline" />}
                    <Words words={words} />
                </div>
            </CardMediaContext.Provider>
        </CardSettingContext.Provider>
    );
}

/**
 * Whether a card draws anything at a place: its parts there, or the words that stand for the rest. A heading over it
 * (the board's «Что уже сделано») stands only then: never a heading over nothing (the hand check of 11.12).
 */
export function placesAny(parts: unknown, place: Place): boolean {
    const { parts: drawn, words } = inPlace(plain(parts), place);
    return shows(drawn) || words.length > 0;
}

/**
 * A card's parts in any place of the table, with the words of those it does not draw: for a work's row (`work`), the
 * work's sheet, a project's card and the kit's page. `inline` and `peek` are at the inline size; the chat's places
 * follow the theme. Its pictures are the place's own when it gave them, else the panel's of `app` (the hand check of
 * 11.12: «Что уже сделано» drew a work's films without their posters, while the chat drew them).
 */
export function PlacedParts({ parts, place, tap = noTap, busy, app = 'client' }: { parts: CardData; place: Place; tap?: Tap; busy?: boolean; app?: string }) {
    const [ref, narrow] = useNarrow();
    const media = useMedia(app);
    const { parts: drawn, words } = inPlace(plain(parts), place);
    const small = place === 'inline' || place === 'peek';
    const desk = place === 'desk';
    return (
        <CardSettingContext.Provider value={desk ? 'desk' : 'chat'}>
            <CardMediaContext.Provider value={media}>
                <div ref={ref} class={`k-cards-at k-cards-placed${narrow && !desk ? ' is-narrow' : ''}`}>
                    {/* A card inside a widget's row is drawn by its place, never by the widget's size on the desk. */}
                    {shows(drawn) && (
                        <CardSizeContext.Provider value={null}>
                            <CardParts card={drawn} tap={tap} busy={busy} density={small ? 'inline' : undefined} />
                        </CardSizeContext.Provider>
                    )}
                    <Words words={words} />
                </div>
            </CardMediaContext.Provider>
        </CardSettingContext.Provider>
    );
}
