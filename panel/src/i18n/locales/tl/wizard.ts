// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const tl: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `I-install ang ${name}`,
    lead: 'I-i-install ko lahat ng kailangan at sasabihan kita kapag pwede mo nang tawagin.',
    what: 'Ano ang ii-install',
    rights: 'Payagan agad',
    cancel: 'Hindi ngayon',
    start: 'I-install lahat',
    close: 'Isara',
    hide: 'Itago',
    retry: 'Subukan ulit',
    open: 'Buksan',
    later: 'Ipatuloy mula sa card ng App — ipapakita ng wizard kung saan ito huminto.',
    resume: 'Ipatuloy ang install',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `Sasagot si ${name} sa bahay`,
    stepVoice: 'Ang Boses sa computer',
    stepApp: (name: string) => `Sinisimulan ang ${name}`,


    sayWord: (word: string) => `Sabihin: “${word}, kumusta ka?”`,
    sayPhrase: (word: string, phrase: string) => `Sabihin: “${word}, ${phrase}”`,
    vpnPhrase: 'i-on ang VPN',
    readyApp: (name: string) => `Tapos na: tumatakbo na ang ${name}`,
    settling: (name: string) => `Nag-aayos pa ang ${name}`,
    settlingModel: (name: string, percent: number) => `Nag-aayos pa ang ${name} · model ${percent} %`,
    settlingVoice: (name: string, percent: number) => `Nag-aayos pa ang ${name} · boses ${percent} %`,
    settlingStalled: (name: string) => `Nag-aayos pa ang ${name} · huminto ang download — sinubukan ulit`,
    settlingAway: (name: string) => `Nag-aayos pa ang ${name} · hinihintay ang computer`,
    settlingFailed: (name: string) => `${name}: hindi na-install ang Boses`,
    settlingTitle: (name: string) => `Nag-aayos pa ang ${name}`,
    settlingAbout: 'Nandoon na ang character at ang wake word nito. Ini-install ang Boses sa computer — hanggang doon, ang lumang Boses ang sumasagot, at ang bago ay papalit nang mag-isa.',
    settlingModelRow: 'Voice model',
    settlingModelWait: 'inihahanda ang download',
    settlingModelDone: 'na-install',
    settlingAwayLong: 'offline ang computer — itutuloy kapag bumalik na ito',
    settlingVoiceRow: 'Boses ng character',
    settlingVoiceOn: 'ini-on',
    settlingVoiceLater: 'pagkatapos ng model',
    settlingDrop: 'Itigil ang pagsubaybay',
    settlingNothingToRetry: 'Walang muling subukan: hindi na hinihintay ng Boses ang model.',
    pillWaits: (name: string) => `${name} — hinihintay ang Speaker`,
    pillPreparing: (name: string) => `${name} — inihahanda sa Speaker`,
    pillBlocked: (name: string) => `${name}: hindi ma-download ng Speaker ang set nito`,
    blockedTitle: (name: string) => `Hindi pa na-install ang ${name}`,
    blockedText: (why: string) => `Hindi ma-download ng Speaker ang set na may character na ito. Sinusubukan ko ulit tuwing dalawang minuto. Ang dahilan: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'hindi sumasagot ang feed',
    blockedDrop: 'Huwag i-install',
    blockedKeep: 'Maghintay',
    pillGoing: (name: string, percent: number) => `Ini-install ang ${name}, ${percent}%`,
    pillMany: (count: number, percent: number) => `Ini-install ang ${count} ${plural(count, { one: 'App', other: 'App' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Tapos na: ${name}`,
    engineSection: 'Voice model',
    engineOnReady: (engine: string) => `Ang Boses sa ${engine} — naka-install na ito`,
    engineOther: 'Pumili ng iba',
    engineReady: 'naka-install na sa computer',
    engineLoading: (percent: number) => `din-download · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} GB ang i-download · RAM mga ${ram} GB`,
    engineWay: { snapshot: 'handa na ang Boses para rito', reference: 'kinukuha ang Boses mula sa sample', none: '' },
    engineNoRoom: (need: string, free: string) => `hindi kakasya: kailangan ${need} GB, ${free} GB ang libre`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB ang libre sa computer: ${names.join(' at ')} ay hindi kakasya. ${fit} ${size ? `kakasya — ${size} GB` : 'ay naka-install na'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `May ${free} GB na libre sa computer. Kailangan ng pinakamaliit na model, ang ${smallest}, ng ${need} GB. Mag-free up pa ng ${more} GB.`,
    ramShort: (need: string, free: string) => `Siksik ang RAM: kailangan ng Boses mga ${need} GB, ${free} GB ang libre — maaaring mag-lag.`,
    turboAway: (computer: string) => `Offline ang computer na “${computer}” — mai-install ang Boses kapag gumising na ito. Naka-save ang pinili mo.`,
    stepModel: (engine: string, computer: string) => `Model na ${engine} sa “${computer}”`,
    stepVoiceOn: (name: string, computer: string) => `Boses ni ${name} sa “${computer}”`,
    doneTitle: 'Tapos na',
    alice: 'Speaker',
};

export default tl;
