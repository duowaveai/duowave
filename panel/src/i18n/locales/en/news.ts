// Texts: screens/news.tsx.
import type { Translation } from '../../types';
import type ru from '../ru/news';

const en: Translation<typeof ru> = {
    opmlTitleSpeaker: 'Speaker news',
    opmlTitleOwn: 'DuoWave news',
    noNewFeeds: 'There are no new feeds in the file.',
    title: 'News',
    checkBusy: 'Opening feeds…',
    check: 'Check feeds',
    aboutSpeaker:
        'Say “What’s new?”, and the speaker reads the headlines of these feeds and the model retells them. “Sports news” and other catalog topics take the feeds of their topic. Without feeds, the speaker tells the news.',
    aboutOwn:
        'Say “What’s new?”, and DuoWave reads the headlines of these feeds and the model retells them. “Sports news” and other catalog topics take the feeds of their topic. Without feeds, there is no news.',
    yourFeeds: 'Your feeds',
    yourFeedsAside: (on: number, all: number) => `${on} of ${all} on`,
    noFeeds: 'None yet: add one from the catalog below, or your own by address.',
    feedLabel: (name: string) => `Feed ${name}`,
    remove: 'Remove',
    catalog: 'Catalog',
    topics: 'Catalog topics',
    readingCatalog: 'Reading the catalog…',
    added: 'Added',
    add: 'Add',
    catalogNote: 'The catalog is built from open lists (awesome-rss-feeds, Wikidata) and the publications’ own feeds. Each feed was checked from home.',
    ownFeed: 'Your own feed',
    addressLabel: 'RSS or Atom feed address',
    addressPlaceholder: 'RSS or Atom address: https://…',
    look: 'Preview',
    headlines: (count: number, first: string) => `It has ${count} headlines now. The first ones: ${first}`,
    topicLabel: 'Feed topic',
    noTopic: 'No topic',
    alreadyHave: 'Already added',
    opmlTitle: 'From another reader',
    opmlNote: 'Bring feeds over from another reader as an OPML file, or save yours for it.',
    opmlReading: 'Reading…',
    opmlImport: 'Open an OPML file',
    opmlExport: 'Save an OPML file',
};

export default en;
