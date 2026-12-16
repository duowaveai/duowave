// French: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const fr: PartialTranslation<typeof ru> = {
    modeRelay: 'Enceinte',
    modeGateway: 'Enceinte + votre IA',
    modeOwn: 'Votre IA',
    modeUnavailable: 'Ce mode ne peut pas être activé ici pour le moment.',
    modeGroup: 'Qui répond',
    switching: 'Changement en cours — l’enceinte se reconnectera dans quelques secondes…',
    reconnecting: 'L’enceinte se reconnecte dans le nouveau mode…',
    collapse: 'replier',
    more: 'plus',
    adminSwitches: ' C’est un administrateur qui fait le changement.',
    yandexEar: 'Écoute cloud de l’enceinte',
    yandexEarNote: 'Sans écoute propre, le cloud de l’enceinte reconnaît la question et votre IA répond. La voix part alors dans le cloud de l’enceinte.',
    autoNow: (mode, reason, since, from) => `Actuellement « ${mode} » : ${reason} depuis ${since}. Je reviendrai à « ${from} » dès que ce sera de nouveau disponible.`,
    stayIn: (mode) => `Rester sur « ${mode} »`,
    warnTitle: 'La voix de l’enceinte est choisie — elle ne sonnera pas sans le cloud de l’enceinte',
    warnText: 'En mode « Votre IA », notre voix parlera à la place (ou l’enceinte restera muette s’il n’y a pas de serveur de voix propre). Choisissez votre propre voix — ou continuez ainsi.',
    pickOwnVoice: 'Choisir votre propre voix',
    proceed: 'Continuer',
    cancel: 'Annuler',
    whoAnswered: 'Qui a répondu combien',
    relayObserves: 'Mode « Enceinte » : l’enceinte répond, DuoWave observe seulement.',
    warmingUp: 'DuoWave démarre — cela apparaîtra dans une seconde.',
    legendOwn: 'perso',
    legendYandex: 'Enceinte',
    legendOff: 'désactivé',
    capabilities: (n) => `${n} ${plural(n, { one: 'capacité', other: 'capacités' })}`,
    sayToStation: 'Dites quelque chose à l’enceinte — qui a répondu apparaîtra ici.',
    servedSince: (own, yandex) => `traités depuis le démarrage : par nous — ${own} · par l’enceinte — ${yandex}`,
    couldNot: (n) => ` · non traités — ${n}`,
    recentRequests: 'Demandes récentes',
    conversationHistory: 'Historique des conversations',
    notYet: 'Pas encore pris en charge',
    allCount: (n) => `Tous (${n})`,
    quoted: (text) => `« ${text} »`,
};

export default fr;
