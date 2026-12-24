// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const tl: PartialTranslation<typeof ru> = {
    attention: 'Suriin ito',
    hearing: 'Pakikinig',
    whereHere: 'dito',
    whereHelper: 'Katulong',
    whereCloud: 'cloud',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Boses',
    and: 'at',
    // The state on the right
    works: 'gumagana',
    broken: 'hindi gumagana',
    notChosen: 'hindi napili',
    limit: 'limit',
    look: 'may dapat suriin',
    preparing: (percent: number | null) => (percent === null ? 'inaasikaso' : `inaasikaso, ${percent}%`),
    off: 'naka-off',
    starting: 'sinisimulan',
    downloading: (percent: number | null) => (percent === null ? 'dinadownload' : `dinadownload, ${percent}%`),
    stopping: 'hinahinto',
    failed: 'nabigo',
    paused: 'hinihintay ang “Subukan muli”',
    notHere: 'hindi sa computer na ito',
    // Hearing
    hearHere: 'Kinikilala ang pananalita sa computer na ito',
    hearHereStation: 'Ang Speaker mismo ang kumikilala ng pananalita',
    hearBy: (name: string) => `Ang “${name}” ang kumikilala ng pananalita`,
    hearCloud: (name: string) => (name ? `Kinikilala ang pananalita sa cloud, ${name}` : 'Kinikilala ang pananalita sa cloud'),
    hearYandex: 'Ang cloud ng Speaker ang kumikilala ng pananalita',
    hearNone: 'Walang kumikilala ng pananalita ngayon',
    // Model
    whereHearing: 'Saan kinikilala ang pananalita',
    whereVoice: 'Saan nagmumula ang Boses',
    whereModel: 'Saan nag-iisip ang Model',
    whereAbout: 'Gumagana ang napiling device habang nakakonekta ito. Kapag hindi na, kukunin ng Home ang susunod sa listahan.',
    whereHome: 'Depende sa Home',
    whereHomeSub: 'Ayos ayon sa mga Turbo sa “Mga Device”',
    whereNow: 'Gumagana ngayon',
    whereAway: 'Hindi nakakonekta',
    modelAuto: (provider: string) => `${provider}, pumipili mismo ang DuoWave ng mabilis at matalinong Model`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, mabilis na ${fast}, matalino na ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Mabilis sa ${fastProvider}, matalino sa ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Mula sa mga setting ng pag-launch: ${title}, ${model}`,
    modelNone: 'Wala pang napiling Model',
    // Voice
    speakHere: 'Sumasagot nang malakas sa computer na ito',
    speakHereStation: 'Ang Speaker mismo ang sumasagot nang malakas',
    speakBy: (name: string) => `Ang “${name}” ang sumasagot nang malakas`,
    speakCloud: (name: string) => (name ? `Mula sa cloud ang Boses, ${name}` : 'Mula sa cloud ang Boses'),
    speakAlice: 'Sumasagot gamit ang Boses ng Speaker',
    speakNone: 'Walang sumasagot nang malakas ngayon',
    // Agent
    agentBox: 'Sa sarili nitong Linux machine sa computer na ito',
    agentElsewhere: 'Wala pang built-in na agent para sa computer na ito. Pwede kang magkonekta ng sarili mong Agent sa page ng “Agent”.',
    // Connections
    connectedNone: 'Wala pang nakakonekta',
    connectedMore: (names: string, more: number) => `${names} at ${more} pa`,
    connectedCount: (n: number) => `${n} ang nakakonekta`,
    connectedZero: 'wala',
    // Devices
    count: (n: number) => (['isa', 'dalawa', 'tatlo', 'apat'][n - 1] ?? String(n)),
    hears: 'nakakarinig',
    thinks: 'nag-iisip',
    speaks: 'nagsasalita',
    thisComputer: 'Ang computer na ito',
    offline: (n: number) => `hindi nakakonekta: ${n}`,
    // This computer
    launchAtLogin: 'I-start sa login',
    launchAtLoginSub: 'Nagsisimula ang DuoWave kasama ng computer at tumatakbo sa background.',
    keepAwake: 'Panatilihing gising ang computer',
    keepAwakeSub: 'Tinatapos ng Agent ang mga Trabaho habang wala ka. Pwedeng dumilim ang screen.',
};

export default tl;
