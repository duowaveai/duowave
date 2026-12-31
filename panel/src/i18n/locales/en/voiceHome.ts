// Texts of «Voice and hearing» (screens/voice-home.tsx: the windows «Wake word» and the character voice's model, the
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/voiceHome';

const en: Translation<typeof ru> = {
    pageVoice: 'Voice',
    pageVoiceSub: 'Who speaks, the model, your own voice',
    pageHearing: 'Hearing',
    pageHearingSub: 'Who listens, the model, the word',

    waitTitle: 'Voice is waiting',
    waitPill: (name: string) => `${name} is waiting for your decision`,
    waitPillFailed: (name: string) => `${name}: the voice did not start`,
    waitPillModel: (name: string, model: string) => `${name}: installing ${model}`,
    waitPillAnyModel: (name: string) => `${name}: installing the voice model`,
    waitPillBackup: (name: string) => `${name}: installing a backup voice`,
    backupCant: (name: string) => `The voice of ${name} won’t run on this computer.`,
    backupCant__mac: (name: string) => `The voice of ${name} won’t run on this Mac.`,
    backupInstall: (name: string, voice: string) => `Installing the backup voice ${voice}. Here ${name} will speak with it.`,
    backupChip: (name: string) => `${name} · backup voice`,
    waitPillFile: (name: string) => `${name}: downloading the voice`,
    waitPillImprint: (name: string) => `${name}: taking the voice`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'A voice is waiting for your decision',
    waitOn: (computer: string) => `on “${computer}”`,
    waitMeanwhile: 'Until you answer, the previous voice speaks.',
    waitLater: 'Decide later',
    waitAdminOnly: 'The owner can answer.',

    modelTitle: (name: string) => `Voice model of “${name}”`,
    modelSub: (computer: string) => `Sounds on “${computer}”`,
    modelNow: (engine: string, state: string) => `Now ${engine}, ${state}`,
    modelApply: (engine: string) => `Move to ${engine}`,
    modelApplied: 'The choice is saved: the model installs on the computer, and the voice switches by itself.',
    modelAway: 'The computer with the voice is offline. You can choose the model when it is back.',
    modelNone: 'The computer has no model this voice can sound on, so the backup voice speaks.',
    modelNoRoom: (list: string, free: string) => `These do not fit on the disk: ${list}. ${free} GB free.`,

    ownHereOnly: 'The own voice is recorded on the Turbo computer. Open DuoWave on it: “Settings” → “Deevi”.',
    ownRowSub: 'A voice from your recording',
    ownCount: (n: number) => `Voices taken: ${n}`,
    ownCreate: 'Create your voice',

    computerVoices: 'Computer voices',
    computerHearing: 'Computer hearing',

    wordTitle: 'Wake word',
    wordsTitle: 'Words',
    wordIs: (word: string) => `Answers to “${word}”.`,
    wordDefault: (word: string) => `Answers to “${word}”, as out of the box.`,
    wordAbout: 'An own word comes with a character. There are no words yet, and you can find them in the catalog.',
    wordAboutMany: 'It listens for one word: turn on another one, and the former one turns off. A word that is off takes no memory of the speaker.',
    wordAliceOnly: (word: string) => `Only “${word}”`,
    wordListening: 'Listening',
    wordOff: 'Off',
    wordTurnOn: 'Turn on',
    wordTurnOff: 'Turn off',
    wordFind: 'Find a word',
    wordRemoveAll: 'Remove all words',
    wordRemoveAllTitle: 'Remove all words?',
    wordRemoveAllText: 'The words are erased from the speaker, freeing its memory and storage. The speaker will answer to its own word. You can bring the words back from the catalog.',
    wordOpen: 'Choose a character',

    briefTitle: 'Voice and hearing',
    briefVoice: 'Voice',
    briefHearing: 'Hearing',
    briefVoiceAbout: 'Who speaks, the model, your own voice',
    briefHearingAbout: 'The recognition model',

    onbOwnTitle: 'Or your own voice',
    onbOwnAbout: 'The speaker can answer in your voice: read a minute of text aloud, and the voice is ready in a minute.',
    onbOwnCreate: 'Create your voice',
    onbOwnOn: 'Done: the speaker speaks in your voice.',
    onbOwnStationMissed: (problem: string) => `The voice is ready, but the speaker did not switch: ${problem}. Switch it in “Settings” → “Deevi”.`,
};

export default en;
