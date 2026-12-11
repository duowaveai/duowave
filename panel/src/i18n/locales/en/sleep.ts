// Texts: screens/sleep.tsx («Overnight» and «Sleep and reflection» on the page «Memory»).
import { formatList, plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'conversation', other: 'conversations' })}`;

const en: Translation<typeof ru> = {
    nightManual: (day: string, time: string) => `Manual sleep · ${day}, ${time}`,
    nightAt: (day: string) => `Night of ${day}`,
    running: 'Running…',
    rolledBack: 'Rolled back. Everything it did is returned.',
    didNothing: 'Did nothing.',
    stateDone: 'done',
    stateNothing: 'no work',
    stateWaiting: 'waiting',
    stateFailed: 'failed',
    orderMerge: (said: string) => `Duplicate merged: ${said}`,
    orderClose: (said: string) => `No longer so: ${said}`,
    orderPast: (said: string) => `Moved to history: ${said}`,
    orderDate: (said: string) => `A date instead of “tomorrow”: ${said}`,
    orderAlias: (summary: string) => `Another name: ${summary}`,
    orderImportance: (said: string) => `Importance recounted: ${said}`,
    orderRewrite: (said: string) => `Rewritten: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `Diary: ${name} · ${day}`,
    homeSummary: (day: string) => `Day summary for the home · ${day}`,

    offTitle: 'The reflection is off',
    offAbout:
        'Turn it on, and at night memory thinks the day’s talks over: merges duplicates, closes what is outdated and writes a summary of the day. In the morning a report is here, and any change can be undone.',
    turnOn: 'Turn on',
    nights: 'Nights',
    sleeping: 'Sleeping…',
    runNow: 'Run sleep now',
    sleepAt: (time: string, owner: string) => `Sleep starts at ${time} by the clock of ${owner}, if a part that is on has work.`,
    sleepingNow: 'Sleeping now.',
    pendingList: (n: number) => `Waiting for the reflection: ${conversations(n)}.`,
    pickModel: 'Choose the memory model',
    reading: 'Reading…',
    noNights: 'No nights yet. A night without talks passes without work.',
    unfinished: 'unfinished',

    nightTitle: 'Night',
    rollbackTitle: 'Roll the night back?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Everything done this night returns as it was, and what the night read, the next night reads again.'
            : parts.length === 1
              ? `Everything the sleep part “${parts[0]}” did this night returns as it was, and what it read, the next night reads again.`
              : `Everything the sleep parts ${formatList(parts.map((part) => `“${part}”`))} did this night returns as it was, and what they read, the next night reads again.`,
    rollbackOk: 'Roll back',
    undone: 'undone',
    undo: 'Undo',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `since ${from}`,
    headManual: (day: string) => `Manual sleep, ${day}`,
    headNight: (day: string) => `Night of ${day}`,
    runningSpan: (span: string) => `Running ${span}`,
    attempts: (n: number) => `attempts: ${n}`,
    thought: (n: number) => `thought over: ${conversations(n)}`,
    rollBackNight: 'Roll the night back',
    rolledBackAt: (time: string) =>
        `The night was rolled back at ${time}. Everything it did is returned, and what it read, the next night reads again.`,
    parts: 'Parts of the sleep',
    partsRunning: 'The parts of the sleep are still working…',
    partsSilent: 'The parts of the sleep said nothing.',
    orderGroup: (n: number) => `Order · ${n}`,
    lessonsGroup: (n: number) => `Lessons of works · ${n}`,
    lessonsAbout: 'A lesson is used in the folder’s works only once accepted. A rejected one is never proposed again.',
    lessonAccept: 'Accept',
    lessonReject: 'Reject',
    lessonWaits: 'awaiting a decision',
    lessonAccepted: 'accepted',
    lessonRejected: 'rejected',
    lessonClosed: 'no longer so',
    lessonNoFolder: 'the folder is gone',
    notesGroup: (n: number) => `Day summaries · ${n}`,
    summaryOrDiary: 'A summary or a diary',
    nextStep: 'Conclusions, the characters’ lessons and plans for tomorrow come with the next step of the reflection.',

    cloudTitle: 'Think in the cloud?',
    cloudText: (title: string) => `The talks memory thinks over will go to ${title}. A model at home does without it.`,
    cloudOk: 'Allow',
    brainName: 'the model of the answers',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, thinks now ${where}`,
    whereCloud: 'in the cloud. What it thinks over goes there.',
    whereHome: 'at home. Nothing goes out.',
    noHomeModel: 'There is no model at home, so memory waits. Choose a cloud one in the list or add one at home.',
    noBrainModel: 'No model is chosen on the page “Model”, so memory waits.',
    modelGone: 'This model is no longer on the page “Model”, so memory waits. Choose another one.',
    modelTitle: 'Memory model',
    modelAbout:
        'It thinks for memory: the reflection at night, later going over talks. It is chosen apart from the model of the answers, at home or in the cloud.',
    addHomeModel: 'A model at home is added on the page “Model”: Ollama or LM Studio on this computer.',
    optionHome: 'Own, at home',
    optionHomeIs: (title: string, model: string) => `Own, at home: ${title}, ${model}`,
    optionBrain: 'Same as the answers',
    optionBrainIs: (title: string, model: string) => `Same as the answers: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'At home',
    groupCloud: 'In the cloud',
    notInBrain: (model: string) => `${model}: not on the page “Model”`,

    settingsTitle: 'Sleep and reflection',
    waitingHere: 'It waits for the memory model. It is chosen above, in “How it remembers”.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `The memory model ${title}, ${model}, thinks ${cloud ? 'in the cloud' : 'at home'}.`,
    sleepLabel: 'Sleep',
    sleepAbout: (owner: string, zone: string | null) =>
        `At night, at a quiet hour by the clock of ${owner}${zone ? ` (${zone})` : ''}, if a part that is on has work.`,
    sleepTimeLabel: 'Sleep time',
    runNowTitle: 'Sleep now',
    runNowAbout: 'Run the sleep without waiting for the night.',
    runShort: 'Run',
    reflection: 'Reflection',
    reflectionDefault: 'Off by default.',
    reflectionAbout:
        'At night it thinks the day’s talks over. In the morning the report is in “Overnight”, any change can be undone, and the whole night rolled back.',
    partOrder: 'Order',
    partOrderAbout:
        'Merges duplicates, closes what is outdated, links other names, turns “tomorrow” into dates, moves the past to history and recounts importance.',
    partDay: 'Day summary',
    partDayAbout: 'Writes a short summary for the home and an entry in the diary of the character who spoke, in its voice.',
    workLessons: 'Lessons of works',
    workLessonsDefault: 'Off by default.',
    workLessonsAbout:
        'At night it reads what happened in the work folders during the day and proposes lessons: how the tests run here, where a trap is, what a person corrected. In the morning they are accepted or rejected in “Overnight”.',
    senseLessons: 'Sense learns',
    senseLessonsDefault: 'Off by default.',
    senseLessonsAbout:
        'At night it looks in the event log for where you corrected Sense and the conversation window, and proposes examples and threshold moves. They are accepted in Settings → Sense.',
    senseGroup: (n: number) => `Sense learns · ${n}`,
    senseAbout: 'What it found is used only once accepted in Settings → Sense (or with “Apply by itself” on there).',
    senseStates: {
        proposed: 'awaiting a decision',
        applied: 'in use',
        rejected: 'rejected',
        removed: 'removed',
        reset: 'put back as it was',
        rolled_back: 'rolled back',
        gone: 'no longer kept',
    },
    senseWindow: 'window',
    nextStepShort: 'Conclusions, the characters’ lessons and plans for tomorrow come with the next step.',
};

export default en;
