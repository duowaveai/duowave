// German: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const de: PartialTranslation<typeof ru> = {
    title: 'Jetzt',
    view: 'So zeigen wir es',
    desk: 'Startbildschirm',
    list: 'Liste',
    loading: 'Lese, was gerade läuft…',
    unavailable: 'Der Feed „Jetzt“ konnte nicht geladen werden.',
    nothing: 'Nichts läuft und nichts wartet auf Sie.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'Aufgabe wartet' : 'Aufgaben warten'} auf Sie, ${going} laufen.`
            : going > 0
              ? `${going} ${going === 1 ? 'Aufgabe läuft' : 'Aufgaben laufen'}.`
              : 'Gerade läuft nichts.',
    all: 'Die ganze Liste',
    hintsLead: 'Sagen Sie zum Beispiel:',
    toolsHint: 'Verbinden Sie Ihre KI-Tools, dann erscheinen ihre Aufgaben hier. Das geht unter „Apps“ auf dem Tab „Verbindungen“.',
    toolsOpen: 'Verbinden',
};

export default de;
