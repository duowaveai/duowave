import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isFirst, stageOf, waitsFor } from './stage.ts';

test('what goes on now stands over everything else', () => {
    assert.equal(stageOf({ run: 'run', installed: false }), 'run');
    assert.equal(stageOf({ run: 'run', installed: true, update: true }), 'run');
    assert.equal(stageOf({ run: 'failed', installed: true, broken: true }), 'failed');
    assert.equal(stageOf({ run: 'done', installed: true, waits: true }), 'done');
});

test('an app that is not here can be put in, or cannot', () => {
    assert.equal(stageOf({ installed: false }), 'before');
    assert.equal(stageOf({ installed: false, blocked: true }), 'blocked');
    // Blocked for the next version, but it stands here already.
    assert.equal(stageOf({ installed: true, blocked: true }), 'have');
});

test('of an app that is here the page says what is most in the way', () => {
    assert.equal(stageOf({ installed: true }), 'have');
    assert.equal(stageOf({ installed: true, update: true }), 'update');
    assert.equal(stageOf({ installed: true, update: true, off: true }), 'off');
    assert.equal(stageOf({ installed: true, off: true, waits: true }), 'waits');
    assert.equal(stageOf({ installed: true, waits: true, broken: true }), 'broken');
});

test('what an app waits for is found by the names the hub gives, and by a refusal', () => {
    // As the hub answers: `waits` holds the titles of the fields, never their keys.
    const link = { key: 'ics', title: 'Ссылка на календарь (iCal, .ics)' };
    const token = { key: 'token', title: 'Ключ Todoist' };
    assert.deepEqual(waitsFor({ waits: [link.title], settings: [link, token] }), ['ics']);
    assert.deepEqual(waitsFor({ settings: [link, { ...token, refused: { status: 401 } }] }), ['token']);
    assert.deepEqual(waitsFor({ waits: [link.title], settings: [link, { ...token, refused: { status: 401 } }] }), ['ics', 'token']);
    assert.deepEqual(waitsFor({ waits: [], settings: [link, token] }), []);
    assert.deepEqual(waitsFor({ settings: [link] }), []);
    assert.deepEqual(waitsFor(null), []);
});

test('right after an install the page is still the first one, after an update it is not', () => {
    assert.equal(isFirst('before'), true);
    assert.equal(isFirst('blocked'), true);
    assert.equal(isFirst('run', 'install'), true);
    assert.equal(isFirst('done', 'install'), true);
    assert.equal(isFirst('failed', 'install'), true);
    assert.equal(isFirst('run', 'update'), false);
    assert.equal(isFirst('done', 'update'), false);
    // Chosen again, it stands here already: its page tells how to keep it.
    assert.equal(isFirst('run', 'choose'), false);
    assert.equal(isFirst('have'), false);
});
