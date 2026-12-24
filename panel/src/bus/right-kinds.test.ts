import assert from 'node:assert/strict';
import { test } from 'node:test';

import { goesOut, groupRights, isHard, newRights, rightSpot, siteName } from './right-kinds.ts';

test('every site of an app is one line', () => {
    const groups = groupRights(['call:system/voice', 'net:www.youtube.com', 'net:*.googlevideo.com', 'net:github.com']);
    assert.deepEqual(
        groups.map((group) => group.kind),
        ['voice', 'net'],
    );
    assert.deepEqual(groups[1].what, ['www.youtube.com', '*.googlevideo.com', 'github.com']);
    assert.equal(groups[1].raw.length, 3);
});

test('what reaches far stands first, the rest keeps the order of the app', () => {
    const kinds = groupRights(['call:system/voice', 'call:system/brain', 'call:system/voice/cloud', 'net:example.com', 'call:system/mic']).map((group) => group.kind);
    assert.deepEqual(kinds, ['cloud', 'mic', 'voice', 'brain', 'net']);
});

test('a right of two steps towards one place is one line', () => {
    const groups = groupRights(['call:system/player', 'listen:system/player']);
    assert.equal(groups.length, 1);
    assert.deepEqual(groups[0].raw, ['call:system/player', 'listen:system/player']);
});

test('the whole home folder is far, one folder of it is not', () => {
    assert.equal(rightSpot('edit:files/home/*').kind, 'folders');
    assert.equal(isHard(rightSpot('edit:files/home/*').kind), true);
    const one = groupRights(['edit:files/home/Documents/*', 'call:files/home/Photos/*']);
    assert.deepEqual(
        one.map((group) => [group.kind, group.what[0], group.edits]),
        [
            ['folder', 'files/home/Documents', true],
            ['folder', 'files/home/Photos', false],
        ],
    );
    assert.equal(isHard('folder'), false);
});

test('apps are one line, a connection is a line of its own', () => {
    const groups = groupRights(['call:app/notes', 'call:app/lists', 'call:mcp/notion/search', 'call:mcp/figma']);
    assert.deepEqual(
        groups.map((group) => [group.kind, group.what]),
        [
            ['apps', ['notes', 'lists']],
            ['mcp', ['notion']],
            ['mcp', ['figma']],
        ],
    );
});

test('every right the hub knows has a kind, an unknown one is kept as it is', () => {
    for (const name of ['call:device/screen', 'call:system/network', 'call:system/chat', 'listen:system/player', 'listen:device/midi', 'see:system/device']) assert.notEqual(rightSpot(name).kind, 'other', name);
    assert.deepEqual(rightSpot('call:system/tomorrow'), { kind: 'other', level: 'call', what: 'system/tomorrow' });
    assert.deepEqual(rightSpot('camera'), { kind: 'other', level: '', what: 'camera' });
});

test('only the internet and the cloud voice leave the home by themselves', () => {
    assert.equal(goesOut('net'), true);
    assert.equal(goesOut('cloud'), true);
    assert.equal(goesOut('brain'), false);
});

test('an update asks only for what the installed version did not have', () => {
    assert.deepEqual(newRights(['call:system/brain'], ['call:system/brain', 'net:example.com']), ['net:example.com']);
    assert.deepEqual(newRights(['call:system/brain'], []), []);
});

test('a site is named without its technical beginning', () => {
    assert.equal(siteName('*.googlevideo.com'), 'googlevideo.com');
    assert.equal(siteName('www.youtube.com'), 'youtube.com');
    assert.equal(siteName('radio.garden'), 'radio.garden');
});
