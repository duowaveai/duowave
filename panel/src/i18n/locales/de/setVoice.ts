// German: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const de: PartialTranslation<typeof ru> = {
    hearing: 'Hören',
    voice: 'Stimme',
    bridge: 'Über das Internet hören, während es heruntergeladen wird',
    modelServing: 'Hört gerade',
    modelBetter: 'Genauer für Ihre Sprache',
    modelFirst: 'Das erste für Ihre Sprache',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    choose: 'Auswählen',
    download: 'Herunterladen',
    downloadModel: (title: string) => `${title} herunterladen`,
    languageNeeds: (language: string) => `Für die Sprache „${language}“ ist ein anderes Modell nötig`,
    languageNeedsSub: 'Es wird einmal heruntergeladen und startet von selbst',
    allHearing: 'Alle Hör-Modelle',
    hearingModels: 'Hör-Modelle',
    where: 'Wo es funktioniert',
    whereCloud: 'In der Cloud',
    whereYandex: 'Die Cloud des Lautsprechers',
    whereNone: 'Noch nirgends',
    change: 'Ändern',
    noVoice: 'Keine Stimme',
    aliceVoice: 'Lautsprecher',
    cloudVoice: 'Cloud-Stimme',
    computerVoice: 'Computerstimme',
    reading: 'Lese vor, was gerade hört und spricht',
    samplePhrase: 'Hallo! So klingt die Stimme, mit der ich antworte.',
};

export default de;
