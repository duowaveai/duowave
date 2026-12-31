// Dictation, meetings and ScreenWave (docs/plans/settings-simple.md): their rows on a computer's page and the folds of
// their own pages (screens/device-own.tsx, dictation.tsx, meetings.tsx, touch.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/setFeatures';

const en: Translation<typeof ru> = {
    // The cards
    dictation: 'Speak, and the text goes where the cursor is.',
    meetings: 'Records a call and writes what was agreed.',
    touch: 'Clicks and types on the screen as you tell it.',
    needsAccess: 'Needs permission',
    unfit: 'Not for this computer',
    unfit__mac: 'Not for this Mac',
    recordings: (n: number): string => (n > 0 ? `Recordings: ${n}` : 'No recordings yet'),

    // What a feature hears with
    auto: 'Automatic',
    thisComputer: 'On this computer',
    thisComputer__mac: 'On this Mac',
    openPage: (page: string) => `Open “${page}”`,

    // Dictation
    moreDictation: 'Language, recognition, microphone, sounds, text input',
    hearing: 'Hearing',
    sound: 'Sound',
    input: 'Input',

    // Meeting notes
    moreMeetings: 'Computer’s sound, language, microphone, kind of notes',
    moreMeetings__mac: 'Mac’s sound, language, microphone, kind of notes',
    recent: 'Recent',
    all: (n: number) => `All ${n}`,
    fewer: 'Show fewer',
    transcriptAndNotes: 'Transcript and notes',

    // ScreenWave
    moreTouch: 'Who may call it, phones, notes for apps',
    touchKey: 'Press it and say what to do.',
    change: 'Change',
    choose: 'Choose',
    works: 'How it works',
    touchHearing: 'Hearing',
    touchHearingSub: 'Commands are heard by what hears you in a talk.',
    touchVoice: 'Voice of answers',
    touchVoiceSub: 'The one Deevi answers with.',
};

export default en;
