// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const tl: PartialTranslation<typeof ru> = {
    title: 'Mga Cloud voice',
    forApps: 'para sa mga App',
    intro: 'Binibigkas ng mga App ang mga linya nila gamit ang mga Boses ng computer, at kapag may Key, gamit din ang mga cloud voice. Napupunta sa provider ang text ng mga linya at nakakagastos ng plan mo, kaya hinihingi muna ng bawat App ang “oo” mo.',
    noKey: 'walang key',
    none: 'Ikonekta ang isang service na may boses, at makakapagsalita ang mga app gamit ang mga boses nito.',
    connected: 'nakakonekta',
    check: 'I-check',
    works: (voices: number) => `Gumagana. Mga Boses: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} na natitira sa ${limit}${tier ? `, plan ${tier}` : ''}`,
    removeKey: 'Alisin ang Key',
    removeTitle: (title: string) => `Alisin ang Key ng ${title}?`,
    removeText: 'Hindi na magsasalita ang mga App gamit ang mga Boses nito.',
    remove: 'Alisin',
};

export default tl;
