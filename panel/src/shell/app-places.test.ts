// The places of the apps in the menu (app-places.ts): run with `node --test src/shell/app-places.test.ts` in panel/.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
    type AppPlaces,
    DOCK_NARROW,
    DOCK_WIDE,
    KEEP,
    type PlacedApp,
    SIDE_ROWS,
    fold,
    moveRow,
    put,
    readPlaces,
    reorder,
    setQuiet,
    settle,
    setupRows,
    switchRow,
} from './app-places.ts';

const NONE: AppPlaces = { side: [], dock: [], seen: [] };
const app = (id: string, more: Partial<PlacedApp> = {}): PlacedApp => ({ id, title: id, builtIn: false, ...more });

test('a new app stands at the left, a built-in one waits in the setup', () => {
    const places = settle(NONE, [app('feed'), app('radio', { builtIn: true })]);
    assert.deepEqual(places, { side: ['feed'], dock: [], seen: ['feed', 'radio'] });
});

test('a personal app somebody else installed waits in the setup, and stands where the person puts it', () => {
    const places = settle(NONE, [app('mail', { others: true, dock: true })]);
    assert.deepEqual(places, { side: [], dock: [], seen: ['mail'] });
    const chosen = put(places, 'side', 'mail', true);
    assert.equal(settle(chosen, [app('mail', { others: true, dock: true })]), chosen);
});

test('nothing new: the very same layout, so nothing is written', () => {
    const places: AppPlaces = { side: ['feed'], dock: [], seen: ['feed'] };
    assert.equal(settle(places, [app('feed')]), places);
    assert.equal(settle(places, []), places);
});

test('an app taken away does not come back by itself, nor after a second install', () => {
    const away = put(settle(NONE, [app('feed', { dock: true })]), 'side', 'feed', false);
    const out = put(away, 'dock', 'feed', false);
    assert.deepEqual(out, { side: [], dock: [], seen: ['feed'] });
    // Removed from the hub, then installed again.
    assert.equal(settle(settle(out, []), [app('feed', { dock: true })]), out);
});

test('«После установки ставить» is above what the app asks', () => {
    const asks = [app('feed', { dock: true })];
    assert.deepEqual(settle({ ...NONE, after: 'side' }, asks), { side: ['feed'], dock: [], after: 'side', seen: ['feed'] });
    assert.deepEqual(settle({ ...NONE, after: 'none' }, asks), { side: [], dock: [], after: 'none', seen: ['feed'] });
    assert.deepEqual(settle(NONE, asks), { side: ['feed'], dock: ['feed'], seen: ['feed'] });
});

test('an app that asks for the bottom gets it only while a cell is free on every screen', () => {
    const one: AppPlaces = { side: [], dock: ['a'], seen: ['a'] };
    assert.deepEqual(settle(one, [app('a'), app('b', { dock: true })]).dock, ['a', 'b']);
    const full: AppPlaces = { side: [], dock: ['a', 'b'], seen: ['a', 'b'] };
    assert.deepEqual(settle(full, [app('c', { dock: true })]), { side: ['c'], dock: ['a', 'b'], seen: ['a', 'b', 'c'] });
    // Three at once: the first two by name.
    assert.deepEqual(settle(NONE, [app('z', { dock: true }), app('y', { dock: true }), app('x', { dock: true })]).dock, ['x', 'y']);
    assert.equal(fold(settle(NONE, [app('z', { dock: true }), app('y', { dock: true }), app('x', { dock: true })]).dock, DOCK_NARROW).under.length, 0);
});

test('an app that is away for now keeps its place', () => {
    const places: AppPlaces = { side: ['feed', 'away', 'vpn'], dock: ['away'], seen: ['feed', 'away', 'vpn'] };
    const next = settle(places, [app('feed'), app('vpn'), app('models')]);
    assert.deepEqual(next.side, ['feed', 'away', 'vpn', 'models']);
    assert.deepEqual(next.dock, ['away']);
    // The person moves what they see: the one away stays where it stood among them.
    assert.deepEqual(reorder(next, 'side', ['models', 'feed', 'vpn']).side, ['models', 'away', 'feed', 'vpn']);
});

test('two browsers settle the same apps to the same layout, whatever order they came in', () => {
    const apps = [app('p-2', { title: 'Лента', dock: true }), app('p-1', { title: 'VPN' }), app('p-3', { title: 'лента', dock: true }), app('p-0', { title: 'Радио', builtIn: true })];
    const one = settle(NONE, apps);
    assert.deepEqual(settle(NONE, [...apps].reverse()), one);
    assert.deepEqual(one.side, ['p-1', 'p-2', 'p-3']);
    // The second browser reads what the first one wrote: nothing to do.
    assert.equal(settle(readPlaces(JSON.parse(JSON.stringify(one))), apps).side.length, 3);
});

test('a hub that does not say which apps are built in settles nothing', () => {
    const old = [app('feed', { builtIn: undefined }), app('radio', { builtIn: undefined })];
    assert.equal(settle(NONE, old), NONE);
    // The person's own word works there too, and counts as seen after its update.
    const chosen = put(NONE, 'side', 'radio', true);
    assert.deepEqual(settle(chosen, [app('radio', { builtIn: true })]), chosen);
});

test('a list grown too long drops the apps that are gone, the oldest first, and never one that is here', () => {
    const old = Array.from({ length: KEEP }, (_, n) => `old-${n}`);
    const places: AppPlaces = { side: ['here', ...old.slice(0, KEEP - 1)], dock: [], seen: ['here', ...old.slice(0, KEEP - 1)] };
    const next = settle(places, [app('here'), app('new-1'), app('new-2')]);
    assert.equal(next.side.length, KEEP);
    assert.equal(next.seen.length, KEEP);
    assert.ok(next.side.includes('here') && next.side.includes('new-1') && next.side.includes('new-2'));
    assert.ok(!next.side.includes('old-0') && !next.side.includes('old-1') && next.side.includes('old-2'));
});

test('switching on puts at the end, switching on twice changes nothing', () => {
    const on = put(put(NONE, 'dock', 'a', true), 'dock', 'b', true);
    assert.deepEqual(on.dock, ['a', 'b']);
    assert.deepEqual(put(on, 'dock', 'a', true).dock, ['a', 'b']);
    assert.deepEqual(put(on, 'dock', 'a', false).dock, ['b']);
    assert.deepEqual(on.side, []);
});

test('the setup: the apps that stand here in their order, then the others by name', () => {
    const apps = [app('a', { title: 'Weather' }), app('b', { title: 'Garden' }), app('c', { title: 'Feed' }), app('d', { title: 'Calendar' })];
    const places: AppPlaces = { side: ['c', 'gone', 'a'], dock: [], seen: ['a', 'b', 'c', 'd', 'gone'] };
    assert.deepEqual(setupRows(places, 'side', apps, []), ['c', 'a', 'd', 'b']);
    assert.deepEqual(setupRows(places, 'dock', apps, []), ['d', 'c', 'b', 'a']);
    assert.deepEqual(setupRows(places, 'side', [], []), []);
});

test('the setup: a switched app stays under the finger', () => {
    const apps = ['a', 'b', 'c', 'd'].map((id) => app(id));
    const places: AppPlaces = { side: ['a', 'b', 'c'], dock: [], seen: ['a', 'b', 'c', 'd'] };
    const rows = setupRows(places, 'side', apps, []);
    const off = switchRow(places, 'side', 'a', false, rows);
    assert.deepEqual(off.side, ['b', 'c']);
    assert.deepEqual(setupRows(off, 'side', apps, rows), ['a', 'b', 'c', 'd']);
    // On again: back where its row is, not at the end.
    assert.deepEqual(switchRow(off, 'side', 'a', true, rows).side, ['a', 'b', 'c']);
    assert.deepEqual(switchRow(off, 'side', 'd', true, rows).side, ['b', 'c', 'd']);
    // Opened anew, the ones that are off go under the others.
    assert.deepEqual(setupRows(off, 'side', apps, []), ['b', 'c', 'a', 'd']);
});

test('the setup: a row is moved, the one that is off too, and stands there once it is switched on', () => {
    const apps = ['a', 'b', 'c', 'd'].map((id) => app(id));
    const places: AppPlaces = { side: ['a', 'b', 'c'], dock: [], seen: ['a', 'b', 'c', 'd'] };
    assert.deepEqual(moveRow(['a', 'b', 'c', 'd'], 0, 2), ['b', 'c', 'a', 'd']);
    assert.deepEqual(moveRow(['a', 'b', 'c', 'd'], 3, 1), ['a', 'd', 'b', 'c']);
    assert.deepEqual(moveRow(['a', 'b'], 1, 1), ['a', 'b']);
    const rows = moveRow(setupRows(places, 'side', apps, []), 3, 1);
    const moved = reorder(places, 'side', rows);
    assert.deepEqual(moved.side, ['a', 'b', 'c']);
    assert.deepEqual(setupRows(moved, 'side', apps, rows), ['a', 'd', 'b', 'c']);
    assert.deepEqual(switchRow(moved, 'side', 'd', true, rows).side, ['a', 'd', 'b', 'c']);
});

test('the setup: an app that is away keeps its slot when the others are switched and moved', () => {
    const apps = ['a', 'c'].map((id) => app(id));
    const places: AppPlaces = { side: ['a', 'away', 'c'], dock: [], seen: ['a', 'away', 'c'] };
    const rows = moveRow(setupRows(places, 'side', apps, []), 1, 0);
    assert.deepEqual(reorder(places, 'side', rows).side, ['c', 'away', 'a']);
    const off = switchRow(places, 'side', 'a', false, ['a', 'c']);
    assert.deepEqual(off.side, ['away', 'c']);
});

test('the setup: rows come and go with the apps, and are laid out anew when another screen moved them', () => {
    const apps = ['a', 'b', 'c'].map((id) => app(id));
    const places: AppPlaces = { side: ['a', 'b'], dock: [], seen: ['a', 'b', 'c'] };
    const kept = ['a', 'c', 'b'];
    assert.deepEqual(setupRows(places, 'side', apps, kept), kept);
    // One was removed, one was installed and placed.
    assert.deepEqual(setupRows({ ...places, side: ['a', 'n'] }, 'side', [app('a'), app('c'), app('n')], ['a', 'c']), ['a', 'n', 'c']);
    // Another screen turned the order over.
    assert.deepEqual(setupRows({ ...places, side: ['b', 'a'] }, 'side', apps, kept), ['b', 'a', 'c']);
});

test('a number is hidden and shown again', () => {
    const quiet = setQuiet(NONE, 'feed', true);
    assert.deepEqual(quiet.quiet, ['feed']);
    assert.deepEqual(setQuiet(quiet, 'feed', false), NONE);
});

test('what is seen: 0, 1, 6, 7 and 20 apps at the left', () => {
    const list = (n: number) => Array.from({ length: n }, (_, i) => i);
    for (const n of [0, 1, 6]) assert.deepEqual(fold(list(n), SIDE_ROWS), { seen: list(n), under: [] });
    for (const n of [7, 20]) {
        const { seen, under } = fold(list(n), SIDE_ROWS);
        assert.equal(seen.length, 5);
        assert.equal(under.length, n - 5);
    }
});

test('what is seen: 0, 2, 4, 5 and 20 apps at the bottom, on a computer and on a phone', () => {
    const list = (n: number) => Array.from({ length: n }, (_, i) => i);
    const split = (n: number, room: number) => {
        const { seen, under } = fold(list(n), room);
        return [seen.length, under.length];
    };
    assert.deepEqual([0, 2, 4, 5, 20].map((n) => split(n, DOCK_WIDE)), [[0, 0], [2, 0], [4, 0], [3, 2], [3, 17]]);
    assert.deepEqual([0, 2, 4, 5, 20].map((n) => split(n, DOCK_NARROW)), [[0, 0], [2, 0], [1, 3], [1, 4], [1, 19]]);
});

test('anything else in the memory reads as an empty layout', () => {
    for (const value of [undefined, null, 'x', 4, [], { side: 'a', dock: [1, null, ''], seen: {} }]) assert.deepEqual(readPlaces(value), NONE);
    assert.deepEqual(readPlaces({ side: ['a', 'a', 'b'], dock: ['b'], after: 'dock', seen: ['a'], quiet: [] }), { side: ['a', 'b'], dock: ['b'], seen: ['a'] });
    assert.deepEqual(readPlaces({ after: 'none', quiet: ['a'] }), { side: [], dock: [], after: 'none', seen: [], quiet: ['a'] });
});
