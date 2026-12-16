// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'piraso', other: 'mga piraso' });

const tl: PartialTranslation<typeof ru> = {
    reading: 'Binabasa ang mga meeting',
    notHere: 'Nare-record ang mga meeting sa DuoWave app sa computer na ito.',

    recordSection: 'Pag-record',
    start: 'Simulan ang recording',
    startSub: 'Nare-record ang mic mo at ang tunog ng computer, ibig sabihin ang ibang tao sa tawag. Lumalabas ang transcript habang nagpapagpatuloy.',
    startSubMic: 'Nare-record ang mic mo. Lumalabas ang transcript habang nagpapagpatuloy.',
    stop: 'I-stop',
    recording: 'Nagre-record',
    microphone: (name: string) => `Mic: ${name}`,
    fellBack: 'Wala ang napiling mic, ang automatic ang nakikinig.',
    withSystem: 'Nare-record din ang tunog ng computer.',
    withoutSystem: 'Hindi nare-record ang tunog ng computer, mic lang.',
    finishing: (left: number) => (left > 0 ? 'Tinatapos ang transcript: ${left} ${pieces(left)} na lang ang natitira.' : 'Sine-save ang meeting.'),
    waitingWords: 'Lalabas dito ang mga salita pagkatapos makilala.',
    missed: (n: number) => 'Hindi nakilala ang ${n} ${pieces(n)}. Nandoon ang tunog nila sa recording.',
    micStopped: (problem: string) => `Nagpatigil ang mic sa pakikinig: ${problem}`,
    systemStopped: (problem: string) => `Hindi na nare-record ang tunog ng computer: ${problem}`,
    savingFailed: (problem: string) => `Hindi nase-save ang recording sa disk: ${problem}`,
    you: 'Ikaw',
    others: 'Iba pa',

    settingsSection: 'Paano mag-record',
    systemSound: 'Tunog ng computer',
    systemSoundSub: 'Mga boses ng ibang tao sa Zoom, Meet, Telegram at iba pang tawag. Kung wala ito, mic mo lang ang nare-record.',
    systemSoundMac: 'Nare-record ng Mac ang sariling tunog simula macOS 14.6. Sa Mac na ito, mic lang ang nare-record.',
    systemSoundLinux: 'Sa Linux, hindi pa nare-record ang tunog ng computer. Mic lang ang nare-record.',
    systemSoundNo: 'Hindi makapag-record ng sariling tunog ang computer na ito. Mic lang ang nare-record.',
    systemSoundAsk: 'Sa unang beses, hihingi ng pahintulot ang macOS para i-record ang tunog ng computer.',
    languageTitle: 'Wika ng meeting',
    languageSub: 'Ang wikang ginagamit ng mga tao. Siya rin ang gagamitin sa mga notes.',
    hearingTitle: 'Ano ang kumikilala',
    hearingNote: 'Pumupunta lang sa cloud ang tunog kung cloud ang napili.',
    micTitle: 'Mic',

    notesSection: 'Mga Notes',
    templateTitle: 'Uri ng notes',
    templateSub: 'Paano inaayos ng Thinking ang meeting: ano ang pinag-usapan, ano ang napagpasyahan, sino ang gagawa.',
    templates: {
        standard_meeting: 'Karaniwang meeting',
        daily_standup: 'Araw-araw na stand-up',
        project_sync: 'Sync ng Proyekto',
        retrospective: 'Retrospective',
        client_call: 'Tawag sa client',
    },
    notesAtEnd: 'Mga notes agad pagkatapos ng meeting',
    notesAtEndSub: 'Kung hindi, ginagawa ang mga ito sa “Gumawa ng notes” sa meeting.',
    writer: (model: string) => `Ang Thinking ang sumusulat ng notes: ${model}.`,
    writerAny: 'Ang Thinking ang sumusulat ng notes.',
    writerCloud: 'Cloud Model ito: napupunta rito ang transcript para sa mga notes.',
    writerNone: 'Ang Thinking ang sumusulat ng notes, at hindi pa ito naka-set up.',
    openModel: 'Buksan ang “Model”',

    listSection: 'Mga narecord na meeting',
    listEmpty: 'Wala pang meeting. Simulan ang recording kapag may tumawag.',
    untitled: (when: string) => `Meeting ${when}`,
    minutes: (n: number) => `${n} min`,
    stateCut: 'Naantala',
    stateRecording: 'Nagre-record',
    notesChip: 'Mga Notes',
    writingChip: 'Sumusulat ng notes',
    kept: 'Naka-store ang tunog, transcript at mga notes sa computer na ito, sa data folder ng DuoWave.',

    back: 'Mga Meeting',
    notFound: 'Walang ganyang meeting.',
    cut: 'Naantala ang recording: nagsara ang app bago matapos. Naka-save lahat hanggang sa huling save point.',
    makeNotes: 'Gumawa ng notes',
    remakeNotes: 'Gawing muli',
    writingNotes: 'Sumusulat ng notes…',
    noNotes: 'Wala pang notes.',
    notesFailed: (problem: string) => `Hindi naging okay ang mga notes: ${problem}`,
    copyNotes: 'I-copy',
    copied: 'Na-copy na',
    transcript: 'Transcript',
    transcriptEmpty: 'Walang salita sa meeting.',
    reveal: (mac: boolean) => (mac ? 'Ipakita sa Finder' : 'Ipakita sa folder'),
    remove: 'I-delete ang meeting',
    removeTitle: 'I-delete ang meeting?',
    removeText: 'Made-delete ang tunog, transcript at mga notes sa computer na ito. Hindi na ito maibabalik.',
    removeYes: 'I-delete',
};

export default tl;
