// node --test src/cards/by-size.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { shownAt } from './by-size.ts';

test('small shows the head and the first part, in the drawing order', () => {
    assert.deepEqual(shownAt(['rows', 'line'], true, 'small'), { head: true, first: ['line'], beside: [], rows: 2 });
    assert.deepEqual(shownAt(['items'], false, 'small').first, ['items']);
    assert.deepEqual(shownAt([], true, 'small').first, []);
});

test('wide puts the second part beside the first', () => {
    const wide = shownAt(['line', 'rows', 'buttons'], true, 'wide');
    assert.deepEqual([wide.first, wide.beside, wide.rows], [['line'], ['rows'], 3]);
    assert.deepEqual(shownAt(['tiles'], true, 'wide').beside, []);
});

test('tall keeps a list under the first part, else the next part', () => {
    assert.deepEqual(shownAt(['line', 'tiles', 'rows'], true, 'tall').first, ['line', 'rows']);
    assert.deepEqual(shownAt(['items', 'input'], false, 'tall').first, ['items', 'input']);
    assert.deepEqual(shownAt(['picture', 'buttons'], false, 'tall').first, ['picture', 'buttons']);
    assert.equal(shownAt(['rows'], false, 'tall').rows, 7);
});

test('large shows every part', () => {
    assert.deepEqual(shownAt(['buttons', 'line', 'rows', 'input'], true, 'large').first, ['line', 'rows', 'input', 'buttons']);
});
