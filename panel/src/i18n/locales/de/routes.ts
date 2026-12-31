// German: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const de: PartialTranslation<typeof ru> = {
    whoAnswers: 'Wer antwortet',
    pillOwn: 'eigene',
    pillOwnYandex: 'eigene + Lautsprecher',
    pillYandex: 'Lautsprecher',
    pillYandexOwn: 'Lautsprecher + eigene',
    pillOff: 'aus',
    noteOwn: 'nur unser Code antwortet',
    noteOwnYandex: 'zuerst unserer, Unbekanntes übernimmt der Lautsprecher',
    noteYandex: 'komplett an den Lautsprecher übergeben',
    noteOff: 'niemand: die Anfrage landet in „Noch nicht unterstützt“',
    musicOwn: 'nur Ihr Ordner „Musik“ und Apps mit Musik',
    musicOwnYandex: 'zuerst Ihr Ordner „Musik“, was dort fehlt, spielt der Lautsprecher',
    musicFolder: 'Ordner „Musik“',
    musicEmpty: 'Noch leer. Legen Sie Ihre Lieder hierher',
    musicAlso: {
        mac: (name: string) => `Der Ordner „Musik“ auf dem Mac „${name}“ spielt auch`,
        computer: (name: string) => `Der Ordner „Musik“ auf dem Computer „${name}“ spielt auch`,
    },
    waitingGateway: 'Warten auf den Hub…',
    search: 'Suche',
    searchLabel: 'Fähigkeiten durchsuchen',
    changeSuffix: ', ändern',
    served: (mine: number, yandex: number) => `von uns ${mine}, vom Lautsprecher ${yandex}`,
    noRequests: 'noch keine Anfragen',
    noOwnImplementation: 'keine eigene Umsetzung',
    nothingFound: 'Nichts gefunden.',
    relayNote: 'Der Modus ist jetzt „Lautsprecher“: das wirkt in „Lautsprecher + Ihre KI“ und „Ihre KI“. ',
    ownNote: 'Der Modus ist jetzt „Ihre KI“: „Lautsprecher“-Schritte werden übersprungen, in „Lautsprecher + Ihre KI“ funktionieren sie wie bisher. ',
    mayEditNote: 'Tippen Sie auf eine Zeile, um zu wählen, wer antwortet. Die Wahl gilt sofort, ohne Neustart. ',
    adminOnlyNote: 'Nur der Besitzer kann wählen, wer antwortet. ',
    envDefault: 'ROUTES in .env bleibt der Standard für eine neue Datenbank.',
    envChanged: ' Jetzt gelten die Änderungen aus der Steuerzentrale. ',
    envIsDefault: ' Jetzt gilt der Standard. ',
    count: (n: number) => `${n} ${plural(n, { one: 'Fähigkeit', other: 'Fähigkeiten' })}.`,
    sheetLabel: (title: string) => `Wer antwortet: ${title}`,
    close: 'Schließen',
    withoutYandexInOwn: 'In „Ihre KI“ antwortet der Lautsprecher nicht.',
    willBecome: (to: string, from: string) => `Wird „${to}“ statt „${from}“`,
    applying: 'Wird angewendet…',
    apply: 'Anwenden',
    cancel: 'Abbrechen',
    adminOnly: 'Nur der Besitzer kann wählen, wer antwortet.',
};

export default de;
