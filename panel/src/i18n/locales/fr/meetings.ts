// French: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'morceau', other: 'morceaux' });

const fr: PartialTranslation<typeof ru> = {
    reading: 'Lecture des réunions',
    notHere: 'Les réunions sont enregistrées dans l’application DuoWave sur cet ordinateur.',

    recordSection: 'Enregistrement',
    start: 'Démarrer l’enregistrement',
    startSub: 'Votre micro et le son de l’ordinateur, c’est-à-dire les autres participants à l’appel, sont enregistrés. La transcription arrive au fil de l’eau.',
    startSubMic: 'Votre micro est enregistré. La transcription arrive au fil de l’eau.',
    stop: 'Arrêter',
    recording: 'Enregistrement',
    microphone: (name: string) => `Micro : ${name}`,
    fellBack: 'Le micro choisi est absent, le micro automatique écoute.',
    withSystem: 'Le son de l’ordinateur est aussi enregistré.',
    withoutSystem: 'Le son de l’ordinateur n’est pas enregistré, seulement le micro.',
    finishing: (left: number) => (left > 0 ? `Fin de la transcription : encore ${left} ${pieces(left)}.` : 'Enregistrement de la réunion.'),
    waitingWords: 'Les mots apparaissent ici dès qu’ils sont reconnus.',
    missed: (n: number) => `${n} ${pieces(n)} non reconnus. Leur son est dans l’enregistrement.`,
    micStopped: (problem: string) => `Le micro n’écoute plus : ${problem}`,
    systemStopped: (problem: string) => `Le son de l’ordinateur n’est plus enregistré : ${problem}`,
    savingFailed: (problem: string) => `L’enregistrement n’est pas sauvegardé sur le disque : ${problem}`,
    you: 'Vous',
    others: 'Autres',

    settingsSection: 'Comment enregistrer',
    systemSound: 'Son de l’ordinateur',
    systemSoundSub: 'Les voix des autres dans Zoom, Meet, Telegram et les autres appels. Sans lui, seul votre micro est enregistré.',
    systemSoundMac: 'Un Mac enregistre son propre son à partir de macOS 14.6. Sur ce Mac, seul le micro est enregistré.',
    systemSoundLinux: 'Sur Linux, le son de l’ordinateur n’est pas encore enregistré. Seul le micro est enregistré.',
    systemSoundNo: 'Cet ordinateur ne peut pas enregistrer son propre son. Seul le micro est enregistré.',
    systemSoundAsk: 'La première fois, macOS demande la permission d’enregistrer le son de l’ordinateur.',
    languageTitle: 'Langue de la réunion',
    languageSub: 'La langue dans laquelle on parle. Les notes sont écrites dans cette langue aussi.',
    hearingTitle: 'Ce qui reconnaît',
    hearingNote: 'Le son va dans le cloud seulement si le cloud est choisi.',
    micTitle: 'Micro',

    notesSection: 'Notes',
    templateTitle: 'Type de notes',
    templateSub: 'Comment Pensée organise la réunion : ce dont on a parlé, ce qui a été décidé, qui fait quoi.',
    templates: {
        standard_meeting: 'Réunion standard',
        daily_standup: 'Point quotidien',
        project_sync: 'Synchro projet',
        retrospective: 'Rétrospective',
        client_call: 'Appel client',
    },
    notesAtEnd: 'Notes juste après la réunion',
    notesAtEndSub: 'Sinon, elles se font avec « Rédiger les notes » sur la réunion.',
    writer: (model: string) => `Pensée rédige les notes : ${model}.`,
    writerAny: 'Pensée rédige les notes.',
    writerCloud: 'C’est un modèle cloud : la transcription lui est envoyée pour les notes.',
    writerNone: 'Pensée rédige les notes, mais elle n’est pas encore configurée.',
    openModel: 'Ouvrir « Modèle »',

    listSection: 'Réunions enregistrées',
    listEmpty: 'Pas encore de réunions. Démarrez l’enregistrement quand un appel commence.',
    untitled: (when: string) => `Réunion ${when}`,
    minutes: (n: number) => `${n} min`,
    stateCut: 'Interrompue',
    stateRecording: 'En cours',
    notesChip: 'Notes',
    writingChip: 'Rédaction des notes',
    kept: 'Le son, la transcription et les notes sont conservés sur cet ordinateur, dans le dossier de données de DuoWave.',

    back: 'Réunions',
    notFound: 'Cette réunion n’existe pas.',
    cut: 'L’enregistrement a été interrompu : l’application s’est fermée avant la fin. Tout est conservé jusqu’au dernier point de sauvegarde.',
    makeNotes: 'Rédiger les notes',
    remakeNotes: 'Recommencer',
    writingNotes: 'Rédaction des notes…',
    noNotes: 'Pas encore de notes.',
    notesFailed: (problem: string) => `Les notes ont échoué : ${problem}`,
    copyNotes: 'Copier',
    copied: 'Copié',
    transcript: 'Transcription',
    transcriptEmpty: 'Il n’y a eu aucun mot dans la réunion.',
    reveal: (mac: boolean) => (mac ? 'Afficher dans le Finder' : 'Afficher dans le dossier'),
    remove: 'Supprimer la réunion',
    removeTitle: 'Supprimer la réunion ?',
    removeText: 'Le son, la transcription et les notes sont supprimés de cet ordinateur. Ils ne pourront pas être récupérés.',
    removeYes: 'Supprimer',
};

export default fr;
