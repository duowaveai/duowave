// Texts: screens/skills.tsx.
import type { Translation } from '../../types';
import type ru from '../ru/skills';

const en: Translation<typeof ru> = {
    tabsLabel: 'App sections',
    tabMine: 'My apps',
    tabConnections: 'Connections',
    fromApps: 'From apps',
    back: 'Apps',
    workshop: 'Workshop',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” did not open: the “${plugin}” app has an error (details in the browser console). Other apps work.`,
    placeFromApp: 'from the app',
    unsupportedTitle: 'Not supported yet',
    teach: 'Teach',
};

export default en;
