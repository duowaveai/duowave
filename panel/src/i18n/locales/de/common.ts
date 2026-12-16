// German: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const de: PartialTranslation<typeof ru> = {
    save: 'Speichern',
    cancel: 'Abbrechen',
    close: 'Schließen',
    delete: 'Löschen',
    remove: 'Entfernen',
    add: 'Hinzufügen',
    edit: 'Bearbeiten',
    retry: 'Erneut versuchen',
    back: 'Zurück',
    next: 'Weiter',
    done: 'Fertig',
    yes: 'Ja',
    no: 'Nein',
    ok: 'OK',
    on: 'Ein',
    off: 'Aus',
    enable: 'Einschalten',
    disable: 'Ausschalten',
    loading: 'Wird geladen…',
    wait: 'Einen Moment…',
    saved: 'Gespeichert',
    error: 'Fehler',
    errorCode: (status: number) => `Fehler ${status}`,
    gatewayUnavailable: 'Der Hub ist nicht erreichbar — bitte versuchen Sie es erneut.',
    notFromGateway: 'Die Datei stammt nicht vom Hub',
    stationAnswersAgain: 'Der Lautsprecher antwortet wieder — bitte versuchen Sie es erneut.',
    more: 'Mehr',
    show: 'Anzeigen',
    hide: 'Ausblenden',
    open: 'Öffnen',
    copy: 'Kopieren',
    copied: 'Kopiert',
    search: 'Suchen',
    nothingFound: 'Nichts gefunden',
    language: 'Sprache',
    minutes: (n: number) => `${n} ${plural(n, { one: 'Minute', other: 'Minuten' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'Sekunde', other: 'Sekunden' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'Stunde', other: 'Stunden' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'Tag', other: 'Tage' })}`,
};

export default de;
