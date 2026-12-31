// German: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const de: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'Laptop',
        weak: 'zu schwach für Modelle auf sich allein',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Jedes Wort auf dem Lautsprecher braucht 8–14 MB RAM.',
    },
    mind: {
        why: {
            parakeet: 'versteht 25 europäische Sprachen und läuft schnell auf diesem Computer',
            parakeet__mac: 'versteht 25 europäische Sprachen und läuft schnell auf diesem Mac',
            whisperTurbo: 'versteht fast jede Sprache und läuft gut auf diesem Computer',
            whisperTurbo__mac: 'versteht fast jede Sprache und läuft gut auf diesem Mac',
            gigaam: 'versteht Russisch am besten und schont RAM',
            whisperSmall: 'leicht: er belastet keinen schwachen Computer',
            whisperSmall__mac: 'leicht: er belastet keinen schwachen Mac',
            piper: 'klingt natürlich und läuft auf dem Prozessor',
            alba: 'für diese Sprache gibt es noch keine eigene Stimme, es spricht eine englische',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} von ${total} MB`,
    },
    more: {
        phoneTitle: 'Telefon',
        phoneLead: 'Steuerzentrale und Gespräch vom Telefon. Halten Sie die Kamera auf den Code.',
        phoneQr: 'Code zeigen',
        phoneNext: 'Code für das Telefon',
        speakerTitle: 'Lautsprecher',
        speakerLead: 'Eine Yandex Station hört und antwortet im Raum.',
        speakerMac: 'Der Mac fragt nach dem Zugriff aufs lokale Netzwerk: So findet DuoWave den Lautsprecher.',
        speakerRoot: 'Der Lautsprecher braucht root und SSH.',
        speakerGuide: 'So bekommen Sie root',
        speakerOpen: 'Lautsprecher finden',
        speakerNext: 'Lautsprecher suchen',
        speakerDone: 'Verbunden',
        turboLead: 'Ein Mini-PC, ein Mac mini oder ein anderer Computer übernimmt die schwere Arbeit: Sprache, Modelle und Agenten.',
        turboOpen: 'Turbo hinzufügen',
        turboWait: 'Sein 6-stelliger Code erscheint hier. Wir warten, bis der Computer fragt.',
        turboJoined: (name: string) => (name ? `„${name}“ ist verbunden` : 'Der Turbo ist verbunden'),
        turboNext: 'Zweiter Computer',
        wordDownloads: (size: string) => `Lädt ${size} herunter`,
        deviceTitle: 'Ein DuoWave-Gerät',
        deviceLead: 'Ein runder Anhänger mit Bildschirm: Auf ihm lebt Deevi, er hört und antwortet. Dazu Uhren, Ohrhörer und alles mit einem Mikrofon.',
        soon: 'Bald',
        again: 'Öffnen',
        done: 'Fertig',
    },
    done: {
        dictationOff: 'aus',
        notChosen: 'nicht gewählt',
    },
};

export default de;
