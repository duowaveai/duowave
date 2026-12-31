// French: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'La journée à la maison, avec les heures calmes',
    night: 'Calme',
    day: 'DuoWave peut parler en premier',
    dayAll: 'Pas d’heures calmes',
    fromChip: 'De',
    toChip: 'À',
    fromLabel: 'Début des heures calmes',
    toLabel: 'Fin des heures calmes',
    now: (time: string) => `Maintenant ${time}`,
    dnd: 'Ne pas déranger',
    dndOn: (at: string) => `Silence jusqu’à ${at} : DuoWave, les agents et les applications ne font que répondre. Les nouvelles attendront.`,
    dndOff: 'Activez-le quand il vous faut du silence tout de suite. Il s’éteint seul au bout de 12 heures.',
    quiet: 'Heures calmes',
    quietAbout: 'DuoWave, les agents et les applications ne font alors que répondre et ne parlent jamais en premier. Les nouvelles attendent le matin.',
    quietOff: 'Désactivées : DuoWave, les agents et les applications peuvent parler à tout moment.',
    when: 'Quand c’est calme',
    until: 'à',
    zone: 'Fuseau horaire',
    zoneAbout: 'Les heures calmes, les horaires, les travaux de nuit et l’heure dans les réponses suivent ce fuseau.',
    zoneOwn: 'Comme sur cet ordinateur',
    zoneOwn__mac: 'Comme sur ce Mac',
    zoneOwnStation: 'Comme sur l’enceinte',
    zoneNone: 'Non choisi',
    zoneNoneAbout: 'Cet ordinateur n’a pas indiqué son fuseau horaire. Choisissez où vous habitez.',
    zoneNoneAbout__mac: 'Ce Mac n’a pas indiqué son fuseau horaire. Choisissez où vous habitez.',
    zonePick: 'Choisir un fuseau horaire',
    zoneSearch: 'Ville ou pays',
    zoneNotFound: 'Aucun résultat. Essayez un pays ou une ville plus grande.',
    zoneMore: (n: number) => `Les ${n} premiers sont affichés. Précisez la recherche.`,
    nightWork: 'Travaux de nuit',
    nightAbout: 'Deevi trie sa mémoire et ses leçons pendant que vous dormez.',
    schedule: 'Planning',
    toTime: 'Heures calmes et planning',
    toTimeSub: 'Quand l’agent se tait, ses surveillances, rappels et tâches programmées',
};

export default words;
