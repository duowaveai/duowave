// German: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const de: PartialTranslation<typeof ru> = {
    tabsLabel: 'App-Bereiche',
    tabMine: 'Meine',
    tabConnections: 'Verbindungen',
    fromApps: 'Von Apps',
    back: 'Apps',
    workshop: 'Werkstatt',
    contributedFailed: (title: string, plugin: string) =>
        `„${title}“ wurde nicht geöffnet: Die App „${plugin}“ hat einen Fehler (Details in der Browser-Konsole). Andere Apps funktionieren.`,
    placeFromApp: 'von der App',
    unsupportedTitle: 'Noch nicht unterstützt',
    teach: 'Beibringen',
};

export default de;
