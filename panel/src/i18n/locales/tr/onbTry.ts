// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const tr: PartialTranslation<typeof ru> = {
    title: 'Söylemeyi deneyin',
    howComputer: 'Kendiniz söyleyin ya da bir satıra dokunun — nasıl göründüğünü gösteririm. DuoWave çalışırken siz konuşmaya devam edebilirsiniz.',
    howStation: 'Hoparlöre söyleyin — sonuç burada, Ana ekranda görünür. Nasıl göründüğünü görmek için bir satıra dokunun.',
    wake: { station: 'hoparlörün kelimesi', computer: 'Deevi' },
    readyTitle: 'Her şey henüz hazır değil',
    setupInstalling: (title: string, done: number, total: number) => `${title} hâlâ kuruluyor: ${total} içinde ${done} tamam.`,
    setupWakeMeanwhile: (wake: string) => `Bu arada “${wake}” deyin.`,
    setupWordWaits: (word: string) => `“${word}” kelimesi Düşünme’yi seçtiğinizde çalışmaya başlar: yalnızca “Hoparlör + yapay zekânız” modunda duyulur.`,
    setupNoThinking: (name: string) => `“${name}” karakteri seçildi, ama şimdilik hoparlör cevap veriyor. Düşünme’yi seçtiğinizde konuşacak.`,
    setupVoiceAway: (name: string) => `“${name}” karakterinin sesi yalnızca bir Turbo bilgisayardan çıkar. O olana kadar cevaplar hoparlörün sesiyle verilir.`,
    ask: (name: string, text: string) => `“${name}, ${text}”`,

    keyAlt: '⌥',
    keySpace: 'Boşluk',
    keyBody: 'Basılı tutup konuşun, bırakınca DuoWave düşünsün. Ya da dock’taki limon yeşili düğmeyi kullanın.',
    stationChip: (name: string) => `“${name}, …”`,
    stationBody: 'Hoparlörle her zamanki gibi konuşun. Yapılan her şey burada, Ana ekranda görünür.',

    stageLabel: 'Nasıl oluyor',
    again: 'Bir daha',

    demos: {
        widget: { phrase: 'dolar kuruyla bir widget yap', kind: 'bir dakikada widget — sonra onunla konuşulur' },
        game: { phrase: 'bir oyun yap — neon yılan', kind: 'açıklamadan oyun — pencerede açılır' },
        search: { phrase: 'sinemada ne var bul', kind: 'web araması — sesli cevap ve bir kart' },
        memory: { phrase: 'hatırla: Mia’nın fındığa alerjisi var', kind: 'hafıza — tüm karakterler için ortak' },
        links: { phrase: 'Mia hakkında ne hatırlıyorsun?', kind: 'bağlantılar — kimin kim olduğu' },
        sleep: {
            phrase: 'gece boyunca ne anladın?',
            phraseStation: 'gece boyunca ne anladın?',
            kind: 'uyku — gece DuoWave toparlar',
        },
    },

    status: {
        hearing: 'Dinliyorum…',
        busy: 'Çalışıyorum, konuşmaya devam edebilirsiniz',
        done: 'Tamam',
        thinking: 'Düşünüyorum…',
        asleep: 'Uyuyor · rüya görüyor',
        awake: 'Uyandı',
        station: (status: string) => `Hoparlör · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Yeni widget · çiziyorum…',
        name: 'Dolar kuru',
        kind: 'widget',
        price: '92,40 ₽',
        change: '▲ %0,3 bugün',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ %0,1',
        making: '“Dolar kuru” widget’ı yapılıyor…',
        ready: 'Tamam. Ana ekrana koyayım mı?',
        toDesk: 'Ana ekrana',
        tryOn: 'Dene',
        landed: 'Widget Ana ekranda. Artık onunla konuşabilirsiniz.',
        talk: 'euroyu ekle ve dolar 95’in üzerine çıkarsa söyle',
        watch: 'Euroyu ekledim. Takip ediyorum: dolar 95 ₽’nin üzerine çıkarsa söylerim',
        helpTitle: 'Widget’la konuşabilirsiniz',
        help1: 'kur şu an kaç?',
        help1Tail: ' — güncel verilerle sesli cevap verir',
        help2: 'onu büyüt',
        help2Tail: ' — widget’ı yeniden yapar: yeni sürüm yaklaşık bir dakikada Ana ekrana gelir',
        help3: 'eski haline getir',
        help3Tail: ' — önceki sürümü geri getirir',
        helpNote: 'Kur kendi kendine güncellenir; sesli cevap güncel verileri kullanır.',
    },

    game: {
        workshop: 'Atölye · Neon yılan',
        codeComment: '// 20×20 alan, yılan yemekle büyür',
        todo1: '20×20 alan ve yemek',
        todo2: 'Ok tuşlarıyla kontrol',
        todo3: 'Skor ve rekor',
        todoCheck: 'Her şeyin çalıştığını kontrol ediyorum…',
        name: 'Neon yılan',
        score: 'Skor 3 · rekor 12',
        keys: 'Yön için oklar, duraklatmak için boşluk',
        making: '“Neon yılan” oyunu yapılıyor…',
        done: 'Tamam: oyun Uygulamalar’da.',
        play: 'Oyna',
    },

    search: {
        searching: 'Web’de arıyorum…',
        source1: 'şehir afişi',
        source2: 'sinema siteleri',
        source3: 'izleyici yorumları',
        note: 'Web aramasını Uygulamalar → Bağlantılar’dan açın: Exa veya Apify — ya da aramalı bir model seçin.',
        title: 'Sinemada',
        sources: '3 kaynak · Exa',
        film1: '“Sakin Liman”',
        film1About: 'drama · 2 sa 05 dk',
        film2: '“Yıldız Postacısı”',
        film2About: 'animasyon · 1 sa 32 dk',
        film3: '“Son Vapur”',
        film3About: 'gerilim · 1 sa 58 dk',
        reply: '“Şu an üç film var. Birini anlatayım mı?”',
        suggest: 'Bundan bir “Afiş” widget’ı yapayım mı?',
        make: 'Yap',
    },

    memory: {
        saved: 'Hatırladım: Mia’nın fındığa alerjisi var',
        undo: 'Geri al',
        ask: 'akşam yemeğine ne pişirsem?',
        reply: '“Sebze ve peynirli makarna — fındıksız, Mia yiyebilir. Tarifi göndereyim mi?”',
        homeTitle: 'Hafıza sizin evinizde yaşar',
        homeBody:
            'Başkasının bulutunda değil, hoparlörde ya da bilgisayarda saklanır ve düzenlenir. Bulut modeline yalnızca cevap için gereken gider — bunu Hafıza penceresinde görebilirsiniz. Hiçbir şey gitmesin istiyorsanız bilgisayarda bir model seçin.',
        homeNote: 'Hafıza evdeki tüm karakterler için ortaktır. Her kayıt silinebilir — “fındığı unut”.',
    },

    links: {
        main: 'Mia · kız',
        allergy: 'fındık alerjisi · yeni',
        brother: 'kardeş — Pete',
        cat: 'Şeftali adlı kedi',
        birthday: 'doğum günü — 3 Mart',
        infer: 'tahmin: hafta içi 7’de kalkıyor',
        why: 'neden: hafta içi 5 gün üst üste 7:00 alarmı',
        reply: '“Mia sizin kızınız, fındığa alerjisi var. Kardeşi Pete, kedisi Şeftali, doğum günü 3 Mart.”',
        more: 'Bağlantılar — kimin kim olduğu, tarihleriyle. Mor olan bir tahmin: Hafıza penceresinde kabul ya da reddedebilirsiniz.',
    },

    sleep: {
        time: '04:00 · evde herkes uyuyor',
        dream: 'DuoWave rüya görüyor: günü gözden geçiriyor.',
        row1: 'Tekrarları birleştirdi: “Mia fındık yemiyor” ve “Mia’nın alerjisi var”',
        row2: 'Pete yeni okula geçti — eskisini tarihle kapattı',
        row3: '“Cuma günü” bir tarihe dönüştü: 21 Kasım',
        row4: 'Günün özetini günlüğe yazdı',
        title: 'Gece boyunca',
        where: 'Hafıza penceresi',
        summary: '2 tekrar birleştirildi · 1 bilgi eskiydi · “cuma günü” yerine tarih',
        infer: 'tahmin: cuma günleri pizza geceniz',
        accept: 'Kabul et',
        reject: 'Reddet',
        note: 'Uyku siz açana kadar kapalı kalır: Hafıza → Ayarlar. Gece yapılan her değişiklik geri alınabilir.',
    },

    phone: {
        widget: {
            title: '“Dolar kuru” widget’ı Ana ekranda',
            body: 'Sonra onunla konuşulur: “kur şu an kaç?”, “euroyu ekle”, “onu büyüt”.',
            grey: '',
        },
        game: {
            title: 'Oyun Uygulamalar’da',
            body: 'Telefonda kaydırma kontrolleriyle açılır. Değiştirmek için — “yılanı hızlandır”.',
            grey: '',
        },
        search: {
            title: 'Bir “Sinemada” kartı',
            body: 'Türü ve süresiyle üç film, ayrıca sesli cevap.',
            grey: 'Web aramasını Uygulamalar → Bağlantılar’dan açın: Exa veya Apify — ya da aramalı bir model.',
        },
        memory: {
            title: 'Hatırladı',
            body: 'Sonra “akşam yemeğine ne pişirsem?” sorusuna fındıksız bir cevap gelir.',
            grey: 'Hafıza evde yaşar, hoparlörde ya da bilgisayarda. Bulut modeline yalnızca cevap için gereken gider.',
        },
        links: {
            title: 'Mia — kız',
            body: 'Fındık alerjisi · kardeşi Pete · kedisi Şeftali · doğum günü 3 Mart. Tahmin: hafta içi 7’de kalkıyor.',
            grey: '',
        },
        sleep: {
            title: 'Gece boyunca',
            body: '2 tekrar birleştirildi, 1 bilgi eskiydi, “cuma günü” tarihe dönüştü. “Cuma günleri pizza geceniz” tahmini — kabul ya da reddet.',
            grey: 'Uyku siz açana kadar kapalı kalır: Hafıza → Ayarlar.',
        },
    },
};

export default tr;
