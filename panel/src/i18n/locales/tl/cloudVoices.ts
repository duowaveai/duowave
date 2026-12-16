// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const tl: PartialTranslation<typeof ru> = {
    title: 'Mga Cloud voice',
    forApps: 'para sa mga App',
    intro: 'Binibigkas ng mga App ang mga linya nila gamit ang mga Boses ng computer, at kapag may Key, gamit din ang mga cloud voice. Napupunta sa provider ang text ng mga linya at nakakagastos ng plan mo, kaya hinihingi muna ng bawat App ang “oo” mo.',
    keySet: (hint: string) => `key …${hint}`,
    noKey: 'walang key',
    cloud: 'cloud',
    paid: 'bayad',
    connected: 'nakakonekta',
    check: 'I-check',
    works: (voices: number) => `Gumagana. Mga Boses: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} na natitira sa ${limit}${tier ? `, plan ${tier}` : ''}`,
    newKey: 'Bagong Key',
    keyOf: (title: string) => `Key ng ${title}`,
    save: 'I-save',
    removeKey: 'Alisin ang Key',
    whereKey: 'Saan kumuha ng Key',
    keyByPeople: 'Ang taong may karapatan sa mga Koneksyon ang nagdi-dikit ng Key.',
    removeTitle: (title: string) => `Alisin ang Key ng ${title}?`,
    removeText: 'Hindi na magsasalita ang mga App gamit ang mga Boses nito.',
    remove: 'Alisin',
    removed: 'Naalis na ang Key.',
};

export default tl;
