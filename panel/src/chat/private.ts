// Private answers this screen shows (docs/plugins/AUTHORING.md, «Личные слова»): the words of a chat an app read out for
// one answer. The hub keeps a line in their place, so they live here, in the page's memory, while the page is open: a
// reload, another screen and the next day have the line. No DOM here: scripts/panel-check.ts reads it with node.

import type { ResultView } from '../api';

/** What a private answer shows here: its words and the pictures that came with them. */
export interface Shown {
    words: string;
    things: ResultView[];
}

/** The answers kept in sight, the oldest go first. */
const MOST = 20;

const shown = new Map<string, Shown>();

/** The words of a private answer, by its request: its line in the chat shows them while the page is open. */
export function showHere(request: string, words: string, things: ResultView[] = []): void {
    shown.delete(request);
    if (words || things.length > 0) shown.set(request, { words, things });
    for (const old of [...shown.keys()].slice(0, Math.max(0, shown.size - MOST))) shown.delete(old);
}

/** What this page still shows of a private answer; none, its line alone. */
export function shownHere(request: string | undefined): Shown | undefined {
    return request ? shown.get(request) : undefined;
}
