// German: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const de: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Nachrichten des Lautsprechers',
    opmlTitleOwn: 'Nachrichten von DuoWave',
    noNewFeeds: 'Die Datei enthält keine neuen Feeds.',
    title: 'Nachrichten',
    checkBusy: 'Feeds werden geöffnet …',
    check: 'Feeds prüfen',
    aboutSpeaker:
        'Sagen Sie „Was gibt’s Neues?“, und der Lautsprecher liest die Schlagzeilen dieser Feeds vor, das Modell erzählt sie nach. „Sportnachrichten“ und andere Katalogthemen nehmen die Feeds ihres Themas. Ohne Feeds erzählt der Lautsprecher die Nachrichten.',
    aboutOwn:
        'Sagen Sie „Was gibt’s Neues?“, und DuoWave liest die Schlagzeilen dieser Feeds vor, das Modell erzählt sie nach. „Sportnachrichten“ und andere Katalogthemen nehmen die Feeds ihres Themas. Ohne Feeds gibt es keine Nachrichten.',
    yourFeeds: 'Ihre Feeds',
    yourFeedsAside: (on: number, all: number) => `${on} von ${all} an`,
    noFeeds: 'Noch keiner: Fügen Sie einen aus dem Katalog unten hinzu oder Ihren eigenen per Adresse.',
    feedLabel: (name: string) => `Feed ${name}`,
    remove: 'Entfernen',
    catalog: 'Katalog',
    topics: 'Katalogthemen',
    readingCatalog: 'Katalog wird gelesen …',
    added: 'Hinzugefügt',
    add: 'Hinzufügen',
    catalogNote: 'Der Katalog basiert auf offenen Listen (awesome-rss-feeds, Wikidata) und den Feeds der Verlage selbst. Jeder Feed wurde von zu Hause aus geprüft.',
    ownFeed: 'Eigener Feed',
    addressLabel: 'RSS- oder Atom-Feed-Adresse',
    addressPlaceholder: 'RSS- oder Atom-Adresse: https://…',
    look: 'Vorschau',
    headlines: (count: number, first: string) => `Er hat gerade ${count} Schlagzeilen. Die ersten: ${first}`,
    topicLabel: 'Feed-Thema',
    noTopic: 'Ohne Thema',
    alreadyHave: 'Schon hinzugefügt',
    opmlTitle: 'Aus einem anderen Reader',
    opmlNote: 'Holen Sie Feeds als OPML-Datei aus einem anderen Reader oder speichern Sie Ihre dafür.',
    opmlReading: 'Wird gelesen …',
    opmlImport: 'OPML-Datei öffnen',
    opmlExport: 'OPML-Datei speichern',
};

export default de;
