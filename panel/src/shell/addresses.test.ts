// The addresses of the apps' pages (addresses.ts): run with `node --test src/shell/addresses.test.ts` in panel/.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { addressesOf } from './addresses.ts';

const nobody = () => false;

test('a page keeps the name its app gave it', () => {
    assert.deepEqual(addressesOf('p-1', ['feed'], nobody), ['feed']);
    assert.deepEqual(addressesOf('p-1', ['feed', 'feed-settings'], nobody), ['feed', 'feed-settings']);
});

test('a page called as a place of the panel does not take it', () => {
    assert.deepEqual(addressesOf('p-1', ['chat'], nobody), ['app-p-1']);
    // Two of them, and an old name that leads to the settings.
    assert.deepEqual(addressesOf('p-1', ['desk', 'voice'], nobody), ['app-p-1', 'app-p-1-voice']);
});

test('two apps with one name both open: the first keeps it', () => {
    const taken = new Set<string>();
    const add = (app: string, pages: string[]) => {
        const list = addressesOf(app, pages, (name) => taken.has(name));
        for (const address of list) taken.add(address);
        return list;
    };
    assert.deepEqual(add('p-1', ['news']), ['news']);
    assert.deepEqual(add('p-2', ['news']), ['app-p-2']);
    assert.deepEqual(add('p-3', ['news', 'app-p-3']), ['app-p-3-news', 'app-p-3']);
});

test('the page of a window beside a page with a taken name', () => {
    assert.deepEqual(addressesOf('p-1', ['chat', 'app-p-1'], nobody), ['app-p-1-chat', 'app-p-1']);
    assert.deepEqual(new Set(addressesOf('p-1', ['chat', 'chat', 'chat'], nobody)).size, 3);
});
