// The words of the marks: a place as people read it. What was sent has the hub's own (`where`), what is gathered has
// these.

import { tr } from '../i18n';
import { clock, isCells, isPart, isSpot, isTime, isWords, type MarkPlace, type MarkView } from './model';

/** A quote beside a number, at most. */
const QUOTE = 60;

function quoted(text: string): string {
    const whole = text.replace(/\s+/g, ' ').trim();
    return `«${[...whole].length > QUOTE ? `${[...whole].slice(0, QUOTE).join('').trimEnd()}…` : whole}»`;
}

/** «0:28–0:34», «ячейки B4–C5», the first words of a quote; none for a spot of a picture, its small picture shows it. */
export function placeWords(place: MarkPlace | undefined): string | undefined {
    const t = tr.marks;
    if (isTime(place)) return place.to === undefined ? clock(place.at) : `${clock(place.at)}–${clock(place.to)}`;
    if (isSpot(place)) return place.page === undefined ? undefined : t.page(place.page);
    if (isWords(place)) return quoted(place.quote);
    if (isCells(place)) {
        const cells = place.to ? t.cells(place.from, place.to) : t.cell(place.from);
        return place.sheet ? `${place.sheet}, ${cells}` : cells;
    }
    if (isPart(place)) return place.text ? quoted(place.text) : t.part;
    return undefined;
}

/** What stands under a sent mark's words: what it became, when there is something to say. */
export function answerWords(mark: Pick<MarkView, 'state' | 'said'>): string {
    if (mark.said) return mark.said;
    return tr.marks.states[mark.state];
}
