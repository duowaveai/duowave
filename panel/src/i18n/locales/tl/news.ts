// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const tl: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Mga balita ng Speaker',
    opmlTitleOwn: 'Mga balita ng DuoWave',
    noNewFeeds: 'Walang bagong feed sa file.',
    title: 'Balita',
    checkBusy: 'Binubuksan ang mga feed…',
    check: 'Suriin ang mga feed',
    aboutSpeaker:
        'Sabihin ang “Anong bago?”, at babasahin ng Speaker ang mga headline ng mga feed na ito at ikukuwento ng Model ang mga iyon. Kinukuha ng “Sports news” at iba pang topic sa catalog ang mga feed ng kanilang topic. Walang feed, kwento ng Speaker ang balita.',
    aboutOwn:
        'Sabihin ang “Anong bago?”, at babasahin ng DuoWave ang mga headline ng mga feed na ito at ikukuwento ng Model ang mga iyon. Kinukuha ng “Sports news” at iba pang topic sa catalog ang mga feed ng kanilang topic. Walang feed, walang balita.',
    yourFeeds: 'Mga feed mo',
    yourFeedsAside: (on: number, all: number) => `${on} sa ${all} naka-on`,
    noFeeds: 'Wala pa: magdagdag mula sa catalog sa baba, o ang sarili mo gamit ang address.',
    feedLabel: (name: string) => `Feed na ${name}`,
    remove: 'Tanggalin',
    catalog: 'Catalog',
    topics: 'Mga topic ng catalog',
    readingCatalog: 'Binabasa ang catalog…',
    added: 'Idinagdag',
    add: 'Idagdag',
    catalogNote: 'Gawa ang catalog sa mga open na listahan (awesome-rss-feeds, Wikidata) at sa mga feed mismo ng mga publication. Suri ang bawat feed mula sa isang Home.',
    ownFeed: 'Sariling feed',
    addressLabel: 'Address ng RSS o Atom feed',
    addressPlaceholder: 'RSS o Atom address: https://…',
    look: 'Silipin',
    headlines: (count: number, first: string) => `May ${count} headline ito ngayon. Ang unang mga ito: ${first}`,
    topicLabel: 'Topic ng feed',
    noTopic: 'Walang topic',
    alreadyHave: 'Nandoon na',
    opmlTitle: 'Mula sa ibang reader',
    opmlNote: 'Ilipat ang mga feed mula sa ibang reader bilang OPML file, o i-save ang sa iyo para doon.',
    opmlReading: 'Binabasa…',
    opmlImport: 'Magbukas ng OPML file',
    opmlExport: 'Mag-save ng OPML file',
};

export default tl;
