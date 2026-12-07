// The phrases on screen as a plain registry, with no DOM and no Preact, so scripts/panel-check.ts can test it. Each
// action a button names gets an id that stays the same while it is registered and is never reused in this page
// session. When no phrase on screen takes what was heard, the phrase goes to the gateway with `screenActions()`: the
// actions on screen now by id and first phrase. «Чутьё» may pick one of them (docs/plans/widgets-apps.md, §4,
// «Commands in any language»); the talk stream then sends `{type: 'action', id}` and `runAction` runs it as if its
// phrase had been said.

import type { OnScreenAction } from '../api';

interface Action {
    id: string;
    words: string[];
    run: (rest: string, phrase: string) => void;
    at: number;
    /** Whether the phrase is offered among the hints. */
    hint: boolean;
}

/** At most this many actions go to the gateway with a phrase. */
export const SCREEN_MAX = 30;

let next = 0;
const actions = new Map<string, Action>();

/** Words as they are compared: lower case, «ё» as «е», no marks, no «Алиса» at the start. */
export function plain(text: string): string {
    return text
        .toLowerCase()
        .replace(/ё/g, 'е')
        .replace(/[^\p{L}\p{N}\s-]/gu, ' ')
        .replace(/\s+/g, ' ')
        .trim()
        .replace(/^(алиса|яндекс)\s+/, '');
}

/** Register a button's phrases; gives back its id. A phrase starting with «~» is a word stem. */
export function addAction(words: string[], run: (rest: string, phrase: string) => void, hint = true): string {
    next += 1;
    const id = `a${next}`;
    actions.set(id, {
        id,
        words: words.map((word) => (word.startsWith('~') ? `~${plain(word.slice(1))}` : plain(word))),
        run,
        at: next,
        hint,
    });
    return id;
}

/** The button left the screen. */
export function dropAction(id: string): void {
    actions.delete(id);
}

/**
 * Which action on screen names what was heard: an exact phrase before the start of a phrase, a long one before a
 * short one, a newer button before an older one (a window above the desk).
 */
export function matchAction(heard: string): { run: () => void; phrase: string } | null {
    const said = plain(heard);
    if (!said) return null;
    let best: { action: Action; phrase: string; exact: boolean } | null = null;
    for (const action of actions.values()) {
        for (const word of action.words) {
            // A stem: «~показыв» takes a phrase whose first word starts with it.
            const stem = word.startsWith('~') ? word.slice(1) : null;
            const first = said.split(' ')[0];
            const phrase = stem && first.startsWith(stem) ? first : stem ? '' : word;
            if (!phrase) continue;
            const exact = said === phrase;
            if (!exact && !said.startsWith(`${phrase} `)) continue;
            const better =
                !best ||
                (exact && !best.exact) ||
                (exact === best.exact && phrase.length > best.phrase.length) ||
                (exact === best.exact && phrase.length === best.phrase.length && action.at > best.action.at);
            if (better) best = { action, phrase, exact };
        }
    }
    if (!best) return null;
    const { action, phrase } = best;
    const rest = said.slice(phrase.length).trim();
    return { run: () => action.run(rest, phrase), phrase };
}

/** The first phrase of an action that is not a stem. */
const firstPhrase = (action: Action): string | undefined => action.words.find((word) => word && !word.startsWith('~'));

/** The phrases on screen now that are offered as hints. */
export function visiblePhrases(): string[] {
    const seen = new Set<string>();
    for (const action of [...actions.values()].reverse()) if (action.hint && action.words[0] && !action.words[0].startsWith('~')) seen.add(action.words[0]);
    return [...seen];
}

/**
 * The actions on screen now for the gateway, hinted or not: the newest first, each by its id and first phrase (stems
 * skipped, an action with only stems left out), one action per phrase (the newest wins, as in `matchAction`), at most
 * `SCREEN_MAX`.
 */
export function screenActions(limit = SCREEN_MAX): OnScreenAction[] {
    const seen = new Set<string>();
    const list: OnScreenAction[] = [];
    for (const action of [...actions.values()].sort((a, b) => b.at - a.at)) {
        if (list.length >= limit) break;
        const words = firstPhrase(action);
        if (!words || seen.has(words)) continue;
        seen.add(words);
        list.push({ id: action.id, words });
    }
    return list;
}

/** Run the action with this id as if its phrase had been said; false when it is no longer on screen. */
export function runAction(id: string): boolean {
    const action = actions.get(id);
    if (!action) return false;
    action.run('', firstPhrase(action) ?? '');
    return true;
}
