// A question's answers, one source for every place that draws them (the stage's hand check of 11.12, finding 9): the
// hub's card of the work, made by `question_parts` with `later_of` (crates/duowave-apps/src/client/mod.rs). The chat,
// «Сейчас», a work's page, the projects board, the desk's «Ждёт вашего «да»» and the strip over the dock draw them as
// the hub sent them: its buttons in its order and words, a choice's own options, a field for words. Nothing is renamed,
// dropped or added here, and no answer is known by its words: «Не сейчас» stands there when the hub says the question
// can wait, and only then.
//
// The module is pure (no DOM, no words of the panel): panel-check runs it as it is.

import type { ClientCardView, ClientNowView } from '../api';
import type { CardData } from './parts';

/** A button of a card, as the hub sends it. */
export type CardButton = NonNullable<CardData['buttons']>[number];

/** What a question is answered with. */
export interface AnswersView {
    /** The buttons, in the hub's order and words. */
    buttons: CardButton[];
    /** A choice: its own options, each sent back with its id by the choice's tap. */
    choice: NonNullable<CardData['choice']> | null;
    /** A field for words, sent by its `submit`. */
    input: NonNullable<CardData['input']> | null;
}

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);

/** The answers of a card exactly as sent. An entry that is not a button at all (no words or no tap) is not drawn. */
export function answersOf(card: unknown): AnswersView {
    const parts = isObject(card) ? (card as CardData) : {};
    const buttons = Array.isArray(parts.buttons)
        ? parts.buttons.filter((button): button is CardButton => isObject(button) && typeof button.text === 'string' && typeof button.tap === 'string')
        : [];
    const choice = isObject(parts.choice) && Array.isArray(parts.choice.options) && typeof parts.choice.tap === 'string' ? parts.choice : null;
    const input = isObject(parts.input) && typeof parts.input.submit === 'string' ? parts.input : null;
    return { buttons, choice, input };
}

/** Whether there is anything to answer with. */
export const answerable = (answers: AnswersView): boolean => answers.buttons.length > 0 || (answers.choice?.options.length ?? 0) > 0 || !!answers.input;

/**
 * What a question's card asks to allow, a line each: the command an agent wants to run, the sum of a purchase. Whoever
 * allows in place shows what (the hand check of 23.12: «Разрешить» stood under «хочет выполнить команду» with no
 * command): the pill, the desk's «Ждёт вашего «да»».
 */
export function cardRows(card: ClientCardView['card']): string[] {
    const rows = Array.isArray(card.rows) ? (card.rows as Array<{ text?: unknown; value?: unknown }>) : [];
    const words = (each: unknown) => (typeof each === 'string' ? each.trim() : '');
    return rows.map((row) => [words(row?.text), words(row?.value)].filter(Boolean).join(' · ')).filter(Boolean);
}

/** The answer a button gives (`with.answer`): `yes`, `fit`, `no`, `later`… */
export const answerOf = (button: CardButton): string | undefined => {
    const given = isObject(button.with) ? button.with.answer : undefined;
    return typeof given === 'string' ? given : undefined;
};

/**
 * The hub's feed without the buttons that lead to a page of the cabinet where one pays (`account`): the panel inside a
 * phone's app shows none (docs/plans/cloud-subscription.md, stage 5; the stores let such a link stand in some countries
 * only). Choosing a key of one's own is no payment and stays.
 */
export function withoutPages(now: ClientNowView): ClientNowView {
    const pays = (button: CardButton) => button.tap === 'account' && isObject(button.with) && button.with.page !== 'key';
    const of = (card: ClientCardView): ClientCardView => {
        const parts = card.card as CardData;
        if (!Array.isArray(parts.buttons) || !parts.buttons.some(pays)) return card;
        return { ...card, card: { ...card.card, buttons: parts.buttons.filter((button) => !pays(button)) } };
    };
    return { ...now, sections: now.sections.map((section) => ({ ...section, cards: section.cards.map(of) })) };
}

/** The hub's card of a work in its feed: `work:<id>`, in whatever section it stands. */
export function cardOfWork(now: ClientNowView | null, work: string): ClientCardView | null {
    const id = `work:${work}`;
    for (const section of now?.sections ?? []) {
        const found = section.cards.find((card) => card.id === id);
        if (found) return found;
    }
    return null;
}
