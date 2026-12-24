// German: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const words: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“„]/.test(name) ? name : `„${name}“`),
    title: (name: string) => `${name} installieren`,
    lead: 'Ich installiere alles, was nötig ist, und sage Ihnen, wenn Sie es rufen können.',
    what: 'Was installiert wird',
    rights: 'Auf einmal erlauben',
    cancel: 'Nicht jetzt',
    start: 'Alles installieren',
    close: 'Schließen',
    hide: 'Ausblenden',
    retry: 'Erneut versuchen',
    open: 'Öffnen',
    later: 'Machen Sie auf der Karte der App weiter — der Assistent zeigt, wo er stehen geblieben ist.',
    resume: 'Installation fortsetzen',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} antwortet bald zu Hause`,
    stepVoice: 'Die Stimme auf dem Computer',
    stepApp: (name: string) => `${name} startet`,


    sayWord: (word: string) => `Sagen Sie: „${word}, wie geht es dir?“`,
    sayPhrase: (word: string, phrase: string) => `Sagen Sie: „${word}, ${phrase}“`,
    vpnPhrase: 'schalte das VPN ein',
    readyApp: (name: string) => `Fertig: ${name} läuft`,
    settling: (name: string) => `${name} richtet sich noch ein`,
    settlingModel: (name: string, percent: number) => `${name} richtet sich ein · Modell ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} richtet sich ein · Stimme ${percent} %`,
    settlingStalled: (name: string) => `${name} richtet sich ein · der Download stockt — ich versuche es erneut`,
    settlingAway: (name: string) => `${name} richtet sich ein · wartet auf den Computer`,
    settlingFailed: (name: string) => `${name}: die Stimme wurde nicht installiert`,
    settlingTitle: (name: string) => `${name} richtet sich ein`,
    settlingAbout: 'Die Figur und ihr Wort stehen. Die Stimme wird auf dem Computer installiert — bis dahin antwortet die alte Stimme, die neue schaltet sich von selbst ein.',
    settlingModelRow: 'Stimmmodell',
    settlingModelWait: 'Download wird vorbereitet',
    settlingModelDone: 'installiert',
    settlingAwayLong: 'der Computer ist offline — es geht weiter, sobald er zurück ist',
    settlingVoiceRow: 'Stimme der Figur',
    settlingVoiceOn: 'wird eingeschaltet',
    settlingVoiceLater: 'nach dem Modell',
    settlingDrop: 'Nicht mehr beobachten',
    settlingNothingToRetry: 'Nichts zu wiederholen: Die Stimme wartet nicht mehr auf das Modell.',
    pillWaits: (name: string) => `${name} — wartet auf den Lautsprecher`,
    pillPreparing: (name: string) => `${name} — wird am Lautsprecher vorbereitet`,
    pillBlocked: (name: string) => `${name}: der Lautsprecher kann sein Set nicht laden`,
    blockedTitle: (name: string) => `${name} ist noch nicht installiert`,
    blockedText: (why: string) => `Der Lautsprecher kann das Set mit dieser Figur nicht laden. Ich versuche es alle zwei Minuten erneut. Der Grund: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'der Feed antwortet nicht',
    blockedDrop: 'Nicht installieren',
    blockedKeep: 'Warten',
    pillGoing: (name: string, percent: number) => `${name} wird installiert, ${percent} %`,
    pillMany: (count: number, percent: number) => `${count} ${plural(count, { one: 'App wird', other: 'Apps werden' })} installiert, ${percent} %`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Fertig: ${name}`,
    engineSection: 'Stimmmodell',
    engineOnReady: (engine: string) => `Die Stimme auf ${engine} — sie ist schon installiert`,
    engineOther: 'Andere wählen',
    engineReady: 'schon auf dem Computer',
    engineLoading: (percent: number) => `wird geladen · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} GB Download · RAM etwa ${ram} GB`,
    engineWay: { snapshot: 'die Stimme ist dafür bereits fertig', reference: 'nimmt die Stimme aus einem Muster', none: '' },
    engineNoRoom: (need: string, free: string) => `passt nicht: braucht ${need} GB, ${free} GB frei`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB frei auf dem Computer: ${names.join(' und ')} passt nicht. ${fit} ${size ? `passt — ${size} GB` : 'ist schon installiert'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `Auf dem Computer sind ${free} GB frei. Das kleinste Modell, ${smallest}, braucht ${need} GB. Geben Sie noch ${more} GB frei.`,
    ramShort: (need: string, free: string) => `RAM ist knapp: Die Stimme braucht etwa ${need} GB, ${free} GB frei — es könnte ruckeln.`,
    turboAway: (computer: string) => `Der Computer „${computer}“ ist offline — die Stimme wird installiert, sobald er aufwacht. Die Auswahl bleibt erhalten.`,
    stepModel: (engine: string, computer: string) => `Modell ${engine} auf „${computer}“`,
    stepVoiceOn: (name: string, computer: string) => `Stimme von ${name} auf „${computer}“`,
    doneTitle: 'Fertig',
    alice: 'Lautsprecher',
};

export default words;
