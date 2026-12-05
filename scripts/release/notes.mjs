#!/usr/bin/env node
// "What's new" for the release feed (latest.json `notes`, feed.mjs): the bold headline of each entry in this version's
// part of CHANGELOG.md, one line each, at most LIMIT of them and a line for the rest. The panel shows them as plain
// lines under "Version X is available" (Settings → Updates and backups), so no Markdown goes in (issue #15).
//
//   node scripts/release/notes.mjs <version> [CHANGELOG.md] > notes.txt
//
// A version with no part of its own in the changelog (a prerelease, say) gets no notes: an empty output, not a failure.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const LIMIT = 8;

/** The entries of one version's part: each `- ` line with the lines that continue it, as one string. */
function entries(changelog, version) {
    const lines = changelog.split('\n');
    const start = lines.findIndex((line) => new RegExp(`^## ${version.replace(/\./g, '\\.')}(\\s|$)`).test(line));
    if (start < 0) return [];
    const found = [];
    for (const line of lines.slice(start + 1)) {
        if (line.startsWith('## ')) break;
        if (line.startsWith('- ')) found.push(line.slice(2));
        else if (found.length && /^\s+\S/.test(line)) found[found.length - 1] += ` ${line.trim()}`;
    }
    return found;
}

/** One entry's headline: its bold start with no Markdown and no closing full stop, or else its first sentence. */
function headline(entry) {
    const bold = /^\*\*(.+?)\*\*/.exec(entry);
    const text = bold ? bold[1] : entry.split(/(?<=\.)\s/)[0];
    return text.replace(/\*\*|`/g, '').replace(/\.$/, '').trim();
}

export function notesFor(changelog, version, limit = LIMIT) {
    const heads = entries(changelog, version.replace(/^v/, '')).map(headline).filter(Boolean);
    const lines = heads.slice(0, limit).map((head) => `• ${head}`);
    const rest = heads.length - limit;
    if (rest > 0) lines.push(`…and ${rest} more in the changelog`);
    return lines.join('\n');
}

if (import.meta.url === `file://${process.argv[1]}`) {
    const [version, file = fileURLToPath(new URL('../../CHANGELOG.md', import.meta.url))] = process.argv.slice(2);
    if (!version) {
        console.error('usage: notes.mjs <version> [CHANGELOG.md]');
        process.exit(2);
    }
    const notes = notesFor(readFileSync(file, 'utf8'), version);
    if (notes) process.stdout.write(`${notes}\n`);
}
