// French: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const fr: PartialTranslation<typeof ru> = {
    pageVoice: 'Voix',
    pageVoiceSub: 'Qui parle, le modèle, votre voix',
    pageHearing: 'Ouïe',
    pageHearingSub: 'Qui écoute, le modèle, le mot',

    waitTitle: 'Une voix attend',
    waitPill: (name: string) => `${name} attend votre décision`,
    waitPillFailed: (name: string) => `${name} : la voix n’a pas démarré`,
    waitPillModel: (name: string, model: string) => `${name} : installation de ${model}`,
    waitPillAnyModel: (name: string) => `${name} : installation du modèle de voix`,
    waitPillBackup: (name: string) => `${name} : installation d’une voix de secours`,
    backupCant: (name: string) => `La voix de ${name} ne fonctionnera pas sur cet ordinateur.`,
    backupCant__mac: (name: string) => `La voix de ${name} ne fonctionnera pas sur ce Mac.`,
    backupInstall: (name: string, voice: string) => `Installation de la voix de secours ${voice}. Ici, ${name} parlera avec elle.`,
    backupChip: (name: string) => `${name} · voix de secours`,
    waitPillFile: (name: string) => `${name} : téléchargement de la voix`,
    waitPillImprint: (name: string) => `${name} : capture de la voix`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Une voix attend votre décision',
    waitOn: (computer: string) => `sur « ${computer} »`,
    waitMeanwhile: 'En attendant votre réponse, la voix précédente parle.',
    waitLater: 'Décider plus tard',
    waitAdminOnly: 'Seul le propriétaire peut répondre.',

    modelTitle: (name: string) => `Modèle de voix de « ${name} »`,
    modelSub: (computer: string) => `Sonne sur « ${computer} »`,
    modelNow: (engine: string, state: string) => `Actuellement ${engine}, ${state}`,
    modelApply: (engine: string) => `Passer à ${engine}`,
    modelApplied: 'Le choix est enregistré : le modèle s’installe sur l’ordinateur et la voix bascule toute seule.',
    modelAway: 'L’ordinateur avec la voix est hors ligne. Vous pourrez choisir le modèle à son retour.',
    modelNone: 'L’ordinateur n’a aucun modèle sur lequel cette voix peut sonner, donc la voix de secours parle.',
    modelNoRoom: (list: string, free: string) => `Ne tiennent pas sur le disque : ${list}. ${free} Go libres.`,
    ownHereOnly: 'Votre propre voix s’enregistre sur l’ordinateur Turbo. Ouvrez-y DuoWave : « Paramètres » → « Deevi ».',

    ownRowSub: 'Une voix à partir de votre enregistrement',
    ownCount: (n: number) => `Voix enregistrées : ${n}`,
    ownCreate: 'Créer votre voix',

    computerVoices: 'Voix de l’ordinateur',
    computerHearing: 'Ouïe de l’ordinateur',

    wordTitle: 'Mot de réveil',
    wordsTitle: 'Mots',
    wordIs: (word: string) => `Répond à « ${word} ».`,
    wordDefault: (word: string) => `Répond à « ${word} », comme d’origine.`,
    wordAbout: 'Un mot personnel vient avec un personnage. Il n’y a pas encore de mots, vous en trouverez dans le catalogue.',
    wordAboutMany: 'Il écoute un seul mot : activez-en un autre, et le précédent se désactive. Un mot désactivé n’occupe pas la mémoire de l’enceinte.',
    wordAliceOnly: (word: string) => `« ${word} » seulement`,
    wordListening: 'À l’écoute',
    wordOff: 'Désactivé',
    wordTurnOn: 'Activer',
    wordTurnOff: 'Désactiver',
    wordFind: 'Trouver un mot',
    wordRemoveAll: 'Retirer tous les mots',
    wordRemoveAllTitle: 'Retirer tous les mots ?',
    wordRemoveAllText: 'Les mots sont effacés de l’enceinte, ce qui libère sa mémoire et son stockage. L’enceinte répondra à son propre mot. Vous pourrez remettre les mots depuis le catalogue.',
    wordOpen: 'Choisir un personnage',

    briefTitle: 'Voix et ouïe',
    briefVoice: 'Voix',
    briefHearing: 'Ouïe',
    briefVoiceAbout: 'Qui parle, le modèle, votre voix',
    briefHearingAbout: 'Le modèle de reconnaissance',

    onbOwnTitle: 'Ou votre propre voix',
    onbOwnAbout: 'L’enceinte peut répondre avec votre voix : lisez une minute de texte à voix haute, et la voix est prête en une minute.',
    onbOwnCreate: 'Créer votre voix',
    onbOwnOn: 'C’est fait : l’enceinte parle avec votre voix.',
    onbOwnStationMissed: (problem: string) => `La voix est prête, mais l’enceinte n’a pas basculé : ${problem}. Basculez-la dans « Paramètres » → « Deevi ».`,
};

export default fr;
