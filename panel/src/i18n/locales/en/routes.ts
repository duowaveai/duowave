// Texts: screens/routes.tsx.
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/routes';

const en: Translation<typeof ru> = {
    whoAnswers: 'Who answers',
    pillOwn: 'own',
    pillOwnYandex: 'own + speaker',
    pillYandex: 'Speaker',
    pillYandexOwn: 'Speaker + own',
    pillOff: 'off',
    noteOwn: 'only our code answers',
    noteOwnYandex: 'ours first, and the speaker picks up what it does not know',
    noteYandex: 'handed to the speaker entirely',
    noteOff: 'nobody: the request lands in “Not supported yet”',
    musicOwn: 'only your Music folder and the apps that play music',
    musicOwnYandex: 'your Music folder first, and the speaker plays what is not in it',
    musicFolder: 'Music folder',
    musicEmpty: 'Empty so far. Put your songs here',
    musicAlso: {
        mac: (name: string) => `The Music folder on the Mac “${name}” plays too`,
        computer: (name: string) => `The Music folder on the computer “${name}” plays too`,
    },
    waitingGateway: 'Waiting for the hub…',
    search: 'Search',
    searchLabel: 'Search capabilities',
    changeSuffix: ', change',
    served: (mine: number, yandex: number) => `by us ${mine}, by the speaker ${yandex}`,
    noRequests: 'no requests yet',
    noOwnImplementation: 'no own implementation',
    nothingFound: 'Nothing found.',
    relayNote: 'The mode is “Speaker” now: this takes effect in “Speaker + your AI” and “Your AI”. ',
    ownNote: 'The mode is “Your AI” now: “Speaker” steps are skipped, and in “Speaker + your AI” they work as they are. ',
    mayEditNote: 'Tap a row to choose who answers. The choice works at once, with no restart. ',
    adminOnlyNote: 'Only the owner can choose who answers. ',
    envDefault: 'ROUTES in .env stays the default for a new database.',
    envChanged: ' Changes from the panel are in effect now. ',
    envIsDefault: ' The default is in effect now. ',
    count: (n: number) => `${n} ${plural(n, { one: 'capability', other: 'capabilities' })}.`,
    sheetLabel: (title: string) => `Who answers: ${title}`,
    close: 'Close',
    withoutYandexInOwn: 'The speaker does not answer in “Your AI”.',
    willBecome: (to: string, from: string) => `Will become “${to}” instead of “${from}”`,
    applying: 'Applying…',
    apply: 'Apply',
    cancel: 'Cancel',
    adminOnly: 'Only the owner can choose who answers.',
};

export default en;
