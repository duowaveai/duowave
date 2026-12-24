// German: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Mehr',
    moreCount: (n: number) => `${n} weitere`,
    moreApps: 'Weitere Apps',
    fold: 'Weniger anzeigen',
    pageComes: 'Die App wird geladen',
    pageAway: 'Der Hub antwortet nicht. Die Seite öffnet sich, sobald er wieder da ist.',
    title: 'Apps im Menü',
    setup: 'Was links und unten zu sehen ist',
    tune: 'Anpassen',
    side: 'Links',
    dock: 'Unten',
    inSide: (app: string) => `${app}, links`,
    inDock: (app: string) => `${app}, unten`,
    drag: 'Zum Umordnen ziehen',
    move: (app: string) => `${app}: mit den Pfeiltasten nach oben und unten verschieben`,
    moved: (app: string, at: number, of: number) => `${app}: Position ${at} von ${of}`,
    under: 'unter „Mehr“',
    sideNote: 'Bei mehr als sechs Apps sind die ersten fünf zu sehen, die übrigen lassen sich aufklappen.',
    dockNote: (n: number) => `Auf diesen Bildschirm passen unten ${n} Apps. Wenn Sie mehr wählen, wird die letzte Taste zu „Mehr“.`,
    dockEverywhere: 'Auf einen Computer passen vier Apps, auf ein Telefon zwei. Die übrigen stehen unter „Mehr“.',
    appsCome: 'Die Apps werden geladen',
    away: 'Der Hub antwortet nicht. Das Menü lässt sich einrichten, sobald er wieder da ist.',
    none: 'Hier erscheinen Apps, die eine eigene Seite haben.',
    newApps: 'Neue Apps',
    after: 'App nach der Installation anzeigen',
    afterAbout: 'Nur Apps mit eigener Seite',
    afterAsks: 'Wo die App es wünscht',
    afterSide: 'Links',
    afterNone: 'Nirgends',
    where: 'Wo die App zu sehen ist',
    whereSide: 'In der Liste links',
    whereDock: 'Unten',
    whole: 'Alle Apps im Menü',
    news: (n: number) => `${n} neu`,
    hasNews: 'Es gibt Neues',
    showNews: 'Zahl anzeigen',
    showNewsAbout: 'Wie viel Neues es in der App gibt',
    newsOf: (app: string) => `${app}, Zahl der Neuigkeiten`,
};

export default words;
