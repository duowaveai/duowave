import assert from 'node:assert/strict';
import { test } from 'node:test';

import { strongestHue } from './hue.ts';

const paint = (...parts: Array<[number, number[]]>): number[] => parts.flatMap(([times, pixel]) => Array.from({ length: times }, () => pixel).flat());

test('the colour is the fullest one the picture has most of', () => {
    assert.equal(strongestHue(paint([60, [200, 30, 40, 255]], [20, [20, 60, 200, 255]])), 'rgb(200, 30, 40)');
    // Much pale blue does not beat a full green.
    assert.equal(strongestHue(paint([60, [225, 230, 250, 255]], [30, [20, 160, 70, 255]])), 'rgb(20, 160, 70)');
});

test('a grey, a clear or an all but grey picture has no colour', () => {
    assert.equal(strongestHue(paint([50, [128, 128, 128, 255]])), null);
    assert.equal(strongestHue(paint([50, [200, 30, 40, 20]])), null);
    assert.equal(strongestHue(paint([500, [240, 240, 240, 255]], [3, [200, 30, 40, 255]])), null);
    assert.equal(strongestHue([]), null);
});
