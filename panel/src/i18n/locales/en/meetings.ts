// Texts of Meetings (docs/plans/hearing-core-and-apps.md, stage 3): Settings → Meetings, recording a call or a meeting,
// its transcript and its notes.
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'piece', other: 'pieces' });

const en: Translation<typeof ru> = {
    reading: 'Reading the meetings',
    notHere: 'Meetings are recorded in the DuoWave app on this computer.',

    recordSection: 'Recording',
    start: 'Start recording',
    startSub: 'Your microphone and the computer’s sound, that is the others in the call, are recorded. The transcript comes as it goes.',
    startSubMic: 'Your microphone is recorded. The transcript comes as it goes.',
    stop: 'Stop',
    recording: 'Recording',
    microphone: (name: string) => `Microphone: ${name}`,
    fellBack: 'The chosen microphone is not there, the automatic one listens.',
    withSystem: 'The computer’s sound is recorded too.',
    withoutSystem: 'The computer’s sound is not recorded, only the microphone.',
    finishing: (left: number) => (left > 0 ? `Finishing the transcript: ${left} ${pieces(left)} left.` : 'Saving the meeting.'),
    waitingWords: 'The words appear here as soon as they are recognised.',
    missed: (n: number) => `${n} ${pieces(n)} not recognised. Their sound is in the recording.`,
    micStopped: (problem: string) => `The microphone stopped listening: ${problem}`,
    systemStopped: (problem: string) => `The computer’s sound stopped being recorded: ${problem}`,
    savingFailed: (problem: string) => `The recording is not being saved to disk: ${problem}`,
    you: 'You',
    others: 'Others',

    systemSound: 'Record the computer’s sound',
    systemSoundSub: 'The voices of the others in Zoom, Meet, Telegram and other calls. Without it only your microphone is recorded.',
    systemSoundMac: 'A Mac records its own sound from macOS 14.6. On this Mac only the microphone is recorded.',
    systemSoundLinux: 'On Linux the computer’s sound is not recorded yet. Only the microphone is recorded.',
    systemSoundNo: 'This computer cannot record its own sound. Only the microphone is recorded.',
    systemSoundAsk: 'The first time, macOS asks for permission to record the computer’s sound.',
    languageTitle: 'Meeting language',
    languageSub: 'The language people speak. The notes are written in it too.',
    hearingTitle: 'What recognises',
    hearingNote: 'The sound goes to the cloud only if the cloud is chosen.',
    micTitle: 'Microphone',

    notesSection: 'Notes',
    templateTitle: 'Kind of notes',
    templateSub: 'How Thinking lays out the meeting: what was discussed, what was decided, who does what.',
    templates: {
        standard_meeting: 'Standard meeting',
        daily_standup: 'Daily stand-up',
        project_sync: 'Project sync',
        retrospective: 'Retrospective',
        client_call: 'Client call',
    },
    notesAtEnd: 'Write notes right after the meeting',
    notesAtEndSub: 'Otherwise they are made with “Make notes” on the meeting.',
    writer: (model: string) => `Thinking writes the notes: ${model}.`,
    writerAny: 'Thinking writes the notes.',
    writerCloud: 'It is a cloud model: the transcript goes to it for the notes.',
    writerNone: 'Thinking writes the notes, and it is not set up yet.',

    listEmpty: 'No meetings yet. Start recording when a call begins.',
    untitled: (when: string) => `Meeting ${when}`,
    minutes: (n: number) => `${n} min`,
    stateCut: 'Cut short',
    stateRecording: 'Recording',
    notesChip: 'Notes',
    writingChip: 'Writing notes',
    kept: 'The sound, the transcript and the notes are kept on this computer, in DuoWave’s data folder.',

    notFound: 'There is no such meeting.',
    cut: 'The recording was cut short: the app closed before it ended. Everything up to the last save point is kept.',
    makeNotes: 'Make notes',
    remakeNotes: 'Make again',
    writingNotes: 'Writing notes…',
    noNotes: 'No notes yet.',
    notesFailed: (problem: string) => `The notes did not work out: ${problem}`,
    copyNotes: 'Copy',
    copied: 'Copied',
    transcript: 'Transcript',
    transcriptEmpty: 'There were no words in the meeting.',
    reveal: (mac: boolean) => (mac ? 'Show in Finder' : 'Show in folder'),
    remove: 'Delete meeting',
    removeTitle: 'Delete the meeting?',
    removeText: 'The sound, the transcript and the notes are deleted from this computer. They cannot be brought back.',
    removeYes: 'Delete',
};

export default en;
