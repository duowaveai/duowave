// German: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const de: PartialTranslation<typeof ru> = {
    title: 'KI fragen',
    aboutStation: 'Dasselbe Modell und dieselben Werkzeuge wie beim Lautsprecher, nur ohne ihn.',
    aboutComputer: 'Dasselbe Gespräch wie per Sprache, nur als Text und mit allen verbundenen Servern.',
    metaModel: 'Modell',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP-Werkzeuge: ${tools}`,
    unreachable: 'DuoWave antwortet nicht. Versuchen Sie es noch einmal.',
    questionLabel: 'Frage',
    placeholder: 'Zum Beispiel: Was haben wir heute in Todoist?',
    ask: 'Fragen',
    restart: 'Von vorne',
    introStation:
        'Fragen Sie, was Sie den Lautsprecher fragen würden: Das Modell antwortet in Worten und ruft bei Bedarf Werkzeuge der verbundenen Server auf. Befehle an den Lautsprecher selbst werden hier nicht ausgeführt.',
    introComputer:
        'Fragen Sie, was Sie per Sprache fragen würden: Das Modell antwortet in Worten und ruft bei Bedarf Werkzeuge der verbundenen Server auf. Es ist dasselbe Gespräch wie über die Taste „Sagen“.',
    firstWord: (seconds: string) => `Erstes Wort nach ${seconds} s`,
    outsideText: 'Text aus dem Internet',
    waitingServer: 'Warte auf den Server',

    sheet: {
        allow: 'Erlauben',
        decline: 'Ablehnen',
        open: 'Öffnen',
        keep: 'In Dokumente sichern',
        details: 'Details',
        fewer: 'Details ausblenden',
        always: 'Immer erlaubt',
        alwaysNote: 'Ein solcher Schritt fragt nicht noch einmal.',
        savedHere: 'Auf diesem Computer gespeichert',
        savedHere__mac: 'Auf diesem Mac gespeichert',
        allowed: 'Erlaubt',
        declined: 'Abgelehnt',
        failed: 'Hat nicht geklappt',
        noAnswer: 'Keine Antwort gekommen',
        later: 'Nicht jetzt',
        putOff: 'Aufgeschoben',
        unfold: (head: string) => `Ausklappen: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Erlauben können Sie das zu Hause, im DuoWave-Fenster.',
        tapOnly: 'Nur durch Tippen',
        working: 'Sende die Antwort…',
    },
};

export default de;
