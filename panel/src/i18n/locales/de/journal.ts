// German: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const de: PartialTranslation<typeof ru> = {
    keepNone: 'Nicht aufbewahren',
    keepWeek: 'Eine Woche',
    keepMonth: 'Einen Monat',
    keepYear: 'Ein Jahr',
    keepDays: (days: number) => `${days} Tg.`,
    noSessions: 'Der Hub hat keine Sitzungen geliefert. Versuchen Sie es später erneut.',

    stationTitle: 'Lautsprecher',
    disconnected: (ago: string) => `getrennt seit ${ago}`,
    connected: (ago: string) => `verbunden seit ${ago}`,
    firmware: 'Firmware',
    events: 'Ereignisse',
    canSpeak: 'kann sprechen',
    yandexOn: 'Cloud des Lautsprechers verbunden',
    yandexOff: 'Keine Cloud des Lautsprechers',

    noWords: 'Keine Worte',
    quote: (text: string) => `„${text}“`,
    quotePartial: (text: string) => `„${text}…“`,
    playAt: (time: string) => ` um ${time}`,
    noSteps: 'Keine Schritte: Die Anfrage endete, bevor sie begann.',

    keepLabel: 'Journal aufbewahren',
    keepAria: 'Wie lange das Anfragejournal aufbewahrt wird',
    deleteAllNow: 'Das ganze Anfragejournal wird jetzt gelöscht.',
    deleteOlderNow: (days: number) => `Anfragen, die älter als ${days} Tg. sind, werden jetzt gelöscht.`,
    delete: 'Löschen',

    requests: 'Anfragen',
    notKept: 'werden nicht aufbewahrt',
    keptFor: (days: number) => `${days} Tg. aufbewahrt`,
    emptyStation: 'Noch nichts. Fragen Sie den Lautsprecher, und die Anfrage erscheint hier, während er antwortet.',
    emptyComputer: 'Noch nichts. Tippen Sie auf „Sagen“ und fragen Sie, und die Anfrage erscheint hier, während DuoWave antwortet.',
    loading: 'Wird geladen…',
    more: 'Mehr',

    noRightStation: 'Was zum Lautsprecher gesagt wurde, sieht jeder, dem der Administrator Journalrechte gegeben hat.',
    noRightComputer: 'Was zu DuoWave gesagt wurde, sieht jeder, dem der Administrator Journalrechte gegeben hat.',
    unsupported: 'Noch nicht unterstützt',
    unsupportedEmpty: 'Leer: Alles, worum gebeten wurde, hat jemand anderes erledigt.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `durch das Wort „${name ?? '…'}“` : activator === 'button' ? 'über die Taste' : activator === 'answer' ? 'eine Antwort auf eine Frage' : 'getippt',
    firstWord: (time: string) => `erstes Wort in ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `Tokens ${input} → ${output}${cached ? `, ${cached} aus dem Cache` : ''}${rounds > 1 ? `, ${rounds} Runden` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Denken',
    thinkingCard: (tokens: string, n: number) => `Karte ${tokens} ${plural(n, { one: 'Token', other: 'Tokens' })}`,
    thinkingFast: (step: string) => `schneller Weg: ${step}`,
    thinkingOpened: (groups: string) => `geöffnet: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'Runde', other: 'Runden' })}`,
    thinkingFirstWord: (time: string) => `erstes Wort ${time}`,
    thinkingShadow: {
        hit: 'Karte im Schatten: würde reichen',
        miss: 'Karte im Schatten: würde nicht reichen',
        none: 'Karte im Schatten: keine Werkzeuge nötig',
    },
    thinkingWaits: (n: number) => `Wartezeiten: ${n}`,
    thinkingNext: {
        cut: 'unterbrochen',
        repeated: 'wiederholt',
        not_that: 'nicht das',
        answered: 'die Frage beantwortet',
    },
    thinkingGroups: {
        weather: 'Wetter',
        news: 'Nachrichten',
        calendar: 'Kalender',
        timers: 'Timer',
        alarms: 'Wecker',
        memory: 'Gedächtnis',
        works: 'Aufgaben',
        music: 'Musik',
        radio: 'Radio',
        sound: 'Klang',
    },
};

export default de;
