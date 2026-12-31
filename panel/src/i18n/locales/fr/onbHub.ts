// French: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const fr: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} Go de RAM`,
        laptop: 'portable',
        weak: 'un peu juste pour les modèles sur lui-même',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Chaque mot sur l’enceinte prend 8–14 Mo de RAM.',
    },
    mind: {
        why: {
            parakeet: 'comprend 25 langues européennes et tourne vite sur cet ordinateur',
            parakeet__mac: 'comprend 25 langues européennes et tourne vite sur ce Mac',
            whisperTurbo: 'comprend presque toutes les langues et tourne bien sur cet ordinateur',
            whisperTurbo__mac: 'comprend presque toutes les langues et tourne bien sur ce Mac',
            gigaam: 'comprend mieux le russe et économise la RAM',
            whisperSmall: 'léger : il ne charge pas un ordinateur faible',
            whisperSmall__mac: 'léger : il ne charge pas un Mac faible',
            piper: 'sonne naturel et tourne sur le processeur',
            alba: 'cette langue n’a pas encore sa propre voix, c’est une anglaise qui parle',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} sur ${total} Mo`,
    },
    more: {
        phoneTitle: 'Téléphone',
        phoneLead: 'Le tableau de bord et la discussion depuis un téléphone. Pointez la caméra sur le code.',
        phoneQr: 'Afficher le code',
        phoneNext: 'Code pour le téléphone',
        speakerTitle: 'Enceinte',
        speakerLead: 'Une Yandex Station entend et répond dans la pièce.',
        speakerMac: 'Le Mac demandera l’accès au réseau local : c’est ainsi que DuoWave trouve l’enceinte.',
        speakerRoot: 'L’enceinte doit avoir root et SSH.',
        speakerGuide: 'Comment obtenir root',
        speakerOpen: 'Trouver une enceinte',
        speakerNext: 'Recherche de l’enceinte',
        speakerDone: 'Connectée',
        turboLead: 'Un mini-PC, un Mac mini ou un autre ordinateur prend le gros travail : la voix, les modèles et les agents.',
        turboOpen: 'Ajouter un Turbo',
        turboWait: 'Son code à 6 chiffres s’affichera ici. On attend que l’ordinateur le demande.',
        turboJoined: (name: string) => (name ? `«${name}» est connecté` : 'Le Turbo est connecté'),
        turboNext: 'Second ordinateur',
        wordDownloads: (size: string) => `Télécharge ${size}`,
        deviceTitle: 'Un appareil DuoWave',
        deviceLead: 'Un porte-clés rond avec un écran : Deevi y vit, il écoute et répond. Et aussi des montres, des écouteurs et tout ce qui a un micro.',
        soon: 'Bientôt',
        again: 'Ouvrir',
        done: 'Terminé',
    },
    done: {
        dictationOff: 'désactivée',
        notChosen: 'non choisi',
    },
};

export default fr;
