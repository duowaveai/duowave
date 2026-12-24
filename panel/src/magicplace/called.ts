// The word that calls the home or a character (docs/plugins/AUTHORING.md, «Слово дома и слова персонажей»): apart from the
// install plan, so that panel-check runs it without the interface's texts.

import type { CatalogEntry } from '../api';

/** The word of an activator app: as the hub says it, from an older one by its title, «Слово «Джарвис» (демо)» → «Джарвис». */
export function wordOf(entry: Pick<CatalogEntry, 'permissions' | 'title' | 'word'>): string | null {
    if (!(entry.permissions ?? []).includes('call:system/activator')) return null;
    return entry.word ?? /«([^»]+)»/.exec(entry.title)?.[1] ?? null;
}

/** How a character is called: the word, what has to listen for it, and whose switch that is. */
export interface CalledBy {
    word: string;
    /** The app that hears it. */
    app: CatalogEntry;
    /** The package that is switched on for this word to listen: the app, or the character that brings the word. */
    id: string;
    /** `own`: from the character's package; `apart`: an app of its own came with it; `home`: it has none, this is the home's. */
    whose: 'own' | 'apart' | 'home';
}

/**
 * The word a character is called by: an app apart that is its pair, else the word in its package, which the home's word
 * app hears, else the home's own. A speaker is called «Алиса» by itself: a character without a word brings no app there.
 * `entry` null: a character of the hub itself.
 */
export function calledBy(entry: CatalogEntry | null, all: CatalogEntry[], atSpeaker: boolean): CalledBy | null {
    const own = entry?.kind === 'character' ? (entry.word ?? null) : null;
    const pairs = (entry?.companions ?? []).map((pair) => all.find((item) => item.id === pair.id));
    // It came apart before its character brought it: where that app still stands, it hears the word.
    const former = own ? all.find((item) => !!item.installed && !item.characterWords && wordOf(item)?.toLowerCase() === own.toLowerCase()) : undefined;
    const apart = pairs.find((item) => !!item && !!wordOf(item)) ?? former;
    if (apart) return { word: wordOf(apart) as string, app: apart, id: apart.id, whose: 'apart' };
    const apps = all.filter((item) => item.characterWords && !!wordOf(item));
    const app = apps.find((item) => !!item.installed) ?? apps.find((item) => item.state === 'available') ?? apps[0];
    if (!app) return null;
    if (own && entry) return { word: own, app, id: entry.id, whose: 'own' };
    return atSpeaker ? null : { word: wordOf(app) as string, app, id: app.id, whose: 'home' };
}
