// German: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const de: PartialTranslation<typeof ru> = {
    viewerLabel: 'Anzeige',
    close: 'Schließen',
    previous: 'Zurück',
    next: 'Weiter',
    counter: (n: number, of: number) => `${n} von ${of}`,
    fullscreen: 'Vollbild',
    share: 'Teilen',
    original: 'Original herunterladen',
    opening: 'Wird geöffnet…',
    notShown: 'Der Browser zeigt diese Datei nicht an, aber Sie können sie herunterladen.',
    notPlayed: 'Der Browser gibt diese Datei nicht wieder, aber Sie können sie herunterladen.',
    failed: 'Öffnen ist fehlgeschlagen',
    noViewer: 'die Anzeige der Steuerzentrale ist nicht vorhanden',
    nothing: 'nichts anzuzeigen',
    ownPath: 'ein Pfad zu einer Datei des eigenen Ordners ist nötig, zum Beispiel episodes/01.mp4',
    draftNoFolder: 'ein Entwurf hat keinen eigenen Ordner',
    model3d: '3D-Modell',
    model3dHint: 'Drehen Sie mit dem Finger oder der Maus, zoomen Sie mit zwei Fingern oder dem Rad',
    model3dLoading: 'Modell wird geladen…',
    model3dFailed: 'Das Modell ließ sich nicht öffnen',
    model3dTooBig: 'Das Modell ist größer als 20 MB: Hier lässt es sich nicht drehen',
    model3dNoGl: '3D wird hier nicht dargestellt',
    model3dFile: 'Dies ist eine Datei zum Drucken oder für ein anderes 3D-Programm: Sie können sie herunterladen.',
};

export default de;
