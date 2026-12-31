// French: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const fr: PartialTranslation<typeof ru> = {
    title: 'Dire',
    stationOnline: 'enceinte en ligne',
    stationOffline: 'enceinte hors ligne',
    placeholder: 'Que doit-elle dire ?',
    inputLabel: 'Texte à dire',
    sendLabel: 'Dire',
    said: 'L’enceinte l’a dit.',
    noAnswer: 'L’enceinte n’a pas répondu. Elle est peut-être occupée pour le moment, réessayez.',
    noSession: 'Aucune session active avec l’enceinte.',
    failed: 'Cela n’a pas fonctionné. Réessayez.',
    voiceLabel: 'Avec quelle voix',
    voiceOwn: 'Voix du personnage',
    voiceAlice: 'Enceinte',
    onStation: 'Cela se joue sur l’enceinte.',
    onComputer: 'Cela se joue sur cet ordinateur.',
    onComputer__mac: 'Cela se joue sur ce Mac.',
    saying: 'Je dis…',
    saidHere: 'Dit.',
    noOwnVoiceHere: 'Cet ordinateur n’a pas sa propre voix. Choisissez-en une dans « Paramètres » → « Deevi ».',
    noOwnVoiceHere__mac: 'Ce Mac n’a pas sa propre voix. Choisissez-en une dans « Paramètres » → « Deevi ».',
    rowTitle: 'Dire un texte',
    rowSub: 'DuoWave dit ce que vous écrivez',
};

export default fr;
