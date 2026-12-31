// Search and filters over the common list of who hears and who speaks (docs/plans/phone-live-voice.md, section 2): which
// filters are worth a place, and what is found under whom. Plain logic, checked by panel-check.

import type { ChoiceGroup, ChoiceItem, SpeechChoices } from '../api';

/** What a person asked for. Nothing asked: the window shows its usual groups. */
export interface Filters {
    words: string;
    group?: string;
    sex?: 'female' | 'male';
    language?: string;
    /** A computer of the home does it, nothing leaves the home. */
    home?: boolean;
    /** Nothing to download first. */
    here?: boolean;
    /** The words come while one speaks. */
    atOnce?: boolean;
}

export const NO_FILTERS: Filters = { words: '' };

export const narrows = ({ words, ...rest }: Filters): boolean => words.trim() !== '' || Object.values(rest).some(Boolean);

/** Fewer than this are read at a glance, with no search. */
const WORTH_A_SEARCH = 7;

export const worthSearch = (list: SpeechChoices): boolean => list.items.length > WORTH_A_SEARCH;

type Test = (item: ChoiceItem, group: ChoiceGroup | undefined) => boolean;

const speaksIn = (language: string) => (item: ChoiceItem) => !item.languages || item.languages.includes(language);

/** What each filter lets through. A voice that names no languages speaks all of the home's. */
const TESTS = {
    female: (item) => item.sex === 'female',
    male: (item) => item.sex === 'male',
    home: (_item, group) => group?.kind === 'computer',
    here: (item) => item.state !== 'download',
    atOnce: (item) => !!item.words,
} satisfies Record<string, Test>;

export interface Offered {
    /** Whoever has something in the list. Empty when it is one alone. */
    groups: ChoiceGroup[];
    female: boolean;
    male: boolean;
    home: boolean;
    here: boolean;
    atOnce: boolean;
    /** The languages named in the list, by the number of those who speak them. Empty when all speak the same. */
    languages: string[];
}

/** The filters that divide this list: each leaves something out, and lets something through. */
export function offered(list: SpeechChoices): Offered {
    const of = groupsOf(list);
    const divides = (test: Test): boolean => {
        const passed = list.items.filter((item) => test(item, of.get(item.group))).length;
        return passed > 0 && passed < list.items.length;
    };
    const groups = list.groups.filter((group) => list.items.some((item) => item.group === group.id));
    const spoken = new Map<string, number>();
    for (const item of list.items) for (const language of item.languages ?? []) spoken.set(language, (spoken.get(language) ?? 0) + 1);
    const languages = [...spoken].filter(([language]) => divides(speaksIn(language)));
    return {
        groups: groups.length > 1 ? groups : [],
        female: divides(TESTS.female),
        male: divides(TESTS.male),
        // With one computer in the list this is the same as its own filter.
        home: divides(TESTS.home) && groups.filter((group) => group.kind === 'computer').length > 1,
        here: divides(TESTS.here),
        atOnce: divides(TESTS.atOnce),
        languages: languages.sort((a, b) => b[1] - a[1]).map(([language]) => language),
    };
}

export interface Found {
    group: ChoiceGroup;
    /** None: only its name was found, for a service with no key yet. */
    items: ChoiceItem[];
}

/**
 * What is left of the list, under whom it stands, in the hub's order; in a group the chosen one first, then what is ready,
 * then what DuoWave advises to download. Every word asked for is somewhere in a voice's name, in its model, in what is said
 * of it or in the name of whoever has it (`wordsOf`: the rest the panel says itself, its languages among them).
 */
export function found(list: SpeechChoices, filters: Filters, wordsOf: (item: ChoiceItem) => string[]): Found[] {
    const words = plain(filters.words).split(' ').filter(Boolean);
    const says = (text: string): boolean => words.every((word) => text.includes(word));
    const { group: who, language } = filters;
    const asked: Array<Test | false | undefined> = [
        !!who && ((item) => item.group === who),
        filters.sex && TESTS[filters.sex],
        !!language && speaksIn(language),
        filters.home && TESTS.home,
        filters.here && TESTS.here,
        filters.atOnce && TESTS.atOnce,
    ];
    const tests = asked.filter((test) => !!test);
    const worth = (item: ChoiceItem): number => (item.id === list.now?.id ? 0 : item.state !== 'download' ? 1 : item.advised ? 2 : 3);
    return list.groups.flatMap((group) => {
        const about = (item: ChoiceItem): string => plain([item.title, item.model, item.about, group.title, ...wordsOf(item)].filter(Boolean).join(' '));
        const items = list.items.filter((item) => item.group === group.id && tests.every((test) => test(item, group)) && says(about(item)));
        const named = words.length > 0 && tests.length === 0 && says(plain(group.title));
        if (items.length === 0 && !(named && group.state !== 'ready')) return [];
        return [{ group, items: items.sort((a, b) => worth(a) - worth(b)) }];
    });
}

const groupsOf = (list: SpeechChoices) => new Map(list.groups.map((group) => [group.id, group]));

/** As one types it: no capitals, no accents, «ё» as «е», one space between the words. */
export function plain(text: string): string {
    return text
        .normalize('NFD')
        // All of these marks but the one of «й».
        .replace(/[\u0300-\u0305\u0307-\u036f]/g, '')
        .normalize('NFC')
        .toLocaleLowerCase()
        .replace(/[\s,.;:«»"()/]+/gu, ' ')
        .trim();
}
