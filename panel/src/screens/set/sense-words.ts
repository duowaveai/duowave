// «Чутьё»'s thresholds in words — one source for «Настройки → Чутьё» and the night's «Чутьё учится» in «Память → За
// ночь». A key is `<kind>` or `<kind>:<lang>` (`agent`, `small:ru`, `seat:ru`); its name and its «about» are the
// dictionary's `keys[kind]` and `keyAbout[kind]` (tr.sense), a text or a function of the language, so a new kind needs
// one entry there. The numbers are written in the panel's language: 0.85 → «0,85». No DOM and no live `tr`: the words
// and the language come in, and panel-check runs it as it is.

import type { Messages } from '../../i18n';

type Words = Messages['sense'];
type Named = string | ((lang: string) => string);

function split(key: string): [string, string] {
    const [kind = '', lang = ''] = key.split(':');
    return [kind, lang];
}

/** A threshold's name: «Отдать агенту», «Малая модель · ru», «Место «Чутьё» · ru»; an unknown kind — its key. */
export function thresholdName(key: string, words: Pick<Words, 'keys'>): string {
    const [kind, lang] = split(key);
    const name = (words.keys as Record<string, Named | undefined>)[kind];
    return typeof name === 'function' ? name(lang) : (name ?? key);
}

/** What a threshold decides, in a line; an unknown kind — nothing. */
export function thresholdAbout(key: string, words: Pick<Words, 'keyAbout'>): string {
    const [kind] = split(key);
    return (words.keyAbout as Record<string, string | undefined>)[kind] ?? '';
}

/** A threshold's value in `language`: two decimals, its decimal mark. */
export function thresholdNumber(value: number, language: string): string {
    return new Intl.NumberFormat(language, { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(value);
}

/** A threshold's move: «Отдать агенту: 0,85 → 0,87». */
export function thresholdMove(key: string, from: number, to: number, words: Pick<Words, 'keys' | 'move'>, language: string): string {
    return words.move(thresholdName(key, words), thresholdNumber(from, language), thresholdNumber(to, language));
}
