// «Features» (docs/plans/settings-simple.md): the page of the three features as cards, and the folds of their own pages
// (screens/set/features.tsx, screens/dictation.tsx, meetings.tsx, touch.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/setFeatures';

const en: Translation<typeof ru> = {
    // The cards
    dictation: 'Speak, and the text goes where the cursor is.',
    meetings: 'Records a call and writes what was agreed.',
    touch: 'Clicks and types on the screen as you tell it.',
    recordings: (n: number): string => (n > 0 ? `Recordings: ${n}` : 'No recordings yet'),
    needsAccess: 'Needs permission',
    unfit: 'Not for this computer',
    apps: 'Apps with their own settings',

    // What a feature hears with
    auto: 'Automatic',
    thisComputer: 'On this computer',
    openPage: (page: string) => `Open “${page}”`,

    // Dictation
    moreDictation: 'Language, recognition, microphone, sounds, text input',
    hearing: 'Hearing',
    sound: 'Sound',
    input: 'Input',

    // Meeting notes
    moreMeetings: 'Computer’s sound, language, microphone, kind of notes',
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
