// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'hakbang', other: 'hakbang' });

const tl: PartialTranslation<typeof ru> = {
    reading: 'Binabasa…',
    notHere: 'Gumagana ang Screen control sa DuoWave App sa Mac na may Apple silicon.',

    // Model
    modelSection: 'Model',
    modelTitle: 'Dexter-1',
    phaseOff: 'Off',
    phaseMissing: 'Hindi pa na-download',
    phaseInstalling: 'Dina-download',
    phaseReady: 'Na-download, tulog hanggang may utos',
    onDisk: (size: string) => `${size} sa disk`,
    phaseStarting: 'Sinisimulan',
    phaseRunning: 'Tumatakbo',
    sleepTitle: 'Natutulog ang Model',
    sleepSub: 'Ang natutulog na Model ay nagbibigay ng mga 4.2 GB na Alaala; ang unang utos pagkatapos ng tulog ay hihintayin itong mag-start, hanggang isang minuto.',
    sleepNeverSub: 'Hindi natutulog ang Model at hawak nito ang mga 4.2 GB ng Alaala, kaya agad nagsisimula ang mga utos.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Pagkatapos ng ${minutes} min na walang utos` : `Pagkatapos ng ${minutes / 60} oras na walang utos`),
    sleepNever: 'Hindi kailanman',
    phaseFailed: 'Hindi nag-start',
    download: (size: string) => `I-download, ${size}`,
    phaseOutdated: 'May bagong version na',
    update: (size: string) => `I-update, ${size}`,
    updateNote: (size: string) => `May bagong version ng Dexter. Nasa disk na ang Model: mga programang lang nito ang bababa, ${size}.`,
    cancel: 'Kanselahin',
    retry: 'Subukan ulit',
    stepChecking: 'Tinitingnan ang computer',
    stepServer: 'Binubuo ang environment ng Dexter server',
    stepClient: 'Binubuo ang environment ng Dexter client',
    stepModel: (got: string, total: string) => `Dina-download ang Model: ${got} sa ${total}`,
    stepVerifying: 'Tinitingnan ang mga file',
    downloadNote: (size: string) =>
        `Dexter-1 at ang environment lang nito ang bababa, ${size}. Ang pandinig, Boses at pag-iisip ay yung mga napili na sa DuoWave. Habang gumagana ang Model, kumukuha ito ng mga 4.2 GB ng Alaala; kapag walang utos, natutulog ito — kailan, pipiliin sa ibaba.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB ng Alaala`,
    machineChip: 'Mac',
    checkAgain: 'Suriin ulit',
    notThisMac: 'Hindi sa computer na ito: kailangan ng Screen control ng Mac na may Apple silicon.',
    lowMemory: 'Kulang ng Alaala: kailangan ng 8 GB pataas.',
    tightOn: 'I-on pa rin',
    tightText: (memory: number) => `Siksik ang Alaala, ${memory} GB: magsisimula ang Screen control, pero mararamdaman ito ng iba pang program.`,
    paused: 'Nag-crash ang Dexter server nang tatlong beses sa loob ng limang minuto at naghihintay.',
    remove: 'Alisin ang Model',
    removeAsk: 'Alisin ang Model na Dexter-1?',
    removeText: 'Maaalis ang Model at ang environment nito. Babalik lang ito sa pamamagitan ng bagong download.',

    // Permissions
    permissionsSection: 'Mga pahintulot ng macOS',
    accessibility: 'Accessibility',
    accessibilitySub: 'Mag-click at mag-type sa iba pang program.',
    screen: 'Screen Recording',
    screenSub: 'Makita ang screen para malaman kung saan mag-click.',
    allowed: 'Pinayagan',
    allow: 'Payagan',
    permissionHint: 'Kung hindi nagtanong ang system, i-on ang DuoWave sa mga System Setting na nagbukas. Baka gumana lang ang Screen Recording pagkatapos i-restart ang DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Shared sa DuoWave',
    thinkingTitle: 'Pag-iisip para sa screen',
    thinkingNone: 'Walang napiling Model: pumili sa «Model».',
    online: 'sa internet',
    noPictures: 'Hindi nakakakita ng larawan ang Model na ito. Kailangan ng Screen control ng Model na nakakakita.',
    hearingVoice: 'Pandinig at Boses ng mga sagot',
    hearingVoiceSub: 'Pareho sa «Boses at pandinig».',
    open: 'Buksan',

    // How to call it
    callSection: 'Paano ito tawagin',
    keyTitle: 'Sariling Key',
    keySub: 'Pindutin nang matagal at magsalita: agad nagiging utos para sa screen ang parirala.',
    keyChange: 'Palitan',
    keyTaken: 'Hawak ng ibang program ang Key na ito: pumili ng iba.',
    keyUnreadable: 'Hindi ito mabasa bilang Key: pumili ng iba.',
    voiceTitle: 'Sa Boses',
    voiceSub: 'Simulan mo sa «Sa computer»: «Sa computer, buksan ang Notes». O pindutin ang «Kontrol sa Boses»: bawat parirala ay magiging utos hanggang sabihin mo ang «tama na».',
    listen: 'Kontrol sa Boses',
    listeningTitle: 'Nakikinig sa mga utos',
    listeningSub: 'Bawat parirala ay utos para sa screen. Sabihin ang «tama na» o pindutin ang button para matapos.',
    listenStop: 'Tama na',
    listenOnTitle: 'Patuloy na makinig pagkatapos ng utos',
    listenOnSub: 'Pagkatapos ng utos gamit ang boses, nananatiling bukas ang mikropono. Habang gumagana ang screen, puwede mo itong itama, itanong ang «anong ginagawa mo?» o sabihin ang «tapos …». Sabihin ang «tama na» para tapusin.',
    aloudTitle: 'Sumagot nang malakas',
    aloudSub: 'Sinasabi nang malakas ng screen ang mga sagot nito. Kapag naka-off, makikita ang mga ito sa island, at may notification kapag tapos na ang gawain.',
    commandTitle: 'O isulat',
    commandPlaceholder: 'Halimbawa: buksan ang Notes at gumawa ng note na «Bumili ng tinapay»',
    commandGo: 'Gawin',
    commandTry: 'Subukan nang walang pagpindot',
    commandTryHint: 'Isang hakbang sa totoong screen: mamarkahan sa screen kung ano pipindutin ng Model, walang mapipindot',

    // Safety
    safetySection: 'Kaligtasan',
    mayTitle: 'Ano ang pinapayagan sa screen',
    maySub: 'Pagpapadala, pagbili o pag-delete: lang sa iyong «oo».',
    whoTitle: 'Sino ang pwedeng tumawag sa Boses',
    whoValue: 'Ikaw lang',
    whoStations: 'Ikaw at ang mga Speaker ng Home',
    whoSub: 'Mula sa Mac na ito: sariling Key, button at mga salitang «Sa computer …». Hindi mula sa mga Speaker.',
    whoStationsSub: 'Mula sa Mac na ito at sa mga Speaker ng Home: «Alice, sa computer …».',
    whoStationsWarn: 'Hindi pa iniiba ang mga Boses: kahit sino malapit sa Speaker ay pwedeng magbigay ng utos sa screen.',
    phonesTitle: 'Mga Telepono',
    phonesSub: 'Mga utos sa Boses sa screen mula sa mga telepono ng Home, sa loob at labas ng bahay. Ang pagpapadala, pagbili o pag-delete ay lang sa Mac na ito.',

    // A work acts
    actingTitle: 'Kontrolado ni DuoWave ang screen',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} ang tapos` : line),
    actingStarted: 'Sinisimulan',
    stop: 'Ihinto',
    escapeHint: 'Escape o ang iyong sariling mouse ay humihinto rin nito.',

    // The rights sheet
    rightAct: 'Mag-click at mag-type',
    rightActSub: 'Sa mga App na walang sariling patakaran sa ibaba.',
    rightOpen: 'Magbukas ng mga App',
    rightDangerous: 'Magpadala, bumili, mag-delete',
    rightDangerousSub: 'Lang sa iyong «oo» sa window ng DuoWave: hindi kailanman sa Boses, hindi kailanman sa pill.',
    rightOnline: 'Ipakita ang screen sa Model sa internet',
    rightOnlineSub: 'Kapag hindi sa Mac na ito nangyayari ang pag-iisip, pumupunta roon ang mga screenshot.',
    passwords: 'Mga password at detalye ng card',
    passwordsSub: 'Ikaw lang ang nagta-type ng mga ito.',
    never: 'Hindi kailanman',
    appsTitle: 'Mga App',
    appsNone: 'Lalabas dito ang patakaran pagkatapos mong sagutin ang «Lagi» sa tanong na «Mag-click at mag-type sa …?». Dumadating ang tanong kapag ang «Mag-click at mag-type» ay «Itanong».',
    appRemove: 'Alisin',
    neverApps: 'DuoWave, Keychain Access at Passwords: hindi kailanman, anuman ang sabihin ng sheet.',
    limitsTitle: 'Mga limit',
    steps: 'Mga hakbang sa isang utos',
    minutes: 'Mga minuto sa isang utos',

    // The key
    keyWindow: 'Ang Key ng Screen control',
    keyRecord: 'I-record',
    keyPress: 'Pindutin ang kombinasyon',
    keyCancel: 'Kanselahin',
    keyNeedsModifier: 'Kailangan ng kombinasyon na may ⌃, ⌥ o ⌘.',
    keyUnknown: 'Hindi pwedeng kunin ang Key na ito.',
    keyDefault: (label: string) => `Tulad ng dati: ${label}`,
    keyHint: 'Pindutin nang matagal habang nagsasalita. Kapag binitawan, nagsisimula na ang DuoWave.',

    // The switch
    onTitle: 'Screen control sa Mac na ito',
    onSub: 'Nag-click at nag-type si DuoWave sa screen sa iyong utos. Tumatakbo ang Model na Dexter-1 sa Mac na ito.',
    experimental: 'Experimental na feature',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Mga hakbang ng utos',
    notesTitle: 'Mga tala para sa mga App',
    notesSub: 'Mga paalala na binabasa ng DuoWave habang nagtatrabaho sa isang App.',
    notesHint: 'Bawat linya ay isang tala, hanggang lima bawat App. Hindi pinapalitan ng mga tala ang mga tanong sa «Ano ang pinapayagan sa screen».',
    notesNoApps: 'Lalabas dito ang mga App kapag nagtrabaho na si DuoWave sa mga ito at sinagot mo ang «Lagi».',
    notesPlaceholder: 'Halimbawa: sumagot lang sa mga private na chat',
    notesSave: 'I-save',
    notesCancel: 'Kanselahin',
    notesDelete: 'I-delete ang mga tala',
    notesWith: 'May mga tala',
    notesAdd: 'Magdagdag ng App',
    notesPick: 'Pumili ng App',
    // The layer over the screen: the question in place
};

export default tl;
