// The hub's scene (dash-scene.ts): run with `node --test src/screens/dash-scene.test.ts` in panel/.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { CHIP, chipsOf, CIRCLE, sceneOf } from './dash-scene.ts';

const shown = (width: number, room: number, boxed = false) => {
    const scene = sceneOf(width, room, boxed);
    return scene.height * scene.scale;
};

test('the hub in its cells fits its box, whatever room the lines leave it', () => {
    for (const width of [300, 336, 390, 480])
        for (let room = 120; room <= 420; room += 3) assert.ok(shown(width, room, true) <= room + 0.5, `${width} wide, ${room} high: ${shown(width, room, true)}`);
});

test('the large hub with its sign under the ring: the capsule inside the box (21.12)', () => {
    // 336 = the large cells (352) less the frame's padding; 302 = less the folded «Поток запросов» too.
    assert.ok(shown(336, 302, true) <= 302);
    assert.ok(shown(336, 336, true) <= 336);
});

test('with room enough the box changes nothing', () => {
    assert.deepEqual(sceneOf(390, 900, true), sceneOf(390, 900));
});

test('on a screen the orbit stops at its least and the rest scrolls, as before', () => {
    assert.ok(shown(336, 150) > 150);
});

test('the chips beside the hearing and the voice stay inside the scene and off its circles (28.12)', () => {
    for (const width of [300, 336, 390, 430, 480, 900]) {
        const scene = sceneOf(width, 336, true);
        const { word, turbo } = chipsOf(scene);
        assert.ok(word >= 0 && word + CHIP < scene.nodes.ear.x - CIRCLE / 2, `${width}: the left one at ${word}`);
        assert.ok(turbo + CHIP <= scene.width && turbo > scene.nodes.voice.x + CIRCLE / 2, `${width}: the right one at ${turbo}`);
    }
});
