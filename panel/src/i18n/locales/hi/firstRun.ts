// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const hi: PartialTranslation<typeof ru> = {
    title: (name: string) => `स्पीकर “${name}” पर पहले से DuoWave चल रहा है`,
    about: 'स्पीकर खुद जवाब देता है, तब भी जब कंप्यूटर सो रहा हो। जब यह कंप्यूटर चालू है, तब यह स्पीकर की मदद कर सकता है: बोली पहचानना, जवाब बोलना, भारी काम लेना, सेटिंग्स का बैकअप रखना। DuoWave को बाद में कंप्यूटर पर ले जा सकते हैं: “सेटिंग्स” → स्पीकर का पेज → “दूसरा हब चुनें”।',
    about__mac: 'स्पीकर खुद जवाब देता है, तब भी जब Mac सो रहा हो। जब यह Mac चालू है, तब यह स्पीकर की मदद कर सकता है: बोली पहचानना, जवाब बोलना, भारी काम लेना, सेटिंग्स का बैकअप रखना। DuoWave को बाद में Mac पर ले जा सकते हैं: “सेटिंग्स” → स्पीकर का पेज → “दूसरा हब चुनें”।',
    help: 'कंप्यूटर स्पीकर का Turbo बनेगा',
    help__mac: 'Mac स्पीकर का Turbo बनेगा',
    moreStations: (names: string) => `DuoWave वाले और स्पीकर: ${names}.`,
};

export default hi;
