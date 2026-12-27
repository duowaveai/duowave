// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'İşaretle',
    ready: 'Bitti',
    title: 'İşaretler',
    startOn: (title) => `“${title}” içinde işaretle`,
    empty: 'Dosyada bir yer gösterin ve ne yapılacağını yazın. İşaretler burada toplanır.',
    none: 'İşaret yok.',
    waiting: 'Henüz gönderilmedi',
    sent: 'Gönderildi',
    count: (count) => `${count} ${plural(count, { one: 'işaret', other: 'işaret' })}`,
    inFiles: (count) => `${count} ${plural(count, { one: 'dosyada', other: 'dosyada' })}`,
    send: 'Gönder',
    sendAll: 'Hepsini gönder',
    toList: 'Listeye ekle',
    drop: (n) => `${n}. işareti kaldır`,
    more: (count) => `${count} tane daha`,

    // The place.
    mark: (n, words) => (words ? `İşaret ${n}: ${words}` : `İşaret ${n}`),
    fresh: 'Yeni işaret',
    page: (page) => `Sayfa ${page}`,
    cell: (cell) => `${cell} hücresi`,
    cells: (from, to) => `${from}–${to} hücreleri`,
    part: 'Sayfanın bir bölümü',
    whole: 'Dosyanın tamamı',
    all: 'Tümü',
    answerOf: (n) => `${n}. sorunun yanıtı`,
    secondOrWhole: 'Bu saniye veya dosyanın tamamı',
    unpick: 'Yeri kaldır',

    // The line.
    show: {
        picture: 'Fotoğrafta bir yere dokunun',
        first: 'Sayfada bir yere dokunun',
        pdf: 'Sayfada bir yere dokunun',
        page: 'Sayfada bir yere dokunun',
        text: 'Sözcük veya paragraf seçin',
        markdown: 'Sözcük veya paragraf seçin',
        document: 'Sözcük veya paragraf seçin',
        message: 'Sözcük veya paragraf seçin',
        table: 'Bir hücreye dokunun',
        film: 'Kareye dokunun veya yazın',
        sound: 'Çubukta sürükleyin',
    },
    here: 'Burada ne değişsin?',
    toWhole: 'Dosyanın tamamına ne yapılsın?',
    change: 'İşareti değiştir',
    answer: 'Yanıtınız',
    noRoom: {
        many: 'Bir seferde en fazla 50 işaret gönderilir. Bunları gönderin ve yeni bir liste başlatın.',
        long: 'Bir işaret için çok uzun, en fazla 1000 karakter sığar.',
        all: 'İşaretlerde zaten çok fazla metin var. Bunları gönderin ve yeni bir liste başlatın.',
    },

    // The track of a film or a sound.
    play: 'Oynat',
    pause: 'Duraklat',
    track: 'Süre',

    // The task that makes them.
    doing: 'Düzeltmeler yapılıyor',

    // What became of it.
    states: { wait: 'Bekliyor', done: 'Yapıldı', asks: 'Yanıt gerekiyor', left: 'Yapılmadı', said: 'Sohbette yanıtlandı' },
    was: 'Önce',
    became: 'Sonra',
    compare: 'Sürümleri karşılaştır',
};

export default words;
