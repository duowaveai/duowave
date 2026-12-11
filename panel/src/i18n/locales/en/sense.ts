// Texts: screens/set/sense.tsx, Settings → Sense (docs/plans/agent-first-decisions.md, stage 7).
import type { Translation } from '../../types';
import type ru from '../ru/sense';

const en: Translation<typeof ru> = {
    reading: 'Reading…',
    // «How it learns»
    learnTitle: 'How it learns',
    learn: 'Learn at night',
    learnAbout:
        'At night the sleep looks in the event log for where you corrected Sense or the conversation window, and finds examples and threshold moves — by plain rules, with no model. A night can be started now in Memory → Sleep.',
    learnOff: 'Off: Sense decides as the code says.',
    apply: 'Apply by itself',
    applyAbout: 'What a night finds is used at once, and can be removed here. Off — each waits for “Accept”.',
    onlySee: 'Only someone who may change the settings can change this.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Awaiting a decision · ${n}`,
    waitingAbout: 'Until it is accepted, Sense does not use it.',
    accept: 'Accept',
    reject: 'Reject',
    acceptAll: 'Accept all',
    rejectAll: 'Reject all',
    // «In use»
    inUseTitle: 'In use',
    noneInUse: 'Nothing yet: Sense decides as the code says.',
    remove: 'Remove',
    reset: 'Put back as it was',
    resetTitle: 'Put back as it was?',
    resetText:
        'All examples and threshold moves in use now go, and Sense decides as the code says again. What awaits a decision stays.',
    resetOk: 'Put back',
    // An example
    forSense: 'Sense',
    forWindow: 'Conversation window',
    rights: {
        self: 'answer itself',
        new: 'a new task for the agent',
        work: 'to the work it is about',
        take: 'said to the home: take it',
    },
    whys: {
        undone: 'the task was stopped at once',
        moved: 'the words were moved to another work',
        gave_away: 'the face gave the task away itself',
        asked_agent: 'the agent was asked for',
        again: 'said again with the wake word',
    },
    // Thresholds
    thresholdsTitle: 'Thresholds',
    thresholdsAbout:
        'A night moves a threshold by 0.05 at most, and only after 20 decisions since its last move: wrong picks above it raise it, corrected “itself” answers just under it lower it.',
    keys: {
        agent: 'Give to the agent',
        small: (lang: string) => `Small model · ${lang}`,
        seat: (lang: string) => `Sense seat · ${lang}`,
    },
    keyAbout: {
        agent: 'How sure Sense must be to give a task to the agent by itself.',
        small: 'How sure the small model must be for its answer to stand.',
        seat: 'How sure the Sense seat’s model must be for its answer to stand.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · in the code ${code}` : `${now}, as in the code`),
    bounds: (min: string, max: string) => `from ${min} to ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `wrong above the threshold: ${wrong}, corrected under it: ${missed}, decisions: ${decisions}`,
    removeMove: (then: string) => `Remove — back to ${then}`,
    // «Last 7 days»
    weekTitle: 'Last 7 days',
    weekAbout: 'From the event log.',
    picks: 'Where the words went',
    by: {
        sense: 'Sense',
        face: 'The face',
        reader: 'Phrase reading',
        rules: 'Rules',
    },
    decisions: 'Sense decisions',
    corrections: 'Corrections',
    moved: 'Words moved',
    receipts: 'Said “done” with nothing to back it',
    offers: 'Offered to give to the agent',
    offersLine: (yes: number, no: number, late: number) => `yes ${yes} · no ${no} · late ${late}`,
    window: 'Conversation window',
    windowLine: (taken: number, dropped: number, missed: number) => `took ${taken} · did not take ${dropped} · wrongly ${missed}`,
};

export default en;
