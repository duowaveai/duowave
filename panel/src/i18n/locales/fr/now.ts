// French: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const words: PartialTranslation<typeof ru> = {
    title: 'Maintenant',
    view: 'Comment l’afficher',
    desk: 'Bureau',
    list: 'Liste',
    loading: 'Lecture de ce qui se passe…',
    unavailable: 'Le fil «Maintenant» n’a pas pu être chargé.',
    nothing: 'Rien ne se passe et rien ne vous attend.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'travail vous attend' : 'travaux vous attendent'}, ${going} en cours.`
            : going > 0
              ? `${going} ${going === 1 ? 'travail est' : 'travaux sont'} en cours.`
              : 'Rien ne se passe pour le moment.',
    all: 'La liste complète',
    hintsLead: 'Dites, par exemple :',
    toolsHint: 'Connectez vos outils IA et leurs travaux apparaîtront ici. C’est dans Applications, onglet Connexions.',
    toolsOpen: 'Connecter',
};

export default words;
