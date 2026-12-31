// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const tl: PartialTranslation<typeof ru> = {
    title: (name: string) => `Tumatakbo na ang DuoWave sa Speaker na “${name}”`,
    about: 'Sinasagot ng Speaker ang sarili nito, kahit natutulog ang computer. Matutulungan ito ng computer na ito habang naka-on: kikilalanin ang pananalita, sasabihin ang mga sagot, kukuha ng mabibigat na gawain, mag-iingat ng backup ng mga setting. Maari mong ilipat ang DuoWave sa computer sa ibang pagkakataon: “Mga Setting” → page ng Speaker → “Pumili ng ibang hub”.',
    about__mac: 'Sinasagot ng Speaker ang sarili nito, kahit natutulog ang Mac. Matutulungan ito ng Mac na ito habang naka-on: kikilalanin ang pananalita, sasabihin ang mga sagot, kukuha ng mabibigat na gawain, mag-iingat ng backup ng mga setting. Maari mong ilipat ang DuoWave sa Mac sa ibang pagkakataon: “Mga Setting” → page ng Speaker → “Pumili ng ibang hub”.',
    help: 'Computer bilang Turbo ng Speaker',
    help__mac: 'Mac bilang Turbo ng Speaker',
    moreStations: (names: string) => `Iba pang Speaker na may DuoWave: ${names}.`,
};

export default tl;
