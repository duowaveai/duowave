// Texts: the apps in the menu (docs/plans/app-places.md): rows in the list at the left, cells at the bottom, what is under
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { Translation } from '../../types';
import type ru from '../ru/appPlaces';

const en: Translation<typeof ru> = {
    more: 'More',
    moreCount: (n: number) => `${n} more`,
    moreApps: 'More apps',
    fold: 'Show fewer',
    pageComes: 'The app is loading',
    pageAway: 'The hub does not answer. The page opens when it is back.',
    title: 'Apps in the menu',
    setup: 'What to show on the left and at the bottom',
    tune: 'Customize',
    side: 'On the left',
    dock: 'At the bottom',
    inSide: (app: string) => `${app}, on the left`,
    inDock: (app: string) => `${app}, at the bottom`,
    drag: 'Drag to reorder',
    move: (app: string) => `${app}: move with the up and down arrows`,
    moved: (app: string, at: number, of: number) => `${app}: position ${at} of ${of}`,
    under: 'under “More”',
    sideNote: 'With more than six apps, the first five are in sight and the rest unfold.',
    dockNote: (n: number) => `${n} apps fit at the bottom of this screen. If you choose more, the last button becomes “More”.`,
    dockEverywhere: 'Four apps fit on a computer and two on a phone. The rest go under “More”.',
    appsCome: 'The apps are loading',
    away: 'The hub does not answer. You can set up the menu when it is back.',
    none: 'Apps that have a page of their own appear here.',
    newApps: 'New apps',
    after: 'After an install, put the app',
    afterAbout: 'Only apps that have a page of their own',
    afterAsks: 'Where the app asks',
    afterSide: 'On the left',
    afterNone: 'Nowhere',
    where: 'Where to show it',
    whereSide: 'In the list on the left',
    whereDock: 'At the bottom',
    whole: 'All apps in the menu',
    news: (n: number) => `${n} new`,
    hasNews: 'Something new',
    showNews: 'Show the number',
    showNewsAbout: 'How many new things are in the app',
    newsOf: (app: string) => `${app}, the number of new things`,
};

export default en;
