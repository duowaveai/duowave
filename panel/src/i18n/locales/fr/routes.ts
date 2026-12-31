// French: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const fr: PartialTranslation<typeof ru> = {
    whoAnswers: 'Qui répond',
    pillOwn: 'perso',
    pillOwnYandex: 'perso + enceinte',
    pillYandex: 'Enceinte',
    pillYandexOwn: 'Enceinte + perso',
    pillOff: 'désactivé',
    noteOwn: 'seul notre code répond',
    noteOwnYandex: 'le nôtre d’abord, et l’enceinte prend ce qu’il ne connaît pas',
    noteYandex: 'confié entièrement à l’enceinte',
    noteOff: 'personne : la demande va dans « Pas encore pris en charge »',
    musicOwn: 'seulement votre dossier « Musique » et les applis de musique',
    musicOwnYandex: 'd’abord votre dossier « Musique », et l’enceinte joue ce qui n’y est pas',
    musicFolder: 'Dossier « Musique »',
    musicEmpty: 'Vide pour l’instant. Mettez-y vos morceaux',
    musicAlso: {
        mac: (name: string) => `Le dossier « Musique » du Mac « ${name} » est lu aussi`,
        computer: (name: string) => `Le dossier « Musique » de l’ordinateur « ${name} » est lu aussi`,
    },
    waitingGateway: 'En attente du hub…',
    search: 'Rechercher',
    searchLabel: 'Rechercher des capacités',
    changeSuffix: ', modifier',
    served: (mine: number, yandex: number) => `par nous ${mine}, par l’enceinte ${yandex}`,
    noRequests: 'aucune demande pour l’instant',
    noOwnImplementation: 'aucune implémentation perso',
    nothingFound: 'Rien trouvé.',
    relayNote: 'Le mode est « Enceinte » : ceci prend effet dans « Enceinte + votre IA » et « Votre IA ». ',
    ownNote: 'Le mode est « Votre IA » : les étapes « Enceinte » sont ignorées, et dans « Enceinte + votre IA » elles fonctionnent telles quelles. ',
    mayEditNote: 'Touchez une ligne pour choisir qui répond. Le choix s’applique aussitôt, sans redémarrage. ',
    adminOnlyNote: 'Seul le propriétaire peut choisir qui répond. ',
    envDefault: 'ROUTES dans .env reste la valeur par défaut pour une nouvelle base.',
    envChanged: ' Les modifications du tableau de bord sont en vigueur. ',
    envIsDefault: ' La valeur par défaut est en vigueur. ',
    count: (n: number) => `${n} ${plural(n, { one: 'capacité', other: 'capacités' })}.`,
    sheetLabel: (title: string) => `Qui répond : ${title}`,
    close: 'Fermer',
    withoutYandexInOwn: 'L’enceinte ne répond pas dans « Votre IA ».',
    willBecome: (to: string, from: string) => `Devient « ${to} » au lieu de « ${from} »`,
    applying: 'Application…',
    apply: 'Appliquer',
    cancel: 'Annuler',
    adminOnly: 'Seul le propriétaire peut choisir qui répond.',
};

export default fr;
