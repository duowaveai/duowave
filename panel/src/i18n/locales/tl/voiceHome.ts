// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const tl: PartialTranslation<typeof ru> = {
    pageVoice: 'Boses',
    pageVoiceSub: 'Sino ang nagsasalita, ang Model, ang sarili mong boses',
    pageHearing: 'Pandinig',
    pageHearingSub: 'Sino ang nakikinig, ang Model, ang salita',

    waitTitle: 'May hinihintay na boses',
    waitPill: (name: string) => `${name}: hinihintay ang desisyon mo`,
    waitPillFailed: (name: string) => `${name}: hindi umandar ang boses`,
    waitPillModel: (name: string, model: string) => `${name}: ini-install ang ${model}`,
    waitPillAnyModel: (name: string) => `${name}: ini-install ang Model ng boses`,
    waitPillBackup: (name: string) => `${name}: ini-install ang backup na boses`,
    backupCant: (name: string) => `Hindi tatakbo ang boses ni ${name} sa computer na ito.`,
    backupCant__mac: (name: string) => `Hindi tatakbo ang boses ni ${name} sa Mac na ito.`,
    backupInstall: (name: string, voice: string) => `Ini-install ang backup na boses na ${voice}. Dito magsasalita si ${name} gamit ito.`,
    backupChip: (name: string) => `${name} · backup na boses`,
    waitPillFile: (name: string) => `${name}: dinadownload ang boses`,
    waitPillImprint: (name: string) => `${name}: kinukuha ang boses`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'May boses na hinihintay ang desisyon mo',
    waitOn: (computer: string) => `sa “${computer}”`,
    waitMeanwhile: 'Hangga’t hindi ka pa sumasagot, ang dati nang boses ang nagsasalita.',
    waitLater: 'Ipagpatuloy mamaya',
    waitAdminOnly: 'Ang may-ari lang ang pwedeng sumagot.',

    modelTitle: (name: string) => `Model ng boses ni “${name}”`,
    modelSub: (computer: string) => `Tumutugtog sa “${computer}”`,
    modelNow: (engine: string, state: string) => `Ngayon ${engine}, ${state}`,
    modelApply: (engine: string) => `Ilipat sa ${engine}`,
    modelApplied: 'Naka-save ang pinili mo: mai-install ang Model sa computer, at magpapalit ang boses nang mag-isa.',
    modelAway: 'Offline ang computer na may boses. Pwede kang pumili ng Model kapag bumalik na ito.',
    modelNone: 'Walang Model sa computer na pwedeng gamitin ng boses na ito, kaya ang backup na boses ang nagsasalita.',
    modelNoRoom: (list: string, free: string) => `Hindi kakasya sa disk: ${list}. ${free} GB ang libre.`,
    ownHereOnly: 'Sa Turbo na computer nire-record ang sariling boses. Buksan ang DuoWave doon: “Mga Setting” → “Deevi”.',

    ownRowSub: 'Boses mula sa recording mo',
    ownCount: (n: number) => `Mga boses na nakuha: ${n}`,
    ownCreate: 'Gumawa ng sariling boses',

    computerVoices: 'Mga boses ng computer',
    computerHearing: 'Pandinig ng computer',

    wordTitle: 'Wake word',
    wordsTitle: 'Mga salita',
    wordIs: (word: string) => `Sumasagot sa “${word}”.`,
    wordDefault: (word: string) => `Sumasagot sa “${word}”, gaya ng default.`,
    wordAbout: 'Kasama ng character ang sariling salita. Wala pang salita, pero pwede kang maghanap sa catalog.',
    wordAboutMany: 'Isang salita lang ang pinakikinggan: i-on ang isa pa, at ma-o-off ang nauna. Ang naka-off na salita ay hindi gumagamit ng memorya ng Speaker.',
    wordAliceOnly: (word: string) => `“${word}” lang`,
    wordListening: 'Nakikinig',
    wordOff: 'Off',
    wordTurnOn: 'I-on',
    wordTurnOff: 'I-off',
    wordFind: 'Maghanap ng salita',
    wordRemoveAll: 'Tanggalin lahat ng salita',
    wordRemoveAllTitle: 'Tanggalin lahat ng salita?',
    wordRemoveAllText: 'Mabubura ang mga salita sa Speaker, at malalaya ang memorya at storage nito. Sasagot ang Speaker sa sarili niyang salita. Pwede mong ibalik ang mga salita mula sa catalog.',
    wordOpen: 'Pumili ng character',

    briefTitle: 'Boses at pandinig',
    briefVoice: 'Boses',
    briefHearing: 'Pandinig',
    briefVoiceAbout: 'Sino ang nagsasalita, ang Model, ang sarili mong boses',
    briefHearingAbout: 'Model ng pagkilala',

    onbOwnTitle: 'O ang boses mo',
    onbOwnAbout: 'Pwedeng sumagot ang Speaker gamit ang boses mo: basahin nang malakas ang isang minutong teksto, at matatapos ang boses sa isang minuto.',
    onbOwnCreate: 'Gumawa ng sariling boses',
    onbOwnOn: 'Tapos: nagsasalita ang Speaker gamit ang boses mo.',
    onbOwnStationMissed: (problem: string) => `Handa na ang boses, pero hindi lumipat ang Speaker: ${problem}. Ilipat ito sa “Mga Setting” → “Deevi”.`,
};

export default tl;
