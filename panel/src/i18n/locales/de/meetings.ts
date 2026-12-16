// German: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'Teil', other: 'Teile' });

const de: PartialTranslation<typeof ru> = {
    reading: 'Meetings werden gelesen',
    notHere: 'Meetings werden in der DuoWave-App auf diesem Computer aufgegenommen.',

    recordSection: 'Aufnahme',
    start: 'Aufnahme starten',
    startSub: 'Ihr Mikrofon und der Ton des Computers, also die anderen im Anruf, werden aufgenommen. Das Transkript läuft sofort mit.',
    startSubMic: 'Ihr Mikrofon wird aufgenommen. Das Transkript läuft sofort mit.',
    stop: 'Stopp',
    recording: 'Aufnahme läuft',
    microphone: (name: string) => `Mikrofon: ${name}`,
    fellBack: 'Das gewählte Mikrofon ist nicht da, das automatische hört zu.',
    withSystem: 'Der Ton des Computers wird auch aufgenommen.',
    withoutSystem: 'Der Ton des Computers wird nicht aufgenommen, nur das Mikrofon.',
    finishing: (left: number) => (left > 0 ? `Transkript wird fertiggestellt: noch ${left} ${pieces(left)}.` : 'Meeting wird gespeichert.'),
    waitingWords: 'Die Wörter erscheinen hier, sobald sie erkannt werden.',
    missed: (n: number) => `${n} ${pieces(n)} nicht erkannt. Ihr Ton ist in der Aufnahme.`,
    micStopped: (problem: string) => `Das Mikrofon hört nicht mehr zu: ${problem}`,
    systemStopped: (problem: string) => `Der Ton des Computers wird nicht mehr aufgenommen: ${problem}`,
    savingFailed: (problem: string) => `Die Aufnahme wird nicht auf dem Datenträger gespeichert: ${problem}`,
    you: 'Sie',
    others: 'Andere',

    settingsSection: 'So wird aufgenommen',
    systemSound: 'Ton des Computers',
    systemSoundSub: 'Die Stimmen der anderen in Zoom, Meet, Telegram und anderen Anrufen. Ohne ihn wird nur Ihr Mikrofon aufgenommen.',
    systemSoundMac: 'Ein Mac nimmt seinen eigenen Ton ab macOS 14.6 auf. Auf diesem Mac wird nur das Mikrofon aufgenommen.',
    systemSoundLinux: 'Unter Linux wird der Ton des Computers noch nicht aufgenommen. Es wird nur das Mikrofon aufgenommen.',
    systemSoundNo: 'Dieser Computer kann seinen eigenen Ton nicht aufnehmen. Es wird nur das Mikrofon aufgenommen.',
    systemSoundAsk: 'Beim ersten Mal fragt macOS nach der Erlaubnis, den Ton des Computers aufzunehmen.',
    languageTitle: 'Sprache des Meetings',
    languageSub: 'Die Sprache, die die Leute sprechen. In ihr werden auch die Notizen geschrieben.',
    hearingTitle: 'Was erkennt',
    hearingNote: 'Der Ton geht nur in die Cloud, wenn die Cloud gewählt ist.',
    micTitle: 'Mikrofon',

    notesSection: 'Notizen',
    templateTitle: 'Art der Notizen',
    templateSub: 'Wie Thinking das Meeting gliedert: worüber gesprochen wurde, was beschlossen wurde, wer was macht.',
    templates: {
        standard_meeting: 'Standard-Meeting',
        daily_standup: 'Daily Stand-up',
        project_sync: 'Projekt-Abstimmung',
        retrospective: 'Retrospektive',
        client_call: 'Kundengespräch',
    },
    notesAtEnd: 'Notizen direkt nach dem Meeting',
    notesAtEndSub: 'Sonst entstehen sie über „Notizen erstellen“ beim Meeting.',
    writer: (model: string) => `Thinking schreibt die Notizen: ${model}.`,
    writerAny: 'Thinking schreibt die Notizen.',
    writerCloud: 'Es ist ein Cloud-Modell: Für die Notizen geht das Transkript an es.',
    writerNone: 'Thinking schreibt die Notizen, und es ist noch nicht eingerichtet.',
    openModel: '„Modell“ öffnen',

    listSection: 'Aufgenommene Meetings',
    listEmpty: 'Noch keine Meetings. Starten Sie die Aufnahme, wenn ein Anruf beginnt.',
    untitled: (when: string) => `Meeting ${when}`,
    minutes: (n: number) => `${n} Min`,
    stateCut: 'Abgebrochen',
    stateRecording: 'Wird aufgenommen',
    notesChip: 'Notizen',
    writingChip: 'Notizen werden geschrieben',
    kept: 'Ton, Transkript und Notizen bleiben auf diesem Computer, im Datenordner von DuoWave.',

    back: 'Meetings',
    notFound: 'Dieses Meeting gibt es nicht.',
    cut: 'Die Aufnahme wurde abgebrochen: Die App wurde vor dem Ende geschlossen. Alles bis zum letzten Speicherpunkt ist erhalten.',
    makeNotes: 'Notizen erstellen',
    remakeNotes: 'Neu erstellen',
    writingNotes: 'Notizen werden geschrieben…',
    noNotes: 'Noch keine Notizen.',
    notesFailed: (problem: string) => `Die Notizen sind fehlgeschlagen: ${problem}`,
    copyNotes: 'Kopieren',
    copied: 'Kopiert',
    transcript: 'Transkript',
    transcriptEmpty: 'In dem Meeting gab es keine Wörter.',
    reveal: (mac: boolean) => (mac ? 'Im Finder zeigen' : 'Im Ordner zeigen'),
    remove: 'Meeting löschen',
    removeTitle: 'Meeting löschen?',
    removeText: 'Ton, Transkript und Notizen werden von diesem Computer gelöscht. Sie lassen sich nicht wiederherstellen.',
    removeYes: 'Löschen',
};

export default de;
