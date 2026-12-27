// What is being done now, as one line (docs/plans/chat-flow.md, section 1; the phones draw the same by
// docs/plans/phone-tasks/README.md, section 5a): which word of the panel's language says it, and when the line shows
// another time. No DOM and no words here: screens/live-line.tsx draws it, panel-check runs these as they are.

import type { Doing } from '../api';

/** From here on it takes long: the line shows the time, and «Работаю над этим» becomes «Мне нужно время». */
export const LONG_MS = 20_000;
const MINUTE = 60_000;

/** The key of `tr.tasks.doing`, and the name it is said with. */
export type DoingWord =
    | { word: 'fetch' | 'connection'; of: string }
    | { word: 'think' | 'search' | 'page' | 'read' | 'edit' | 'execute' | 'plan' | 'write' | 'other' | 'long'; of?: undefined };

/** The word for what is done; a kind a newer hub knows and we do not is said plainly. */
export function wordOfDoing(doing: Doing | undefined, passed: number): DoingWord {
    switch (doing?.kind) {
        case 'fetch':
            return doing.site ? { word: 'fetch', of: doing.site } : { word: 'page' };
        case 'connection':
            if (doing.name) return { word: 'connection', of: doing.name };
            break;
        case 'think':
        case 'search':
        case 'read':
        case 'edit':
        case 'execute':
        case 'plan':
        case 'write':
            return { word: doing.kind };
    }
    return { word: passed >= LONG_MS ? 'long' : 'other' };
}

/** In how many ms the line has something else to show by its time: at 20 seconds, then each second, then each minute. */
export function nextMove(passed: number): number {
    if (passed < LONG_MS) return LONG_MS - passed;
    const step = passed < MINUTE ? 1000 : MINUTE;
    return step - (passed % step);
}

/** A hub before `doing` tells only the tool's name for people. */
export const doingOfTool = (tool: { name?: string } | undefined): Doing | undefined =>
    tool && (tool.name ? { kind: 'connection', name: tool.name } : { kind: 'other' });
