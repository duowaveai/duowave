// Texts of an install on its way: its steps, the voice of a character, the pill (magicplace/plan.ts, pill.tsx).
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/wizard';

const en: Translation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `Install ${name}`,
    lead: 'I will install everything it needs and tell you when you can call it.',
    what: 'What will be installed',
    rights: 'Allow at once',
    cancel: 'Not now',
    start: 'Install all',
    close: 'Close',
    hide: 'Hide',
    retry: 'Try again',
    open: 'Open',
    later: 'Continue from the app’s card — the wizard shows where it stopped.',
    resume: 'Continue the install',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} will answer at home`,
    stepVoice: 'The voice on the computer',
    stepApp: (name: string) => `${name} is starting`,


    sayWord: (word: string) => `Say: “${word}, how are you?”`,
    sayPhrase: (word: string, phrase: string) => `Say: “${word}, ${phrase}”`,
    vpnPhrase: 'turn on the VPN',
    readyApp: (name: string) => `Done: ${name} is running`,
    settling: (name: string) => `${name} is still settling in`,
    settlingModel: (name: string, percent: number) => `${name} is settling in · model ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} is settling in · voice ${percent} %`,
    settlingStalled: (name: string) => `${name} is settling in · the download stalled — retrying`,
    settlingAway: (name: string) => `${name} is settling in · waiting for the computer`,
    settlingFailed: (name: string) => `${name}: the voice did not install`,
    settlingTitle: (name: string) => `${name} is settling in`,
    settlingAbout: 'The character and its word are in place. The voice is installing on the computer — the old voice answers until then, the new one switches on by itself.',
    settlingModelRow: 'Voice model',
    settlingModelWait: 'getting the download ready',
    settlingModelDone: 'installed',
    settlingAwayLong: 'the computer is offline — it goes on once it is back',
    settlingVoiceRow: 'Character voice',
    settlingVoiceOn: 'switching on',
    settlingVoiceLater: 'after the model',
    settlingDrop: 'Stop watching',
    settlingNothingToRetry: 'Nothing to retry: the voice no longer waits for the model.',
    pillWaits: (name: string) => `${name} — waiting for the speaker`,
    pillPreparing: (name: string) => `${name} — preparing on the speaker`,
    pillBlocked: (name: string) => `${name}: the speaker cannot download its set`,
    blockedTitle: (name: string) => `${name} is not installed yet`,
    blockedText: (why: string) => `The speaker cannot download the set with this character. I try again every two minutes. The reason: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'the feed does not answer',
    blockedDrop: 'Do not install',
    blockedKeep: 'Wait',
    pillGoing: (name: string, percent: number) => `Installing ${name}, ${percent}%`,
    pillMany: (count: number, percent: number) => `Installing ${count} ${plural(count, { one: 'app', other: 'apps' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Done: ${name}`,
    engineSection: 'Voice model',
    engineOnReady: (engine: string) => `The voice on ${engine} — it is already installed`,
    engineOther: 'Choose another',
    engineReady: 'already on the computer',
    engineLoading: (percent: number) => `downloading · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `downloads ${gb} GB · RAM about ${ram} GB`,
    engineWay: { snapshot: 'the voice is ready for it', reference: 'takes the voice from a sample', none: '' },
    engineNoRoom: (need: string, free: string) => `won’t fit: needs ${need} GB, ${free} GB free`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB free on the computer: ${names.join(' and ')} won’t fit. ${fit} ${size ? `fits — ${size} GB` : 'is already installed'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `The computer has ${free} GB free. The smallest model, ${smallest}, needs ${need} GB. Free up ${more} GB more.`,
    ramShort: (need: string, free: string) => `RAM is tight: the voice needs about ${need} GB, ${free} GB free — it may lag.`,
    turboAway: (computer: string) => `The computer “${computer}” is offline — the voice installs when it wakes up. The choice is kept.`,
    stepModel: (engine: string, computer: string) => `${engine} model on “${computer}”`,
    stepVoiceOn: (name: string, computer: string) => `${name}’s voice on “${computer}”`,
    doneTitle: 'Done',
    alice: 'Speaker',
};

export default en;
