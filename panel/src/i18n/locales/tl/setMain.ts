// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const tl: PartialTranslation<typeof ru> = {
    attention: 'Suriin ito',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'hindi gumagana',
    notChosen: 'hindi napili',
    limit: 'limit',
    look: 'may dapat suriin',
    preparing: (percent: number | null) => (percent === null ? 'inaasikaso' : `inaasikaso, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Saan kinikilala ang pananalita',
    whereVoice: 'Saan nagmumula ang Boses',
    whereModel: 'Saan nag-iisip ang Model',
    whereAbout: 'Gumagana ang napiling device habang nakakonekta ito. Kapag hindi na, kukunin ng Home ang susunod sa listahan.',
    whereHome: 'Depende sa Home',
    whereHomeSub: 'Ayos ayon sa mga Turbo sa “Mga Device”',
    whereNow: 'Gumagana ngayon',
    whereAway: 'Hindi nakakonekta',
    // Voice
    // Agent
    // Connections
    nobody: 'Wala',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave ang pumipili ng mga model',
    modelPair: (fast: string, smart: string) => `Mabilis na ${fast}, matalinong ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Wala pang nakakonekta',
    connectedMore: (names: string, more: number) => `${names} at ${more} pa`,
    // Devices
    // This computer
    launchAtLogin: 'I-start sa login',
    launchAtLoginSub: 'Nagsisimula ang DuoWave kasama ng computer at tumatakbo sa background.',
    launchAtLoginSub__mac: 'Nagsisimula ang DuoWave kasama ng Mac at tumatakbo sa background.',
    keepAwake: 'Panatilihing gising ang computer',
    keepAwake__mac: 'Panatilihing gising ang Mac',
    keepAwakeSub: 'Tinatapos ng Agent ang mga Trabaho habang wala ka. Pwedeng dumilim ang screen.',
};

export default tl;
