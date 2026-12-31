// German: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const de: PartialTranslation<typeof ru> = {
    hearing: 'Hören',
    duowaveHears: 'In der Cloud hört DuoWave, mit Ihrem Abo. Der Ton Ihrer Sätze geht in die Cloud von DuoWave.',
    bridge: 'Über das Internet hören, während es heruntergeladen wird',
    choose: 'Auswählen',
    downloadModel: (title: string) => `${title} herunterladen`,
    languageNeeds: (language: string) => `Für die Sprache „${language}“ ist ein anderes Modell nötig`,
    languageNeedsSub: 'Es wird einmal heruntergeladen und startet von selbst',
    change: 'Ändern',
    aliceVoice: 'Lautsprecher',
    samplePhrase: 'Hallo! So klingt die Stimme, mit der ich antworte.',
};

export default de;
