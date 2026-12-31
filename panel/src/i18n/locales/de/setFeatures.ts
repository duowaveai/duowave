// German: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Sprechen Sie, und der Text landet dort, wo der Cursor ist.',
    meetings: 'Nimmt einen Anruf auf und schreibt, was vereinbart wurde.',
    touch: 'Klickt und tippt auf dem Bildschirm, wie Sie es sagen.',
    needsAccess: 'Braucht eine Erlaubnis',
    unfit: 'Nicht für diesen Computer',
    unfit__mac: 'Nicht für diesen Mac',
    recordings: (n: number): string => (n > 0 ? `Aufnahmen: ${n}` : 'Noch keine Aufnahmen'),

    // What a feature hears with
    auto: 'Automatisch',
    thisComputer: 'Auf diesem Computer',
    thisComputer__mac: 'Auf diesem Mac',
    openPage: (page: string) => `„${page}“ öffnen`,

    // Dictation
    moreDictation: 'Sprache, Erkennung, Mikrofon, Töne, Texteingabe',
    hearing: 'Hören',
    sound: 'Ton',
    input: 'Eingabe',

    // Meeting notes
    moreMeetings: 'Ton des Computers, Sprache, Mikrofon, Art der Notizen',
    moreMeetings__mac: 'Ton des Macs, Sprache, Mikrofon, Art der Notizen',
    recent: 'Zuletzt',
    all: (n: number) => `Alle ${n}`,
    fewer: 'Weniger anzeigen',
    transcriptAndNotes: 'Transkript und Notizen',

    // ScreenWave
    moreTouch: 'Wer es rufen darf, Telefone, Notizen zu Apps',
    touchKey: 'Drücken Sie sie und sagen Sie, was zu tun ist.',
    change: 'Ändern',
    choose: 'Auswählen',
    works: 'So funktioniert es',
    touchHearing: 'Hören',
    touchHearingSub: 'Befehle hört dasselbe, was Sie im Gespräch hört.',
    touchVoice: 'Stimme der Antworten',
    touchVoiceSub: 'Dieselbe, mit der Deevi antwortet.',
};

export default words;
