// German: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const de: PartialTranslation<typeof ru> = {
    hearingTitle: 'Cloud-Hören',
    voiceTitle: 'Cloud-Stimme',
    hearingWindow: 'Hören in der Cloud',
    voiceWindow: 'Stimme in der Cloud',
    hearingAbout: 'Ein Dienst im Internet erkennt die Sprache, ohne die Modelle des Computers und ohne die Cloud des Lautsprechers. Jede Phrase geht als eigene Anfrage dorthin.',
    voiceAbout: 'Ein Dienst im Internet spricht die Antworten ein, ohne die Modelle des Computers und ohne die Cloud des Lautsprechers.',
    service: 'Dienst',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Eigene Adresse',
    off: 'Aus',
    model: 'Modell',
    voice: 'Stimme',
    url: 'Dienstadresse',
    urlHint: 'https://… /v1, OpenAI-kompatibel',
    keyOf: (service: string) => `${service}-Schlüssel`,
    keyShared: (service: string) => `Der ${service}-Schlüssel ist schon da: derselbe wie beim Modell.`,
    keySharedNote: 'Dieser Schlüssel wird mit dem Modell geteilt: ein neuer ersetzt ihn auch dort.',
    keyOwn: 'Der Schlüssel ist gespeichert.',
    keyOptional: 'Schlüssel, falls der Dienst danach fragt',
    newKey: 'Neuer Schlüssel',
    save: 'Speichern',
    check: 'Prüfen',
    works: 'Es funktioniert.',
    ready: 'funktioniert',
    notReady: 'nicht eingerichtet',
    fromEnv: 'In DuoWaves .env gesetzt. Speichern Sie ihn hier, um ihn über die Steuerzentrale zu verwalten.',
    keyKept: 'Der Schlüssel wird in DuoWaves Tresor aufbewahrt.',
    adminOnly: 'Nur ein Administrator kann das einrichten.',
    whereKey: 'Woher bekommt man einen Schlüssel',
    saved: 'Gespeichert. Es funktioniert ab der nächsten Phrase.',
};

export default de;
