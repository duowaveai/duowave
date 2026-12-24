// Private answers this screen shows (docs/plugins/AUTHORING.md, «Личные слова»): the words of a chat an app read out for
// one answer. The hub keeps a line in their place, so they live here, in the page's memory, while the page is open: a
// reload, another screen and the next day have the line. No DOM here: scripts/panel-check.ts reads it with node.

/** The answers kept in sight, the oldest go first. */
const MOST = 20;

const shown = new Map<string, string>();

/** The words of a private answer, by its request: its line in the chat shows them while the page is open. */
export function showHere(request: string, words: string): void {
    shown.delete(request);
    if (words) shown.set(request, words);
    for (const old of [...shown.keys()].slice(0, Math.max(0, shown.size - MOST))) shown.delete(old);
}

/** What this page still shows of a private answer; none, its line alone. */
export function shownHere(request: string | undefined): string | undefined {
    return request ? shown.get(request) : undefined;
}
