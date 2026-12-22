// German: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const de: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Fenster: Die App ist abgestürzt',
    appCrashed: 'Das Fenster der App ist abgestürzt:',
    moduleNotHere: 'das Modul stammt nicht von diesem Hub',
    noPlugin: 'das Modul exportiert kein Plugin: export default definePlugin({…})',
    noPart: (part: string) => `die App hat kein „${part}“`,
    failed: 'es hat nicht geklappt',
    noTask: 'keine Aufgabe',
    midiTooBig: 'Die Datei ist größer als 256 KB — keine einfache Melodie.',
    probeSilent: (id: string) => `das Fenster der App ${id} hat nicht geantwortet`,
    frameTitle: (id: string) => `Fenster der App ${id}`,
    reloadedItself: 'das Fenster hat sich selbst neu geladen — geschlossen',
    notAFile: 'keine Datei',
    asks: (id: string, title: string) => `„${id}“ fragt: ${title}`,
    didNotOpen: 'Das Fenster hat sich nicht geöffnet:',
    tileFailed: 'Nicht geöffnet',
};

export default de;
