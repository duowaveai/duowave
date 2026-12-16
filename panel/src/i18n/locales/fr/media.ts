// French: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const fr: PartialTranslation<typeof ru> = {
    viewerLabel: 'Visionneuse',
    close: 'Fermer',
    previous: 'Retour',
    next: 'Suivant',
    counter: (n: number, of: number) => `${n} sur ${of}`,
    fullscreen: 'Plein écran',
    share: 'Partager',
    original: 'Télécharger l’original',
    opening: 'Ouverture…',
    notShown: 'Le navigateur n’affiche pas ce fichier, mais vous pouvez le télécharger.',
    notPlayed: 'Le navigateur ne lit pas ce fichier, mais vous pouvez le télécharger.',
    failed: 'impossible de l’ouvrir',
    noViewer: 'la visionneuse du tableau de bord n’est pas ici',
    nothing: 'rien à afficher',
    ownPath: 'un chemin vers un fichier de son propre dossier est nécessaire, par exemple episodes/01.mp4',
    draftNoFolder: 'un brouillon n’a pas de dossier propre',
    model3d: 'Modèle 3D',
    model3dHint: 'Tournez-le avec un doigt ou la souris, zoomez avec deux doigts ou la molette',
    model3dLoading: 'Chargement du modèle…',
    model3dFailed: 'Le modèle ne s’est pas ouvert',
    model3dTooBig: 'Le modèle dépasse 20 Mo : impossible de le tourner ici',
    model3dNoGl: 'La 3D ne s’affiche pas ici',
    model3dFile: 'C’est un fichier pour l’impression ou un autre logiciel 3D : vous pouvez le télécharger.',
};

export default fr;
