#!/usr/bin/env node
// notes.mjs against a made-up changelog and the real one.
//
//   node scripts/release/notes-check.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { LIMIT, notesFor } from './notes.mjs';

const changelog = `# Changelog

## Unreleased

- **Not out yet.** Nothing.

## 1.2.0 — 01.01.2027

- **The first thing works.** A longer text that goes on
  over two lines, with **bold** inside.
- **"A quoted one" is kept**, and the rest after it goes.
- A line with no bold start. Its second sentence goes.

## 1.1.0 — 01.12.2026

- **Older.** Not taken.
`;

let failures = 0;
function check(what, body) {
    try {
        body();
        console.log(`ok ${what}`);
    } catch (error) {
        failures += 1;
        console.log(`FAIL ${what}: ${error.message}`);
    }
}

check('one line per entry of its own version, no Markdown', () =>
    assert.equal(
        notesFor(changelog, 'v1.2.0'),
        '• The first thing works\n• "A quoted one" is kept\n• A line with no bold start',
    ));
check('a version with no part of its own gets nothing', () =>
    assert.equal(notesFor(changelog, '1.3.0-rc.1'), ''));
check('a version is not taken for a longer one', () => assert.equal(notesFor(changelog, '1.2'), ''));
check('past the limit, a line counts the rest', () => {
    const many = `## 2.0.0\n\n${Array.from({ length: LIMIT + 3 }, (_, n) => `- **Entry ${n + 1}.** Text.`).join('\n')}\n`;
    const lines = notesFor(many, '2.0.0').split('\n');
    assert.equal(lines.length, LIMIT + 1);
    assert.equal(lines.at(-1), '…and 3 more in the changelog');
});
check('every released version of the real changelog gives notes without Markdown', () => {
    const real = readFileSync(fileURLToPath(new URL('../../CHANGELOG.md', import.meta.url)), 'utf8');
    const versions = [...real.matchAll(/^## (\d+\.\d+\.\d+) /gm)].map((match) => match[1]);
    assert.ok(versions.length > 10);
    for (const version of versions) {
        const notes = notesFor(real, version);
        assert.ok(notes.startsWith('• '), `${version}: no notes`);
        assert.ok(!/\*\*|`/.test(notes), `${version}: Markdown left in «${notes}»`);
    }
});

if (failures) process.exit(1);
