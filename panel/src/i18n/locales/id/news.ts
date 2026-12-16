// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const id: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Berita speaker',
    opmlTitleOwn: 'Berita DuoWave',
    noNewFeeds: 'Tidak ada feed baru di file ini.',
    title: 'Berita',
    checkBusy: 'Membuka feed…',
    check: 'Periksa feed',
    aboutSpeaker:
        'Katakan “Apa yang baru?”, dan speaker membaca judul berita dari feed ini lalu model menceritakan ulang. “Berita olahraga” dan topik katalog lainnya memakai feed topiknya masing-masing. Tanpa feed, speaker memberitakan berita.',
    aboutOwn:
        'Katakan “Apa yang baru?”, dan DuoWave membaca judul berita dari feed ini lalu model menceritakan ulang. “Berita olahraga” dan topik katalog lainnya memakai feed topiknya masing-masing. Tanpa feed, tidak ada berita.',
    yourFeeds: 'Feed Anda',
    yourFeedsAside: (on: number, all: number) => `${on} dari ${all} aktif`,
    noFeeds: 'Belum ada: tambahkan dari katalog di bawah, atau feed Anda sendiri lewat alamat.',
    feedLabel: (name: string) => `Feed ${name}`,
    remove: 'Hapus',
    catalog: 'Katalog',
    topics: 'Topik katalog',
    readingCatalog: 'Membaca katalog…',
    added: 'Ditambahkan',
    add: 'Tambah',
    catalogNote: 'Katalog disusun dari daftar terbuka (awesome-rss-feeds, Wikidata) dan feed dari penerbitnya sendiri. Setiap feed diperiksa dari rumah.',
    ownFeed: 'Feed Anda sendiri',
    addressLabel: 'Alamat feed RSS atau Atom',
    addressPlaceholder: 'Alamat RSS atau Atom: https://…',
    look: 'Pratinjau',
    headlines: (count: number, first: string) => `Saat ini ada ${count} judul berita. Yang pertama: ${first}`,
    topicLabel: 'Topik feed',
    noTopic: 'Tanpa topik',
    alreadyHave: 'Sudah ada',
    opmlTitle: 'Dari pembaca lain',
    opmlNote: 'Pindahkan feed dari aplikasi pembaca lain lewat file OPML, atau simpan feed Anda untuk dipindahkan.',
    opmlReading: 'Membaca…',
    opmlImport: 'Buka file OPML',
    opmlExport: 'Simpan file OPML',
};

export default id;
