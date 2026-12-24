// French: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Plus',
    moreCount: (n: number) => `${n} de plus`,
    moreApps: 'Autres applications',
    fold: 'Afficher moins',
    pageComes: 'L’application se charge',
    pageAway: 'Le hub ne répond pas. La page s’ouvrira quand il sera de retour.',
    title: 'Applications dans le menu',
    setup: 'Ce qui s’affiche à gauche et en bas',
    tune: 'Personnaliser',
    side: 'À gauche',
    dock: 'En bas',
    inSide: (app: string) => `${app}, à gauche`,
    inDock: (app: string) => `${app}, en bas`,
    drag: 'Faites glisser pour réorganiser',
    move: (app: string) => `${app} : déplacez-la avec les flèches haut et bas`,
    moved: (app: string, at: number, of: number) => `${app} : position ${at} sur ${of}`,
    under: 'sous «\u00a0Plus\u00a0»',
    sideNote: 'Au-delà de six applications, les cinq premières sont visibles et les autres se déplient.',
    dockNote: (n: number) => `${n} applications tiennent en bas de cet écran. Si vous en choisissez plus, le dernier bouton devient «\u00a0Plus\u00a0».`,
    dockEverywhere: 'Quatre applications tiennent sur un ordinateur et deux sur un téléphone. Les autres vont sous «\u00a0Plus\u00a0».',
    appsCome: 'Les applications se chargent',
    away: 'Le hub ne répond pas. Vous pourrez régler le menu quand il sera de retour.',
    none: 'Les applications qui ont leur propre page apparaîtront ici.',
    newApps: 'Nouvelles applications',
    after: 'Après l’installation, placer l’application',
    afterAbout: 'Seulement les applications qui ont leur propre page',
    afterAsks: 'Là où elle le demande',
    afterSide: 'À gauche',
    afterNone: 'Nulle part',
    where: 'Où l’afficher',
    whereSide: 'Dans la liste à gauche',
    whereDock: 'En bas',
    whole: 'Toutes les applications du menu',
    news: (n: number) => `${n} ${plural(n, { one: 'nouveau', many: 'nouveaux', other: 'nouveaux' })}`,
    hasNews: 'Il y a du nouveau',
    showNews: 'Afficher le nombre',
    showNewsAbout: 'Combien de nouveautés dans l’application',
    newsOf: (app: string) => `${app}, nombre de nouveautés`,
};

export default words;
