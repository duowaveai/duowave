// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const tr: PartialTranslation<typeof ru> = {
    whoAnswers: 'Kim yanıt veriyor',
    pillOwn: 'kendi',
    pillOwnYandex: 'kendi + hoparlör',
    pillYandex: 'Hoparlör',
    pillYandexOwn: 'Hoparlör + kendi',
    pillOff: 'kapalı',
    noteOwn: 'yalnızca kendi kodumuz yanıt verir',
    noteOwnYandex: 'önce bizimki, bilmediğini Hoparlör devralır',
    noteYandex: 'tamamen Hoparlör\'e devredilir',
    noteOff: 'kimse: istek “Henüz desteklenmiyor”a düşer',
    musicOwn: 'yalnızca Müzik klasörünüz ve müzik uygulamaları',
    musicOwnYandex: 'önce Müzik klasörünüz, orada olmayanı Hoparlör çalar',
    musicFolder: 'Müzik klasörü',
    musicEmpty: 'Şimdilik boş. Şarkılarınızı buraya koyun',
    musicAlso: {
        mac: (name: string) => `“${name}” adlı Mac’teki Müzik klasörü de çalınır`,
        computer: (name: string) => `“${name}” adlı bilgisayardaki Müzik klasörü de çalınır`,
    },
    waitingGateway: 'Hub bekleniyor…',
    search: 'Arama',
    searchLabel: 'Yeteneklerde ara',
    changeSuffix: ', değiştir',
    served: (mine: number, yandex: number) => `bizimle ${mine}, Hoparlörle ${yandex}`,
    noRequests: 'henüz istek yok',
    noOwnImplementation: 'kendi uygulamamız yok',
    nothingFound: 'Hiçbir şey bulunamadı.',
    relayNote: 'Şu an mod “Hoparlör”: bu, “Hoparlör + kendi yapay zekânız” ve “Kendi yapay zekânız” modlarında geçerli olur. ',
    ownNote: 'Şu an “Kendi yapay zekânız”: “Hoparlör” adımları atlanır, “Hoparlör + kendi yapay zekânız” modunda ise oldukları gibi çalışır. ',
    mayEditNote: 'Kimin yanıt vereceğini seçmek için bir satıra dokunun. Seçim hemen, yeniden başlatma olmadan geçerli olur. ',
    adminOnlyNote: 'Kimin yanıt vereceğini yalnızca evin sahibi seçebilir. ',
    envDefault: '.env içindeki ROUTES, yeni veritabanı için varsayılan olarak kalır.',
    envChanged: ' Şu an Panel\'den yapılan değişiklikler geçerli. ',
    envIsDefault: ' Şu an varsayılan ayar geçerli. ',
    count: (n: number) => `${n} ${plural(n, { one: 'yetenek', other: 'yetenek' })}.`,
    sheetLabel: (title: string) => `Kim yanıt veriyor: ${title}`,
    close: 'Kapat',
    withoutYandexInOwn: '“Kendi yapay zekânız” modunda Hoparlör yanıt vermez.',
    willBecome: (to: string, from: string) => `“${from}” yerine “${to}” olacak`,
    applying: 'Uygulanıyor…',
    apply: 'Uygula',
    cancel: 'İptal',
    adminOnly: 'Kimin yanıt vereceğini yalnızca evin sahibi seçebilir.',
};

export default tr;
