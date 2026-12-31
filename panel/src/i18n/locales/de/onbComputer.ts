// German: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const de: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Prüfen',
        stop: 'Stopp',
        idle: 'Tippen Sie auf „Prüfen“ und sagen Sie ein paar Wörter.',
        listening: 'Ich höre Sie. Sagen Sie etwas. Der Balken zeigt, wie gut Sie zu hören sind.',
        heard: 'Sie sind gut zu hören. Nirgends wird etwas aufgezeichnet.',
        level: 'Lautstärke',
        unavailable: 'Das Mikrofon ist hier nicht verfügbar.',
        output: 'Lautsprecher',
        outputSystem: 'Wie im System',
        listen: 'Anhören',
        chimed: 'Kein Signal? Wählen Sie andere Lautsprecher.',
    },
    hello: {
        listening: 'Höre zu…',
        keyOwn: 'Eigene',
        keyPress: 'Drücken Sie die Tasten…',
        atTalk: 'für das Sprechen',
        atDictation: 'für das Diktat',
        atTalkHint: 'Das Sprechen belegt diese Taste',
        atDictationHint: 'Das Diktat belegt diese Taste',
        heard: 'Gehört',
        thought: 'Gedacht',
        said: 'Gesagt',
        pendingHeard: 'Erkenne…',
        pendingThought: 'Denke…',
        pendingSaid: 'Spreche die Antwort ein…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Alles funktioniert. Sagen Sie noch etwas oder sehen Sie sich die Beispiele an.',
        textOnly: 'Die Antwort kam als Text: Die Stimme ist noch nicht bereit.',
        notReady: 'Während das vorbereitet wird, können Sie weitergehen.',
    },
    tools: {
        looking: 'Suche Tools auf diesem Computer…',
        looking__mac: 'Suche Tools auf diesem Mac…',
        pluginRun: 'Ausführen',
        pluginCancel: 'Nicht jetzt',
        pluginRunning: 'Führe aus…',
        pluginByHand: 'Führen Sie sie selbst im Terminal aus:',
        pluginMoves: 'Claude Code ist gerade mit einem anderen DuoWave auf diesem Computer verbunden. Die Befehle unten holen es hierher.',
        pluginMoves__mac: 'Claude Code ist gerade mit einem anderen DuoWave auf diesem Mac verbunden. Die Befehle unten holen es hierher.',
        copy: 'Kopieren',
        copied: 'Kopiert',
    },
};

export default de;
