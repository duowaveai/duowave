// A card in a place by the table of places (places.ts): the parts drawn there, and the words that stand for the rest
// (docs/architecture/cards.md, «The places»: a part is never left out silently). The words are made from the part in
// the panel's language. The voice's own words come from the hub (the card's `say`, or its words made by the hub).

import { tr } from '../i18n';
import type { CardData } from './parts';
import { partsOf, placeOf, type Place } from './places';

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);
const listOf = (value: unknown): Array<Record<string, unknown>> => (Array.isArray(value) ? value.filter(isObject) : []);
const text = (value: unknown): string => (typeof value === 'string' ? value.trim() : typeof value === 'number' ? String(value) : '');
const numbersOf = (value: unknown): number[] => (Array.isArray(value) ? value.filter((point): point is number => typeof point === 'number' && Number.isFinite(point)) : []);
const joined = (values: string[], most = 3): string => {
    const kept = values.filter(Boolean);
    if (kept.length <= most) return kept.join(', ');
    return `${kept.slice(0, most).join(', ')} ${tr.cards.andMore(kept.length - most)}`;
};
const percent = (value: number, total: number): string => `${Math.round((value / total) * 100)} %`;

/** Shares as words: «Еда 44 %, Дорога 24 %». */
function sharesWords(parts: unknown): string {
    const kept = listOf(parts).filter((part) => typeof part.value === 'number' && part.value > 0);
    const total = kept.reduce((sum, part) => sum + (part.value as number), 0);
    return total > 0 ? joined(kept.map((part) => `${text(part.label)} ${percent(part.value as number, total)}`)) : '';
}

/** The words of one part, made from its data; empty when it has none to say. */
export function wordsOf(part: string, value: unknown): string {
    switch (part) {
        case 'big':
        case 'cap':
        case 'empty':
        case 'say':
            return text(value);
        case 'delta':
            return isObject(value) ? text(value.text) : '';
        case 'line':
        case 'bars': {
            const points = isObject(value) ? numbersOf(value.points) : [];
            if (points.length === 0) return '';
            if (part === 'bars') return tr.cards.barsLabel(points.join(', '));
            return tr.cards.lineLabel(String(points[0]), String(points[points.length - 1]), String(Math.min(...points)), String(Math.max(...points)));
        }
        case 'series': {
            if (!isObject(value)) return '';
            const set = listOf(value.tabs)[0] ?? value;
            const unit = text(value.unit);
            return joined(
                listOf(set.lines).map((line) => {
                    const points = numbersOf(line.points);
                    const last = points[points.length - 1];
                    return last === undefined ? '' : `${text(line.name) || '·'} ${last}${unit ? ` ${unit}` : ''}`;
                }),
            );
        }
        case 'tiles':
            return joined(listOf(value).map((tile) => `${text(tile.label)} ${text(tile.value)}`.trim()));
        case 'picture':
            return isObject(value) ? text(value.caption) || tr.cards.words.picture : '';
        case 'model3d':
            return isObject(value) ? tr.cards.words.model3d(text(value.caption) || undefined) : '';
        case 'clocks':
            return joined(listOf(value).map((clock) => text(clock.label)));
        case 'rings':
            return joined(listOf(value).map((ring) => text(ring.label)));
        case 'shares':
            return isObject(value) ? sharesWords(value.parts) : '';
        case 'donut':
            return isObject(value) ? [text(value.value), text(value.text), sharesWords(value.parts)].filter(Boolean).join(', ') : '';
        case 'rows':
            return joined(listOf(value).map((row) => [text(row.text), text(row.value)].filter(Boolean).join(' ')));
        case 'feed':
            return joined(listOf(value).map((entry) => `${text(entry.who)}: ${text(entry.text)}`), 2);
        case 'items': {
            // The picked one first (docs/plans/projects-board.md, §8): «выбрано: TAP».
            const items = listOf(value);
            const picked = items.find((item) => item.picked === true);
            if (picked) return tr.cards.words.picked([text(picked.title), text(picked.sub), text(picked.value)].filter(Boolean).join(', '));
            return joined(items.map((item) => text(item.title)));
        }
        case 'table': {
            // The picked row's cells with their heads, else the first two rows by their first cell and «и ещё N».
            if (!isObject(value)) return '';
            const head = Array.isArray(value.head) ? value.head.map(text) : [];
            const rows = (Array.isArray(value.rows) ? value.rows : []).filter(Array.isArray).map((row: unknown[]) => row.map(text));
            const at = typeof value.picked === 'number' ? value.picked : -1;
            const row = rows[at];
            if (row) {
                const [name, ...rest] = row;
                const cells = rest.map((cell, index) => (head[index + 1] ? `${head[index + 1].toLowerCase()} ${cell}` : cell));
                return tr.cards.words.picked(cells.length > 0 ? `${name}: ${cells.join(', ')}` : name);
            }
            return joined(
                rows.map((cells) => cells[0] ?? ''),
                2,
            );
        }
        case 'file': {
            if (!isObject(value)) return '';
            const name = text(value.title) || text(value.address).split('/').pop() || '';
            return name || tr.cards.words.file;
        }
        case 'progress':
            if (!isObject(value)) return '';
            return text(value.text) || `${Math.round(Math.min(1, Math.max(0, Number(value.value) || 0)) * 100)} %`;
        case 'input':
            return isObject(value) ? text(value.placeholder) || tr.cards.fieldLabel : '';
        case 'buttons':
            return joined(listOf(value).map((button) => text(button.text)));
        case 'choice': {
            if (!isObject(value)) return '';
            const options = listOf(value.options);
            const picked = options.find((option) => option.id === value.selected);
            return picked ? text(picked.text) : joined(options.map((option) => text(option.text)));
        }
        case 'toggle':
            return isObject(value) ? (value.on ? tr.cards.words.on(text(value.text)) : tr.cards.words.off(text(value.text))) : '';
        default:
            return '';
    }
}

/**
 * A card's parts for a place: those drawn there, and the words of the rest, in the order of the parts. A part that
 * would send the card under an answer (`under`) gives its words too when the card is drawn inside one anyway. A 3D
 * model in the chat shows its poster as a picture, its words under it.
 */
export function inPlace(card: CardData, place: Place): { parts: CardData; words: string[] } {
    const fields = card as Record<string, unknown>;
    const drawn: Record<string, unknown> = {};
    const words: string[] = [];
    for (const part of partsOf(card)) {
        const shown = placeOf(part, place);
        if (shown === 'drawn') {
            drawn[part] = fields[part];
            continue;
        }
        if (shown !== 'words' && shown !== 'under') continue;
        const model = fields.model3d;
        if (part === 'model3d' && isObject(model) && isObject(model.poster) && fields.picture == null && placeOf('picture', place) === 'drawn')
            drawn.picture = { ...model.poster };
        const said = wordsOf(part, fields[part]);
        if (said) words.push(said);
    }
    return { parts: drawn as CardData, words };
}
