// What the phones draw a card and the desk by (docs/plans/phone-cards/README.md): the parts a card shows in each size,
// the cells each widget takes, where a dragged one lands, the skies' colours. The panel's own functions write them, so
// the phones' tests hold the phones to the same rules; panel-check.ts fails when a file is not what the panel does now.
//
//     node panel/scripts/phone-cards.ts        writes docs/plans/phone-cards/samples/{card-sizes,desk-places,…}.json

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { PARTS, shownAt } from '../src/cards/by-size.ts';
import { SKIES, SKY_COLORS } from '../src/cards/scenes.ts';
import { dropAt, movedTo, pack, PHONE_COLS, SIZES, type CellSize } from '../src/screens/desk-cells.ts';

export const SAMPLES = join(dirname(fileURLToPath(import.meta.url)), '../../docs/plans/phone-cards/samples');

const HEAD = ['big', 'delta', 'cap'];

/** Each sample card in each size: which of its parts are drawn, and where. */
function sizes(cards: Array<{ name: string; card: Record<string, unknown> }>): unknown[] {
    const seen = new Map<string, { present: string[]; head: boolean }>();
    for (const { card } of cards) {
        const present = Object.keys(card).filter((part) => (PARTS as readonly string[]).includes(part));
        const head = HEAD.some((part) => part in card);
        if (present.length > 0) seen.set(`${present.join()}|${head}`, { present, head });
    }
    // Two lists, a list that is first already, no list at all: what a tall card tells apart.
    for (const present of [['rows', 'items'], ['feed', 'table', 'buttons'], ['picture', 'progress', 'choice'], ['buttons', 'input', 'toggle', 'line']])
        for (const head of [true, false]) seen.set(`${present.join()}|${head}`, { present, head });
    return [...seen.values()].flatMap(({ present, head }) => SIZES.map((size) => ({ present, head, size, shown: shownAt(present, head, size) })));
}

const order = (...entries: CellSize[]): Array<{ key: string; size: CellSize }> => entries.map((size, index) => ({ key: String.fromCharCode(97 + index), size }));

const ORDERS = [
    order(),
    order('small'),
    order('small', 'small', 'small'),
    order('small', 'wide', 'small'),
    order('small', 'tall', 'small', 'small'),
    order('tall', 'small', 'wide', 'small'),
    order('large', 'small', 'wide', 'tall', 'small', 'small'),
    order('small', 'large', 'small', 'tall', 'wide', 'tall'),
];

/** Where each widget stands on the phone's four columns. */
function places(): unknown[] {
    return ORDERS.map((entries) => {
        const cells = pack(entries, PHONE_COLS);
        return { order: entries, cells: Object.fromEntries(entries.map(({ key }) => [key, { col: cells[key].col, row: cells[key].row }])) };
    });
}

/** The order after a widget was dragged: onto another it takes that one's place, onto nothing it goes to the end. */
export function moved(keys: string[], key: string, onto: string | null): string[] {
    return movedTo(keys, key, onto === null ? keys.length : dropAt(keys, key, onto));
}

function moves(): unknown[] {
    const keys = ['a', 'b', 'c', 'd'];
    const asked: Array<[string, string | null]> = [['a', 'c'], ['a', 'b'], ['d', 'a'], ['c', 'b'], ['b', 'b'], ['b', null], ['d', null], ['a', 'd'], ['b', 'gone']];
    return asked.map(([key, onto]) => ({ order: keys, key, onto, then: moved(keys, key, onto) }));
}

/** Every file, by its name. */
export function phoneFiles(): Record<string, unknown> {
    const cards = JSON.parse(readFileSync(join(SAMPLES, 'cards.json'), 'utf8')) as Array<{ name: string; card: Record<string, unknown> }>;
    return {
        'card-sizes.json': sizes(cards),
        'desk-places.json': places(),
        'desk-moves.json': moves(),
        'skies.json': Object.fromEntries(SKIES.map((sky) => [sky, SKY_COLORS[sky]])),
    };
}

/** A list with an entry a line, an object with a field a line: short to read and to compare. */
export function written(value: unknown): string {
    if (Array.isArray(value)) return `[\n${value.map((entry) => `  ${JSON.stringify(entry)}`).join(',\n')}\n]\n`;
    const fields = Object.entries(value as object).map(([name, entry]) => `  ${JSON.stringify(name)}: ${JSON.stringify(entry)}`);
    return `{\n${fields.join(',\n')}\n}\n`;
}

if (process.argv[1] === fileURLToPath(import.meta.url))
    for (const [name, value] of Object.entries(phoneFiles())) writeFileSync(join(SAMPLES, name), written(value));
