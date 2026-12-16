// German: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'Gespräch', other: 'Gespräche' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Schlaf von Hand · ${day}, ${time}`,
    nightAt: (day: string) => `Nacht auf ${day}`,
    running: 'Läuft…',
    rolledBack: 'Zurückgerollt. Alles, was sie tat, ist zurück.',
    didNothing: 'Hat nichts getan.',
    stateDone: 'fertig',
    stateNothing: 'ohne Aufgabe',
    stateWaiting: 'wartet',
    stateFailed: 'Fehler',
    orderMerge: (said: string) => `Doppeltes zusammengeführt: ${said}`,
    orderClose: (said: string) => `Nicht mehr so: ${said}`,
    orderPast: (said: string) => `In den Verlauf verschoben: ${said}`,
    orderDate: (said: string) => `Ein Datum statt „morgen“: ${said}`,
    orderAlias: (summary: string) => `Anderer Name: ${summary}`,
    orderImportance: (said: string) => `Wichtigkeit neu berechnet: ${said}`,
    orderRewrite: (said: string) => `Umgeschrieben: ${said}`,
    quote: (text: string) => `„${text}“`,
    diary: (name: string, day: string) => `Tagebuch: ${name} · ${day}`,
    homeSummary: (day: string) => `Tageszusammenfassung für das Zuhause · ${day}`,

    offTitle: 'Die Reflexion ist aus',
    offAbout:
        'Schalten Sie sie ein, dann denkt das Gedächtnis nachts über die Gespräche des Tages nach: führt Doppeltes zusammen, schließt Veraltetes und schreibt eine Zusammenfassung des Tages. Am Morgen liegt hier ein Bericht, und jede Änderung lässt sich rückgängig machen.',
    turnOn: 'Einschalten',
    nights: 'Nächte',
    sleeping: 'Schläft…',
    runNow: 'Schlaf jetzt starten',
    sleepAt: (time: string, owner: string) => `Der Schlaf beginnt um ${time} nach der Uhr von ${owner}, wenn ein eingeschalteter Teil Arbeit hat.`,
    sleepingNow: 'Schläft gerade.',
    pendingList: (n: number) => `Warten auf die Reflexion: ${conversations(n)}.`,
    pickModel: 'Gedächtnismodell wählen',
    reading: 'Lese…',
    noNights: 'Noch keine Nächte. Eine Nacht ohne Gespräche vergeht ohne Arbeit.',
    unfinished: 'nicht abgeschlossen',

    nightTitle: 'Nacht',
    rollbackTitle: 'Die Nacht zurückrollen?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Alles, was in dieser Nacht getan wurde, wird zurückgesetzt, und was die Nacht gelesen hat, liest die nächste Nacht erneut.'
            : parts.length === 1
              ? `Alles, was der Schlafteil „${parts[0]}“ in dieser Nacht tat, wird zurückgesetzt, und was er las, liest die nächste Nacht erneut.`
              : `Alles, was die Schlafteile ${formatList(parts.map((part) => `„${part}“`))} in dieser Nacht taten, wird zurückgesetzt, und was sie lasen, liest die nächste Nacht erneut.`,
    rollbackOk: 'Zurückrollen',
    undone: 'rückgängig',
    undo: 'Rückgängig',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `seit ${from}`,
    headManual: (day: string) => `Schlaf von Hand, ${day}`,
    headNight: (day: string) => `Nacht auf ${day}`,
    runningSpan: (span: string) => `Läuft ${span}`,
    attempts: (n: number) => `Versuche: ${n}`,
    thought: (n: number) => `durchdacht: ${conversations(n)}`,
    rollBackNight: 'Die Nacht zurückrollen',
    rolledBackAt: (time: string) =>
        `Die Nacht wurde um ${time} zurückgerollt. Alles, was sie tat, ist zurück, und was sie las, liest die nächste Nacht erneut.`,
    parts: 'Schlafteile',
    partsRunning: 'Die Schlafteile arbeiten noch…',
    partsSilent: 'Die Schlafteile sagten nichts.',
    orderGroup: (n: number) => `Ordnung · ${n}`,
    lessonsGroup: (n: number) => `Lektionen der Aufgaben · ${n}`,
    lessonsAbout: 'Eine Lektion wird in den Aufgaben des Ordners erst genutzt, wenn sie angenommen wurde. Eine abgelehnte wird nie wieder vorgeschlagen.',
    lessonAccept: 'Annehmen',
    lessonReject: 'Ablehnen',
    lessonWaits: 'wartet auf eine Entscheidung',
    lessonAccepted: 'angenommen',
    lessonRejected: 'abgelehnt',
    lessonClosed: 'nicht mehr so',
    lessonNoFolder: 'der Ordner ist weg',
    notesGroup: (n: number) => `Tageszusammenfassungen · ${n}`,
    summaryOrDiary: 'Eine Zusammenfassung oder ein Tagebuch',
    nextStep: 'Schlüsse, Lektionen der Figuren und Pläne für morgen kommen mit dem nächsten Schritt der Reflexion.',

    cloudTitle: 'In der Cloud nachdenken?',
    cloudText: (title: string) => `Die Gespräche, über die das Gedächtnis nachdenkt, gehen an ${title}. Ein Modell zu Hause kommt ohne das aus.`,
    cloudOk: 'Erlauben',
    brainName: 'das Modell der Antworten',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, denkt jetzt ${where}`,
    whereCloud: 'in der Cloud. Das Gedachte geht dorthin.',
    whereHome: 'zu Hause. Nichts geht nach draußen.',
    noHomeModel: 'Zu Hause gibt es kein Modell, das Gedächtnis wartet. Wählen Sie ein Cloud-Modell in der Liste oder fügen Sie eins zu Hause hinzu.',
    noBrainModel: 'Auf der Seite „Modell“ ist kein Modell gewählt, das Gedächtnis wartet.',
    modelGone: 'Dieses Modell gibt es nicht mehr auf der Seite „Modell“, das Gedächtnis wartet. Wählen Sie ein anderes.',
    modelTitle: 'Gedächtnismodell',
    modelAbout:
        'Es denkt für das Gedächtnis: nachts die Reflexion, später das Durchgehen der Gespräche. Es wird getrennt vom Modell der Antworten gewählt, zu Hause oder in der Cloud.',
    addHomeModel: 'Ein Modell zu Hause wird auf der Seite „Modell“ hinzugefügt: Ollama oder LM Studio auf diesem Computer.',
    optionHome: 'Eigenes, zu Hause',
    optionHomeIs: (title: string, model: string) => `Eigenes, zu Hause: ${title}, ${model}`,
    optionBrain: 'Wie das der Antworten',
    optionBrainIs: (title: string, model: string) => `Wie das der Antworten: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Zu Hause',
    groupCloud: 'In der Cloud',
    notInBrain: (model: string) => `${model}: nicht auf der Seite „Modell“`,

    settingsTitle: 'Schlaf und Reflexion',
    waitingHere: 'Es wartet auf das Gedächtnismodell. Es wird oben gewählt, in „Wie es sich erinnert“.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Das Gedächtnismodell ${title}, ${model}, denkt ${cloud ? 'in der Cloud' : 'zu Hause'}.`,
    sleepLabel: 'Schlaf',
    sleepAbout: (owner: string, zone: string | null) =>
        `Nachts, in einer ruhigen Stunde nach der Uhr von ${owner}${zone ? ` (${zone})` : ''}, wenn ein eingeschalteter Teil Arbeit hat.`,
    sleepTimeLabel: 'Schlafzeit',
    runNowTitle: 'Schlaf jetzt',
    runNowAbout: 'Den Schlaf starten, ohne auf die Nacht zu warten.',
    runShort: 'Starten',
    reflection: 'Reflexion',
    reflectionDefault: 'Standardmäßig aus.',
    reflectionAbout:
        'Nachts denkt es über die Gespräche des Tages nach. Am Morgen liegt der Bericht in „Über Nacht“, jede Änderung lässt sich rückgängig machen und die ganze Nacht zurückrollen.',
    partOrder: 'Ordnung',
    partOrderAbout:
        'Führt Doppeltes zusammen, schließt Veraltetes, verknüpft andere Namen, macht aus „morgen“ Daten, verschiebt das Vergangene in den Verlauf und berechnet die Wichtigkeit neu.',
    partDay: 'Tageszusammenfassung',
    partDayAbout: 'Schreibt eine kurze Zusammenfassung für das Zuhause und einen Eintrag im Tagebuch der Figur, die gesprochen hat, in ihrer Stimme.',
    workLessons: 'Lektionen der Aufgaben',
    workLessonsDefault: 'Standardmäßig aus.',
    workLessonsAbout:
        'Nachts liest es, was tagsüber in den Aufgabenordnern geschah, und schlägt Lektionen vor: wie hier Tests laufen, wo eine Falle ist, was ein Mensch korrigierte. Am Morgen werden sie in „Über Nacht“ angenommen oder abgelehnt.',
    senseLessons: 'Sense lernt',
    senseLessonsDefault: 'Standardmäßig aus.',
    senseLessonsAbout:
        'Nachts sieht es im Ereignisprotokoll nach, wo Sie Sense und das Gesprächsfenster korrigiert haben, und schlägt Beispiele und Schwellenänderungen vor. Angenommen werden sie unter Einstellungen → Sense.',
    senseGroup: (n: number) => `Sense lernt · ${n}`,
    senseAbout: 'Was es gefunden hat, wird erst genutzt, wenn es unter Einstellungen → Sense angenommen wurde (oder dort „Von selbst anwenden“ eingeschaltet ist).',
    senseStates: {
        proposed: 'wartet auf eine Entscheidung',
        applied: 'in Gebrauch',
        rejected: 'abgelehnt',
        removed: 'entfernt',
        reset: 'wieder wie es war',
        rolled_back: 'zurückgerollt',
        gone: 'nicht mehr gespeichert',
    },
    senseWindow: 'Fenster',
    nextStepShort: 'Schlüsse, Lektionen der Figuren und Pläne für morgen kommen mit dem nächsten Schritt.',
};

export default words;
