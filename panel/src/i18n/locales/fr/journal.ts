// French: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const words: PartialTranslation<typeof ru> = {
    keepNone: 'Ne pas garder',
    keepWeek: 'Une semaine',
    keepMonth: 'Un mois',
    keepYear: 'Un an',
    keepDays: (days: number) => `${days} j`,
    noSessions: 'Le hub n’a pas renvoyé de sessions. Réessayez plus tard.',

    stationTitle: 'Enceinte',
    disconnected: (ago: string) => `déconnectée ${ago}`,
    connected: (ago: string) => `connectée ${ago}`,
    firmware: 'firmware',
    events: 'événements',
    canSpeak: 'sait parler',
    yandexOn: 'Cloud de l’enceinte connecté',
    yandexOff: 'Pas de cloud de l’enceinte',

    noWords: 'Sans paroles',
    quote: (text: string) => `«${text}»`,
    quotePartial: (text: string) => `«${text}…»`,
    playAt: (time: string) => ` à ${time}`,
    noSteps: 'Aucune étape : la requête s’est terminée avant d’avoir commencé.',

    keepLabel: 'Garder le journal',
    keepAria: 'Combien de temps garder le journal des requêtes',
    deleteAllNow: 'Tout le journal des requêtes sera supprimé maintenant.',
    deleteOlderNow: (days: number) => `Les requêtes de plus de ${days} j seront supprimées maintenant.`,
    delete: 'Supprimer',

    requests: 'Requêtes',
    notKept: 'non gardées',
    keptFor: (days: number) => `gardées ${days} j`,
    emptyStation: 'Rien pour l’instant. Posez une question à l’enceinte, et la requête apparaît ici pendant qu’elle répond.',
    emptyComputer: 'Rien pour l’instant. Appuyez sur « Dire » et posez une question, et la requête apparaît ici pendant que DuoWave répond.',
    loading: 'Chargement…',
    more: 'Plus',

    noRightStation: 'Ce qui a été dit à l’enceinte est visible par toute personne à qui l’administrateur a donné le droit au journal.',
    noRightComputer: 'Ce qui a été dit à DuoWave est visible par toute personne à qui l’administrateur a donné le droit au journal.',
    unsupported: 'Pas encore pris en charge',
    unsupportedEmpty: 'Vide : tout ce qui a été demandé a été traité par quelqu’un.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `par le mot «${name ?? '…'}»` : activator === 'button' ? 'par le bouton' : activator === 'answer' ? 'une réponse à une question' : 'saisi au clavier',
    firstWord: (time: string) => `premier mot en ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `jetons ${input} → ${output}${cached ? `, ${cached} du cache` : ''}${rounds > 1 ? `, ${rounds} tours` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Réflexion',
    thinkingCard: (tokens: string, n: number) => `carte ${tokens} ${plural(n, { one: 'jeton', other: 'jetons' })}`,
    thinkingFast: (step: string) => `chemin rapide : ${step}`,
    thinkingOpened: (groups: string) => `ouvert : ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'tour', other: 'tours' })}`,
    thinkingFirstWord: (time: string) => `premier mot ${time}`,
    thinkingShadow: {
        hit: 'carte dans l’ombre : aurait suffi',
        miss: 'carte dans l’ombre : n’aurait pas suffi',
        none: 'carte dans l’ombre : aucun outil nécessaire',
    },
    thinkingWaits: (n: number) => `attentes : ${n}`,
    thinkingNext: {
        cut: 'interrompu',
        repeated: 'répété',
        not_that: 'pas ça',
        answered: 'a répondu à la question',
    },
    thinkingGroups: {
        weather: 'météo',
        news: 'actualités',
        calendar: 'calendrier',
        timers: 'minuteries',
        alarms: 'réveils',
        memory: 'mémoire',
        works: 'travaux',
        music: 'musique',
        radio: 'radio',
        sound: 'son',
    },
};

export default words;
