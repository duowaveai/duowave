// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const tr: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Hoparlör haberleri',
    opmlTitleOwn: 'DuoWave haberleri',
    noNewFeeds: 'Dosyada yeni akış yok.',
    title: 'Haberler',
    checkBusy: 'Akışlar açılıyor…',
    check: 'Akışları kontrol et',
    aboutSpeaker:
        '«Neler var?» deyin; Hoparlör bu akışların başlıklarını okur, Model de onları özetler. «Spor haberleri» ve diğer katalog konuları kendi konularındaki akışları alır. Akış yoksa Hoparlör haberleri kendi anlatır.',
    aboutOwn:
        '«Neler var?» deyin; DuoWave bu akışların başlıklarını okur, Model de onları özetler. «Spor haberleri» ve diğer katalog konuları kendi konularındaki akışları alır. Akış yoksa haber de yoktur.',
    yourFeeds: 'Akışlarınız',
    yourFeedsAside: (on: number, all: number) => `${on}/${all} açık`,
    noFeeds: 'Henüz yok: aşağıdaki katalogdan bir tane ekleyin ya da adresiyle kendi akışınızı.',
    feedLabel: (name: string) => `${name} akışı`,
    remove: 'Kaldır',
    catalog: 'Katalog',
    topics: 'Katalog konuları',
    readingCatalog: 'Katalog okunuyor…',
    added: 'Eklendi',
    add: 'Ekle',
    catalogNote: 'Katalog; açık listelerden (awesome-rss-feeds, Wikidata) ve yayınların kendi akışlarından oluşturuldu. Her akış Evden kontrol edildi.',
    ownFeed: 'Kendi akışınız',
    addressLabel: 'RSS veya Atom akış adresi',
    addressPlaceholder: 'RSS veya Atom adresi: https://…',
    look: 'Önizleme',
    headlines: (count: number, first: string) => `Şu anda ${count} başlığı var. İlk olanlar: ${first}`,
    topicLabel: 'Akış konusu',
    noTopic: 'Konu yok',
    alreadyHave: 'Zaten eklendi',
    opmlTitle: 'Başka bir okuyucudan',
    opmlNote: 'Akışları başka bir okuyucudan OPML dosyasıyla taşıyın ya da sizinkileri onun için kaydedin.',
    opmlReading: 'Okunuyor…',
    opmlImport: 'OPML dosyası aç',
    opmlExport: 'OPML dosyası kaydet',
};

export default tr;
