// Texts: screens/journal.tsx.
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/journal';

const en: Translation<typeof ru> = {
    keepNone: 'Do not keep',
    keepWeek: 'A week',
    keepMonth: 'A month',
    keepYear: 'A year',
    keepDays: (days: number) => `${days} d`,
    noSessions: 'The hub did not return sessions. Try again later.',

    stationTitle: 'Speaker',
    disconnected: (ago: string) => `disconnected ${ago}`,
    connected: (ago: string) => `connected ${ago}`,
    firmware: 'firmware',
    events: 'events',
    canSpeak: 'can speak',
    yandexOn: 'Speaker’s cloud connected',
    yandexOff: 'No speaker’s cloud',

    noWords: 'No words',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` at ${time}`,
    noSteps: 'No steps: the request ended before it began.',

    keepLabel: 'Keep the journal',
    keepAria: 'How long to keep the request journal',
    deleteAllNow: 'The whole request journal will be deleted now.',
    deleteOlderNow: (days: number) => `Requests older than ${days} d will be deleted now.`,
    delete: 'Delete',

    requests: 'Requests',
    notKept: 'not kept',
    keptFor: (days: number) => `kept for ${days} d`,
    emptyStation: 'Nothing yet. Ask the speaker, and the request shows up here while it answers.',
    emptyComputer: 'Nothing yet. Press “Say” and ask, and the request shows up here while DuoWave answers.',
    loading: 'Loading…',
    more: 'More',

    noRightStation: 'What was said to the speaker is visible to anyone the administrator gave journal rights.',
    noRightComputer: 'What was said to DuoWave is visible to anyone the administrator gave journal rights.',
    unsupported: 'Not supported yet',
    unsupportedEmpty: 'Empty: everything that was asked for was handled by someone.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `by the word “${name ?? '…'}”` : activator === 'button' ? 'by the button' : activator === 'answer' ? 'an answer to a question' : 'typed',
    firstWord: (time: string) => `first word in ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `tokens ${input} → ${output}${cached ? `, ${cached} from the cache` : ''}${rounds > 1 ? `, ${rounds} rounds` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Thinking',
    thinkingCard: (tokens: string, n: number) => `card ${tokens} ${plural(n, { one: 'token', other: 'tokens' })}`,
    thinkingFast: (step: string) => `fast route: ${step}`,
    thinkingOpened: (groups: string) => `opened: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'round', other: 'rounds' })}`,
    thinkingFirstWord: (time: string) => `first word ${time}`,
    thinkingShadow: {
        hit: 'card in shadow: would be enough',
        miss: 'card in shadow: would not be enough',
        none: 'card in shadow: no tools needed',
    },
    thinkingWaits: (n: number) => `waits: ${n}`,
    thinkingNext: {
        cut: 'cut off',
        repeated: 'repeated',
        not_that: 'not that',
        answered: 'answered the question',
    },
    thinkingGroups: {
        weather: 'weather',
        news: 'news',
        calendar: 'calendar',
        timers: 'timers',
        alarms: 'alarms',
        memory: 'memory',
        works: 'works',
        music: 'music',
        radio: 'radio',
        sound: 'sound',
    },
};

export default en;
