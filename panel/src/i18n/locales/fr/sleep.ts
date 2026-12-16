// French: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'conversation', other: 'conversations' })}`;

const fr: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Sommeil manuel · ${day}, ${time}`,
    nightAt: (day: string) => `Nuit du ${day}`,
    running: 'En cours…',
    rolledBack: 'Annulé. Tout ce qu’elle a fait est revenu.',
    didNothing: 'N’a rien fait.',
    stateDone: 'terminé',
    stateNothing: 'sans travail',
    stateWaiting: 'en attente',
    stateFailed: 'échec',
    orderMerge: (said: string) => `Doublon fusionné : ${said}`,
    orderClose: (said: string) => `Ce n’est plus le cas : ${said}`,
    orderPast: (said: string) => `Déplacé dans l’historique : ${said}`,
    orderDate: (said: string) => `Une date à la place de « demain » : ${said}`,
    orderAlias: (summary: string) => `Autre nom : ${summary}`,
    orderImportance: (said: string) => `Importance recalculée : ${said}`,
    orderRewrite: (said: string) => `Réécrit : ${said}`,
    quote: (text: string) => `« ${text} »`,
    diary: (name: string, day: string) => `Journal : ${name} · ${day}`,
    homeSummary: (day: string) => `Résumé du jour pour la maison · ${day}`,

    offTitle: 'La réflexion est désactivée',
    offAbout:
        'Activez-la, et la nuit la mémoire repense aux discussions du jour : fusionne les doublons, clôt ce qui est dépassé et écrit un résumé du jour. Le matin, un rapport est ici, et tout changement peut être annulé.',
    turnOn: 'Activer',
    nights: 'Nuits',
    sleeping: 'Sommeil en cours…',
    runNow: 'Lancer le sommeil maintenant',
    sleepAt: (time: string, owner: string) => `Le sommeil commence à ${time} sur l’horloge de ${owner}, si une partie activée a du travail.`,
    sleepingNow: 'Sommeil en cours.',
    pendingList: (n: number) => `En attente de réflexion : ${conversations(n)}.`,
    pickModel: 'Choisir le modèle de mémoire',
    reading: 'Lecture…',
    noNights: 'Pas encore de nuit. Une nuit sans discussion passe sans travail.',
    unfinished: 'inachevée',

    nightTitle: 'Nuit',
    rollbackTitle: 'Annuler la nuit ?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Tout ce qui a été fait cette nuit reviendra comme avant, et ce que la nuit a lu, la nuit suivante le relira.'
            : parts.length === 1
              ? `Tout ce que la partie de sommeil « ${parts[0]} » a fait cette nuit reviendra comme avant, et ce qu’elle a lu, la nuit suivante le relira.`
              : `Tout ce que les parties de sommeil ${formatList(parts.map((part) => `« ${part} »`))} ont fait cette nuit reviendra comme avant, et ce qu’elles ont lu, la nuit suivante le relira.`,
    rollbackOk: 'Annuler',
    undone: 'annulé',
    undo: 'Annuler',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `depuis ${from}`,
    headManual: (day: string) => `Sommeil manuel, ${day}`,
    headNight: (day: string) => `Nuit du ${day}`,
    runningSpan: (span: string) => `En cours ${span}`,
    attempts: (n: number) => `tentatives : ${n}`,
    thought: (n: number) => `repensé : ${conversations(n)}`,
    rollBackNight: 'Annuler la nuit',
    rolledBackAt: (time: string) =>
        `La nuit a été annulée à ${time}. Tout ce qu’elle a fait est revenu, et ce qu’elle a lu, la nuit suivante le relira.`,
    parts: 'Parties du sommeil',
    partsRunning: 'Les parties du sommeil travaillent encore…',
    partsSilent: 'Les parties du sommeil n’ont rien dit.',
    orderGroup: (n: number) => `Ordre · ${n}`,
    lessonsGroup: (n: number) => `Leçons des travaux · ${n}`,
    lessonsAbout: 'Une leçon n’est utilisée dans les travaux du dossier qu’une fois acceptée. Une leçon rejetée n’est plus jamais proposée.',
    lessonAccept: 'Accepter',
    lessonReject: 'Rejeter',
    lessonWaits: 'en attente de décision',
    lessonAccepted: 'acceptée',
    lessonRejected: 'rejetée',
    lessonClosed: 'ce n’est plus le cas',
    lessonNoFolder: 'le dossier n’existe plus',
    notesGroup: (n: number) => `Résumés du jour · ${n}`,
    summaryOrDiary: 'Un résumé ou un journal',
    nextStep: 'Les conclusions, les leçons des personnages et les plans de demain arrivent à l’étape suivante de la réflexion.',

    cloudTitle: 'Réfléchir dans le cloud ?',
    cloudText: (title: string) => `Les discussions que repense la mémoire iront vers ${title}. Un modèle à la maison s’en passe.`,
    cloudOk: 'Autoriser',
    brainName: 'le modèle des réponses',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, réfléchit en ce moment ${where}`,
    whereCloud: 'dans le cloud. Ce qui est repensé y va.',
    whereHome: 'à la maison. Rien ne sort.',
    noHomeModel: 'Il n’y a pas de modèle à la maison, la mémoire attend. Choisissez-en un dans le cloud ou ajoutez-en un à la maison.',
    noBrainModel: 'Aucun modèle n’est choisi sur la page « Modèle », la mémoire attend.',
    modelGone: 'Ce modèle n’est plus sur la page « Modèle », la mémoire attend. Choisissez-en un autre.',
    modelTitle: 'Modèle de mémoire',
    modelAbout:
        'Il réfléchit pour la mémoire : la réflexion la nuit, puis le passage en revue des discussions. Il se choisit à part du modèle des réponses, à la maison ou dans le cloud.',
    addHomeModel: 'Un modèle à la maison s’ajoute sur la page « Modèle » : Ollama ou LM Studio sur cet ordinateur.',
    optionHome: 'Personnel, à la maison',
    optionHomeIs: (title: string, model: string) => `Personnel, à la maison : ${title}, ${model}`,
    optionBrain: 'Comme celui des réponses',
    optionBrainIs: (title: string, model: string) => `Comme celui des réponses : ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'À la maison',
    groupCloud: 'Dans le cloud',
    notInBrain: (model: string) => `${model} : absent de la page « Modèle »`,

    settingsTitle: 'Sommeil et réflexion',
    waitingHere: 'Il attend le modèle de mémoire. Il se choisit plus haut, dans « Comment il mémorise ».',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Le modèle de mémoire ${title}, ${model}, réfléchit ${cloud ? 'dans le cloud' : 'à la maison'}.`,
    sleepLabel: 'Sommeil',
    sleepAbout: (owner: string, zone: string | null) =>
        `La nuit, à l’heure calme sur l’horloge de ${owner}${zone ? ` (${zone})` : ''}, si une partie activée a du travail.`,
    sleepTimeLabel: 'Heure du sommeil',
    runNowTitle: 'Sommeil maintenant',
    runNowAbout: 'Lancer le sommeil sans attendre la nuit.',
    runShort: 'Lancer',
    reflection: 'Réflexion',
    reflectionDefault: 'Désactivée par défaut.',
    reflectionAbout:
        'La nuit, elle repense aux discussions du jour. Le matin, le rapport est dans « Pendant la nuit », tout changement peut être annulé, et toute la nuit aussi.',
    partOrder: 'Ordre',
    partOrderAbout:
        'Fusionne les doublons, clôt ce qui est dépassé, relie les autres noms, transforme « demain » en dates, déplace le passé dans l’historique et recalcule l’importance.',
    partDay: 'Résumé du jour',
    partDayAbout: 'Écrit un court résumé pour la maison et une entrée dans le journal du personnage qui a parlé, dans sa voix.',
    workLessons: 'Leçons des travaux',
    workLessonsDefault: 'Désactivées par défaut.',
    workLessonsAbout:
        'La nuit, elle lit ce qui s’est passé dans les dossiers de travail pendant la journée et propose des leçons : comment on lance ici les tests, où est le piège, ce qu’une personne a corrigé. Le matin, on les accepte ou on les rejette dans « Pendant la nuit ».',
    senseLessons: 'Sense apprend',
    senseLessonsDefault: 'Désactivé par défaut.',
    senseLessonsAbout:
        'La nuit, elle cherche dans le journal des événements où vous avez corrigé Sense et la fenêtre de discussion, et propose des exemples et des ajustements de seuils. On les accepte dans Paramètres → Sense.',
    senseGroup: (n: number) => `Sense apprend · ${n}`,
    senseAbout: 'Ce qui est trouvé ne sert qu’une fois accepté dans Paramètres → Sense (ou avec « Appliquer seul » activé là-bas).',
    senseStates: {
        proposed: 'en attente de décision',
        applied: 'en usage',
        rejected: 'rejeté',
        removed: 'retiré',
        reset: 'remis comme avant',
        rolled_back: 'annulé',
        gone: 'plus conservé',
    },
    senseWindow: 'fenêtre',
    nextStepShort: 'Les conclusions, les leçons des personnages et les plans de demain arrivent à l’étape suivante.',
};

export default fr;
