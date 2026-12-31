// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n} ${plural(n, { one: 'iş', other: 'iş' })}`;

const tr: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} iş ${waiting === 1 ? 'sizi bekliyor' : 'sizi bekliyor'}`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'bir' : running) : things(running)} iş ${running === 1 ? 'sürüyor' : 'sürüyor'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Hızlı ayarlar` : `${name}. Hızlı ayarlar`;
    },
    waitingWord: (n: number) => (n === 1 ? 'iş sizi bekliyor' : 'iş sizi bekliyor'),
    runningWords: (n: number) => `${n} iş sürüyor`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Daha fazla',
    foldChanged: (n: number) => `Değiştirilen: ${n}`,
    backTo: (label: string) => `Geri: ${label}`,
    close: 'Kapat',
    more: 'Daha fazla',
    page: {
        title: 'Bileşen seti',
        lead: 'Her parça «Tek DuoWave arayüzü» tuvalinin panolarına göre çizildi. Onlarla karşılaştırın.',
        buttons: 'Düğmeler',
        dark: 'Kaydet',
        plain: 'Vazgeç',
        outline: 'Düzelt',
        danger: 'Bağlantıyı kes',
        busy: 'Kaydediliyor',
        switches: 'Anahtarlar ve seçimler',
        rows: 'Satırlar',
        rowTitle: 'Dinleme',
        rowSub: 'Bu bilgisayarda konuşmayı tanır',
        rowSub__mac: 'Bu Mac’te konuşmayı tanır',
        works: 'çalışıyor',
        toggleTitle: 'Bilgisayarın uyanık kalmasını sağla',
        toggleSub: 'Ajan, siz yokken işlerini bitirir. Ekran kapanabilir.',
        fields: 'Alanlar',
        fieldLabel: 'İleti imzası',
        search: 'Bağlantı bul',
        cards: 'Kartlar',
        cardTitle: 'Linux 6.18 haberleri',
        cardSub: 'Ajan kaynakları okuyor: 4/6',
        stop: 'Durdur',
        progress: 'Okunan kaynaklar',
        board: 'Projeler panosu',
        boardPlan: [
            { text: 'Sabaha direkt uçuş bul', state: 'done' as const },
            { text: 'Deniz kenarında sessiz bir otel', state: 'working' as const },
            { text: 'İlk akşam için masa', state: 'pending' as const },
            { text: 'Ayırt ve öde', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Pencereler',
        openWindow: 'Pencere aç',
        openConfirm: 'Sor',
        windowTitle: 'Telegram',
        windowAbout: 'bağlı',
        innerTitle: 'Nereye yazılsın',
        innerOpen: 'Pencereden pencere aç',
        confirmTitle: 'Telegram bağlantısı kesilsin mi?',
        confirmText: 'DuoWave size yazmayı ve oradan görev almayı bırakacak. İstediğiniz zaman yeniden bağlayabilirsiniz.',
        chips: ['Normal', 'Daha kısa', 'Daha ayrıntılı', 'Şakalı', 'Daha katı'],
        segments: ['Ana ekran', 'Liste', 'Katalog'],
        filters: ['Tümü', 'Ana ekranda', 'Sizin yaptıklarınız'],
        chip: 'widget',
    },
};

export default tr;
