// The percent of an install (progress.ts): `node --test panel/src/magicplace/progress.test.ts`.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { percentOf } from './progress.ts';
import type { Paced } from './progress.ts';

const at = 1_000_000;
const step = (state: Paced['state'], seconds: number, more: Partial<Paced> = {}): Paced => ({ state, seconds, ...more });

test('nothing done yet is zero, everything done is a hundred', () => {
    assert.equal(percentOf([step('wait', 5), step('wait', 5)], at), 0);
    assert.equal(percentOf([step('done', 5), step('skip', 5), step('later', 5)], at), 100);
});

test('a finished step counts by the time it takes, not by its number', () => {
    // The app is in, its voice of four gigabytes is not: far from half.
    assert.equal(percentOf([step('done', 5), step('wait', 495)], at), 1);
});

test('a download with its own percent moves the whole by it', () => {
    assert.equal(percentOf([step('done', 10), step('run', 80, { percent: 50 }), step('wait', 10)], at), 50);
});

test('a step without a number fills slowly and never ends by itself', () => {
    const one = (gone: number) => percentOf([step('run', 10, { since: at - gone })], at);
    assert.equal(one(0), 0);
    assert.ok(one(5_000) > 20 && one(5_000) < 50);
    assert.ok(one(10_000) > one(5_000));
    assert.ok(one(3_600_000) <= 94);
});

test('the number never goes back', () => {
    assert.equal(percentOf([step('run', 10, { percent: 10 })], at, 40), 40);
    assert.equal(percentOf([step('fail', 10), step('wait', 10)], at, 40), 40);
});

test('a hundred is only for the end', () => {
    assert.equal(percentOf([step('run', 10, { percent: 100 })], at), 99);
    assert.equal(percentOf([step('done', 1000), step('run', 1, { percent: 99 })], at), 99);
});
