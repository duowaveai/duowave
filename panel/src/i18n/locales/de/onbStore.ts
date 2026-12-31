// German: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const words: PartialTranslation<typeof ru> = {
    title1: 'Alles, was Sie',
    title2: 'zu DuoWave hinzufügen können',
    about: 'Der Store in DuoWave: Charaktere, Stimmen, Persönlichkeiten und Apps. Alles wird mit einem Tipp installiert und entfernt.',
    checkSigned: 'Im Katalog steht nur Geprüftes. Bei jeder App steht, worauf sie zugreifen kann und wo sie läuft.',
    checkUpdates: 'Updates kommen von selbst; ihre Zahl sehen Sie auf „Apps“.',
    checkSources: 'Eigene Quellen: Feeds anderer Autoren fügen Sie per Link hinzu.',
    ownLine: 'Nicht im Katalog? Sagen Sie, was Sie brauchen, und DuoWave macht die App selbst, wie das Schlangenspiel im letzten Schritt.',
    open: 'Katalog öffnen',
    tabsLabel: 'Was anzeigen',
    tabs: {
        apps: 'Apps',
        chars: 'Charaktere',
        voices: 'Stimmen',
        manners: 'Persönlichkeiten',
    },
    abouts: {
        apps: 'Apps sind Widgets auf dem Startbildschirm, Sprach-Fähigkeiten und Fenster. Bei jeder steht, wo sie läuft: auf dem Lautsprecher, am Computer oder online.',
        chars: 'Ein Charakter ist eine Persönlichkeit und eine Stimme zusammen. Beim Wechsel antwortet sofort der andere; das Gedächtnis bleibt gemeinsam.',
        voices: 'Stimmen lassen sich einzeln installieren und jedem Charakter geben. Zum Anhören tippen.',
        manners: 'Eine Persönlichkeit bestimmt, wie ein Charakter spricht: Art, Länge der Antworten und was er sich merkt. Beispiele zur Orientierung.',
    },
    install: 'Installieren',
    installing: 'Wird installiert…',
    installed: 'Installiert ✓',
    update: 'Aktualisieren',
    switchOn: 'Einschalten',
    make: 'Erstellen',
    chipRecommended: 'empfohlen',
    wordLine: (word: string) => `Wort: „${word}“`,
    chipSoon: 'bald',
    chipHave: 'verfügbar',
    chipExample: 'Beispiel',
    chipUpdate: 'Update',
    chipBoth: 'auf Lautsprecher und Computer',
    reading: 'Katalog wird gelesen…',
    noApps: 'Im Katalog gibt es noch keine Apps für dieses Zuhause — Sie können Ihre eigene erstellen: „Eigene erstellen“.',
    noChars: 'Im Katalog gibt es noch keine Charaktere — fügen Sie sie per Einladung hinzu oder erstellen Sie einen eigenen unter „Charakter“.',
    more: (count: number) => `Noch ${count} im Katalog.`,
    examples: {
        own: { t: 'Eigene erstellen', s: 'Beschreiben Sie, was Sie brauchen: ein Widget, eine Fähigkeit oder ein Fenster. Die Werkstatt erstellt und zeigt es.' },
        vEn: { t: 'Englische Stimmen', s: 'Stimmen für Englisch: Der Charakter antwortet in der Sprache, in der Sie gefragt haben.' },
        vOwn: { t: 'Eigene Stimme', s: 'Eine Stimme aus einer Aufnahme, erstellt im Stimmlabor auf diesem Computer.',
        s__mac: 'Eine Stimme aus einer Aufnahme, erstellt im Stimmlabor auf diesem Mac.' },
        mShort: { t: 'Kurz und knapp', s: 'Ein, zwei Sätze, ohne Vorrede. „Wie lange bis zur Arbeit?“ – „22 Minuten.“' },
        mNanny: { t: 'Kindermädchen', s: 'Sanft, einfach und fürsorglich, für Kinder: Märchen, „warum ist der Himmel blau“.' },
        mTeacher: { t: 'Englischlehrer', s: 'Antwortet und korrigiert nebenbei: „it is I went, not I goed“.' },
        mCook: { t: 'Koch', s: 'Rezepte aus dem, was im Zuhause ist, und merkt sich, wer was nicht isst.' },
        mCoach: { t: 'Trainer', s: 'Treibt Sie an, zählt Sätze und Pausen, lobt, wenn es verdient ist.' },
        mOwn: { t: 'Eigene Persönlichkeit', s: 'Beschreiben Sie in Worten, wie der Charakter sein soll, mit jeder Stimme.' },
    },
};

export default words;
