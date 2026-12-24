// The languages a character is offered in (docs/plans/catalog-before-launch.md, stage 1): apart from the filters, so that
// panel-check runs it without the interface's texts.

import type { CatalogEntry } from '../api';

/**
 * Whether a package is offered to an interface in `language`: a character speaks it as itself, or is installed here
 * already; anything else always. `speaks` names the character's own languages. `languages` also names those its card is
 * only translated into: from an older gateway, which sends no `speaks`, only the first of them is its own. A package
 * that names none speaks `source`.
 */
export function offeredIn(entry: Pick<CatalogEntry, 'kind' | 'languages' | 'speaks' | 'installed'>, language: string, source: string): boolean {
    if (entry.kind !== 'character' || entry.installed) return true;
    return (entry.speaks ?? [entry.languages?.[0] ?? source]).includes(language);
}

/**
 * The languages a character's page names, by code: the interface's first, then English, then the others as they come.
 * More than four are not cut off without a word: two are named, and `more` says how many are left.
 */
export function namedLanguages(codes: string[], language: string): { named: string[]; more: number } {
    const first = [language, 'en'].filter((code, at, all) => codes.includes(code) && all.indexOf(code) === at);
    const order = [...first, ...codes.filter((code) => !first.includes(code))];
    const named = order.length > 4 ? order.slice(0, 2) : order;
    return { named, more: order.length - named.length };
}
