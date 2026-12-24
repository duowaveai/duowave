// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Higit pa',
    moreCount: (n: number) => `${n} pa`,
    moreApps: 'Iba pang App',
    fold: 'Magpakita ng mas kaunti',
    pageComes: 'Naglo-load ang App',
    pageAway: 'Hindi sumasagot ang Hub. Magbubukas ang page pagbalik nito.',
    title: 'Mga App sa menu',
    setup: 'Ano ang ipapakita sa kaliwa at sa ibaba',
    tune: 'I-customize',
    side: 'Sa kaliwa',
    dock: 'Sa ibaba',
    inSide: (app: string) => `${app}, sa kaliwa`,
    inDock: (app: string) => `${app}, sa ibaba`,
    drag: 'I-drag para baguhin ang pagkakasunod',
    move: (app: string) => `${app}: ilipat gamit ang mga arrow na pataas at pababa`,
    moved: (app: string, at: number, of: number) => `${app}: puwesto ${at} sa ${of}`,
    under: 'nasa “Higit pa”',
    sideNote: 'Kapag lampas sa anim ang mga App, kita ang unang lima at nakatago ang iba hanggang buksan.',
    dockNote: (n: number) => `${n} App ang kasya sa ibaba ng screen na ito. Kapag mas marami ang pinili mo, magiging “Higit pa” ang huling button.`,
    dockEverywhere: 'Apat na App ang kasya sa computer at dalawa sa telepono. Mapupunta ang iba sa “Higit pa”.',
    appsCome: 'Naglo-load ang mga App',
    away: 'Hindi sumasagot ang Hub. Maaayos mo ang menu pagbalik nito.',
    none: 'Lalabas dito ang mga App na may sariling page.',
    newApps: 'Mga bagong App',
    after: 'Pagka-install, ilagay ang App',
    afterAbout: 'Mga App lang na may sariling page',
    afterAsks: 'Kung saan hiling ng App',
    afterSide: 'Sa kaliwa',
    afterNone: 'Wala saanman',
    where: 'Saan ipapakita',
    whereSide: 'Sa listahan sa kaliwa',
    whereDock: 'Sa ibaba',
    whole: 'Lahat ng App sa menu',
    news: (n: number) => `${n} bago`,
    hasNews: 'May bago',
    showNews: 'Ipakita ang bilang',
    showNewsAbout: 'Ilan ang bago sa App',
    newsOf: (app: string) => `${app}, bilang ng bago`,
};

export default words;
