// The desk's grid (desk-cells.ts): run with `node --test src/screens/desk-cells.test.ts` in panel/.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { boxOf, type Cells, cellOrder, closed, type GridItem, columnsFor, convert, dropAt, firstFree, fits, flowed, keptFree, movedTo, nearestFree, nearestSize, pack, phoneOrder, phoneSize, resized, rightOf, settle, untangle } from './desk-cells.ts';

test('the four sizes have the boxes of the plan', () => {
    assert.deepEqual(boxOf('small'), { w: 168, h: 168 });
    assert.deepEqual(boxOf('wide'), { w: 352, h: 168 });
    assert.deepEqual(boxOf('tall'), { w: 168, h: 352 });
    assert.deepEqual(boxOf('large'), { w: 352, h: 352 });
});

test('a laptop window takes about twelve columns, a narrow one never fewer than four', () => {
    assert.equal(columnsFor(1088), 12);
    assert.equal(columnsFor(1200), 13);
    assert.equal(columnsFor(200), 4);
});

test('a widget fits only on free cells inside the columns', () => {
    const cells: Cells = { hub: { col: 0, row: 0, size: 'large' } };
    assert.equal(fits(cells, { col: 4, row: 0, size: 'wide' }, 12), true);
    assert.equal(fits(cells, { col: 3, row: 0, size: 'small' }, 12), false);
    assert.equal(fits(cells, { col: 10, row: 0, size: 'wide' }, 12), false);
    assert.equal(fits(cells, { col: 0, row: 0, size: 'small' }, 12, 'hub'), true);
});

test('a new widget takes the first free cells from the top left and keeps the holes of others', () => {
    const cells: Cells = { hub: { col: 0, row: 0, size: 'large' }, a: { col: 6, row: 0, size: 'small' } };
    assert.deepEqual(firstFree(cells, 'small', 12), { col: 4, row: 0 });
    assert.deepEqual(firstFree(cells, 'wide', 12), { col: 8, row: 0 });
    assert.deepEqual(firstFree(cells, 'large', 8), { col: 4, row: 2 });
});

test('a drop on taken cells goes to the nearest free ones', () => {
    const cells: Cells = { hub: { col: 0, row: 0, size: 'large' } };
    assert.deepEqual(nearestFree(cells, 'small', 12, { col: 2, row: 1 }), { col: 4, row: 1 });
    assert.deepEqual(nearestFree(cells, 'small', 12, { col: 1, row: 3 }), { col: 1, row: 4 });
});

test('reading order is rows top to bottom, then left to right', () => {
    const cells: Cells = { c: { col: 0, row: 2, size: 'small' }, b: { col: 4, row: 0, size: 'small' }, a: { col: 0, row: 0, size: 'small' } };
    assert.deepEqual(cellOrder(cells), ['a', 'b', 'c']);
});

test('packing puts each at the next free cells in its order', () => {
    const cells = pack(
        [
            { key: 'hub', size: 'large' },
            { key: 'a', size: 'wide' },
            { key: 'b', size: 'small' },
            { key: 'c', size: 'small' },
        ],
        8,
    );
    assert.deepEqual(cells.hub, { col: 0, row: 0, size: 'large' });
    assert.deepEqual(cells.a, { col: 4, row: 0, size: 'wide' });
    assert.deepEqual(cells.b, { col: 4, row: 2, size: 'small' });
    assert.deepEqual(cells.c, { col: 6, row: 2, size: 'small' });
});

test('widgets written over one another are set apart, the earlier one stays', () => {
    const cells: Cells = { a: { col: 0, row: 0, size: 'wide' }, b: { col: 2, row: 0, size: 'small' } };
    const apart = untangle(cells, 12);
    assert.deepEqual(apart.a, cells.a);
    assert.equal(fits({ a: apart.a }, apart.b, 12), true);
    const calm: Cells = { a: { col: 0, row: 0, size: 'small' } };
    assert.equal(untangle(calm, 12), calm);
});

test('an old widget takes the nearest of its sizes to how it was drawn', () => {
    assert.equal(nearestSize(300, 170, ['small', 'wide', 'tall', 'large']), 'wide');
    assert.equal(nearestSize(300, 420, ['small', 'wide', 'tall', 'large']), 'large');
    assert.equal(nearestSize(150, 160, ['small', 'wide', 'tall', 'large']), 'small');
    assert.equal(nearestSize(300, 420, ['small', 'wide']), 'wide');
});

test('an old desk is converted with the hub first and the rest in the reading order of their places', () => {
    const cells = convert(
        [
            { key: 'late', place: { x: -400, y: 300, h: 170 }, sizes: ['small', 'wide', 'large'], size: 'small' },
            { key: 'hub', sizes: ['large'], size: 'large', first: true },
            { key: 'early', place: { x: 320, y: -100, h: 400 }, sizes: ['small', 'wide', 'large'], size: 'small' },
            { key: 'unplaced', sizes: ['small'], size: 'small' },
        ],
        12,
    );
    assert.deepEqual(cells.hub, { col: 0, row: 0, size: 'large' });
    assert.deepEqual(cells.early, { col: 4, row: 0, size: 'large' });
    assert.deepEqual(cells.late, { col: 8, row: 0, size: 'wide' });
    assert.deepEqual(cells.unplaced, { col: 8, row: 2, size: 'small' });
    assert.equal(rightOf(cells), 12);
});

test('a narrow window shows the widgets in reading order without going back into a hole', () => {
    const cells: Cells = {
        hub: { col: 0, row: 0, size: 'large' },
        a: { col: 4, row: 0, size: 'large' },
        b: { col: 8, row: 0, size: 'small' },
    };
    const shown = flowed(cells, 6);
    assert.deepEqual(shown.hub, { col: 0, row: 0, size: 'large' });
    assert.deepEqual(shown.a, { col: 0, row: 4, size: 'large' });
    assert.deepEqual(shown.b, { col: 4, row: 4, size: 'small' });
});

test('a narrow window flows the dashed tile with the widgets: it lies on none of them (21.12)', () => {
    // The tile took the first free cells of the wide layout, at the right of the hub; the narrow window moved «a» there.
    const cells: Cells = {
        hub: { col: 0, row: 0, size: 'large' },
        draft: { col: 4, row: 0, size: 'wide' },
        a: { col: 8, row: 0, size: 'large' },
        b: { col: 4, row: 2, size: 'tall' },
    };
    const shown = flowed(cells, 8);
    const keys = Object.keys(shown);
    for (const one of keys)
        for (const other of keys)
            if (one < other) assert.ok(fits({ [one]: shown[one] }, shown[other], 8), `${one} and ${other} overlap`);
    assert.deepEqual(shown.draft, { col: 4, row: 0, size: 'wide' });
});

test('a kept widget stays, a new one takes the cells it asks for or the first free ones', () => {
    const items = [
        { key: 'hub', size: 'large' as const, sizes: ['large' as const] },
        { key: 'a', size: 'wide' as const, sizes: ['small' as const, 'wide' as const] },
        { key: 'made', size: 'wide' as const, sizes: ['wide' as const], want: { col: 4, row: 2 } },
        { key: 'b', size: 'small' as const, sizes: ['small' as const] },
    ];
    const { cells, moved } = settle(items, { hub: { col: 0, row: 0, size: 'large' }, a: { col: 4, row: 0, size: 'wide' } }, 12);
    assert.deepEqual(cells.made, { col: 4, row: 2, size: 'wide' });
    assert.deepEqual(cells.b, { col: 8, row: 0, size: 'small' });
    assert.deepEqual(Object.keys(moved).sort(), ['b', 'made']);
});

test('a widget keeps its cells right of a narrow window, and a size it no longer takes is changed in place', () => {
    const { cells, moved } = settle(
        [
            { key: 'far', size: 'small', sizes: ['small'] },
            { key: 'tile', size: 'small', sizes: ['small', 'wide', 'large'] },
        ],
        { far: { col: 14, row: 0, size: 'small' }, tile: { col: 0, row: 0, size: 'tall' } },
        6,
    );
    assert.deepEqual(cells.far, { col: 14, row: 0, size: 'small' });
    assert.equal(cells.tile.col, 0);
    assert.equal(cells.tile.row, 0);
    assert.notEqual(cells.tile.size, 'tall');
    assert.deepEqual(Object.keys(moved), ['tile']);
});

test('a size is taken only where it fits', () => {
    const cells: Cells = { a: { col: 0, row: 0, size: 'small' }, b: { col: 2, row: 0, size: 'small' } };
    assert.equal(resized(cells, 'a', 'wide', 12), null);
    assert.deepEqual(resized(cells, 'a', 'tall', 12), { col: 0, row: 0, size: 'tall' });
    assert.deepEqual(resized(cells, 'b', 'wide', 12), { col: 2, row: 0, size: 'wide' });
    // At the right edge there is no room: the window's columns end there.
    assert.equal(resized({ c: { col: 10, row: 0, size: 'small' } }, 'c', 'wide', 12), null);
});

test('the cells under the floating card stay free for new widgets, and the ones there stay', () => {
    // A card of 320 by 180 points at the top right of 12 columns: four columns, three rows kept free (two smalls down).
    const free = keptFree(320, 180, 12);
    assert.deepEqual(
        Object.values(free).map((cell) => `${cell.col},${cell.row}`),
        ['8,0', '10,0', '8,2', '10,2'],
    );
    const kept: Cells = { hub: { col: 0, row: 0, size: 'large' }, there: { col: 10, row: 0, size: 'small' } };
    const items: GridItem[] = [
        { key: 'hub', size: 'large', sizes: ['large'] },
        { key: 'there', size: 'small', sizes: ['small'] },
        { key: 'new', size: 'wide', sizes: ['wide'] },
    ];
    const { cells, moved } = settle(items, kept, 12, free);
    assert.deepEqual(cells.there, kept.there);
    assert.deepEqual(cells.new, { col: 4, row: 0, size: 'wide' });
    assert.deepEqual(Object.keys(moved), ['new']);
    const next = settle([...items, { key: 'b', size: 'wide', sizes: ['wide'] }], cells, 12, free);
    assert.deepEqual(next.cells.b, { col: 4, row: 2, size: 'wide' });
    // Converting an old desk goes around them too, and they are not in what is written.
    const old = convert([{ key: 'a', sizes: ['large'], size: 'large' }, { key: 'b', sizes: ['large'], size: 'large' }, { key: 'c', sizes: ['large'], size: 'large' }], 12, free);
    assert.deepEqual(Object.keys(old), ['a', 'b', 'c']);
    assert.deepEqual(old.c, { col: 0, row: 4, size: 'large' });
});

test('a widget does not grow or move under the floating card, and one that stood there may shrink or move out', () => {
    // Four columns and three rows kept free at the top right of 12 columns: 8–11 by 0–3.
    const free = keptFree(320, 180, 12);
    const cells: Cells = { a: { col: 6, row: 0, size: 'small' }, there: { col: 8, row: 0, size: 'large' } };
    // «a» growing wide would cover the card's cells.
    assert.equal(resized(cells, 'a', 'wide', 12, free), null);
    assert.deepEqual(resized(cells, 'a', 'tall', 12, free), { col: 6, row: 0, size: 'tall' });
    // The one under the card shrinks in place; growing is free of the card's cells it stands on.
    assert.deepEqual(resized(cells, 'there', 'small', 12, free), { col: 8, row: 0, size: 'small' });
    // A move: the card's cells it does not stand on are closed, the ones it stands on are not.
    const alone: Cells = { a: cells.a };
    assert.equal(fits({ ...alone, ...closed(free, alone.a) }, { col: 8, row: 4, size: 'small' }, 12, 'a'), true);
    assert.equal(fits({ ...alone, ...closed(free, alone.a) }, { col: 8, row: 2, size: 'small' }, 12, 'a'), false);
    const small: Cells = { b: { col: 10, row: 2, size: 'small' } };
    assert.equal(fits({ ...small, ...closed(free, small.b) }, { col: 10, row: 1, size: 'small' }, 12, 'b'), false);
    assert.equal(fits({ ...small, ...closed(free, small.b) }, { col: 10, row: 2, size: 'small' }, 12, 'b'), true);
});

test('on the phone a widget is one size smaller unless the person picked one there, and only in a size it takes', () => {
    assert.equal(phoneSize('wide', ['small', 'wide', 'tall', 'large']), 'small');
    assert.equal(phoneSize('large', ['small', 'wide', 'tall', 'large']), 'wide');
    assert.equal(phoneSize('small', ['small', 'wide']), 'small');
    assert.equal(phoneSize('tall', ['small', 'wide', 'tall', 'large']), 'tall');
    // A widget that does not take the smaller size keeps the computer's.
    assert.equal(phoneSize('wide', ['wide', 'large']), 'wide');
    // The person's own size on the phone wins, if the widget takes it.
    assert.equal(phoneSize('wide', ['small', 'wide', 'large'], 'large'), 'large');
    assert.equal(phoneSize('wide', ['small', 'wide'], 'large'), 'small');
});

test("the phone keeps the computer's reading order until it has its own, and a new widget goes first after the hub", () => {
    const cells: Cells = {
        hub: { col: 0, row: 0, size: 'large' },
        b: { col: 4, row: 0, size: 'small' },
        c: { col: 6, row: 0, size: 'small' },
        d: { col: 4, row: 2, size: 'wide' },
    };
    assert.deepEqual(phoneOrder(['hub', 'b', 'c', 'd'], cells, undefined, 'hub'), ['hub', 'b', 'c', 'd']);
    // New on the desk (no cells yet): right after the hub.
    assert.deepEqual(phoneOrder(['hub', 'b', 'c', 'd', 'new'], cells, undefined, 'hub'), ['hub', 'new', 'b', 'c', 'd']);
    // The phone's own order wins; a widget taken off drops out, a new one goes first after the hub.
    assert.deepEqual(phoneOrder(['hub', 'b', 'd', 'new'], cells, ['hub', 'd', 'c', 'b'], 'hub'), ['hub', 'new', 'd', 'b']);
    // The hub moved down on the phone stays there; a new one goes to the very top.
    assert.deepEqual(phoneOrder(['hub', 'b', 'new'], cells, ['b', 'hub'], 'hub'), ['new', 'b', 'hub']);
    // A desk nothing was placed on yet: the desk's own order, the hub first.
    assert.deepEqual(phoneOrder(['b', 'hub', 'c'], {}, undefined, 'hub'), ['hub', 'b', 'c']);
});

test('two small widgets stand in a row on the phone, and a dragged one takes the place of the one it is dropped on', () => {
    const order = [
        { key: 'hub', size: 'wide' as const },
        { key: 'weather', size: 'small' as const },
        { key: 'now', size: 'wide' as const },
        { key: 'money', size: 'small' as const },
    ];
    const cells = pack(order, 4);
    assert.deepEqual(cells.weather, { col: 0, row: 2, size: 'small' });
    assert.deepEqual(cells.money, { col: 2, row: 2, size: 'small' });
    assert.deepEqual(cells.now, { col: 0, row: 4, size: 'wide' });
    const keys = order.map((entry) => entry.key);
    assert.deepEqual(movedTo(keys, 'money', dropAt(keys, 'money', 'weather')), ['hub', 'money', 'weather', 'now']);
    assert.deepEqual(movedTo(keys, 'hub', dropAt(keys, 'hub', 'now')), ['weather', 'now', 'hub', 'money']);
    assert.deepEqual(movedTo(keys, 'now', dropAt(keys, 'now', null)), keys);
    assert.deepEqual(movedTo(keys, 'now', dropAt(keys, 'now', 'now')), keys);
});
