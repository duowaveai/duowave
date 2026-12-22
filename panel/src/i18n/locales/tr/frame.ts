// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const tr: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Pencere: Uygulama çöktü',
    appCrashed: 'Uygulamanın penceresi çöktü:',
    moduleNotHere: 'modül bu Hub’dan değil',
    noPlugin: 'modül eklenti vermiyor: export default definePlugin({…})',
    noPart: (part: string) => `Uygulamada “${part}” yok`,
    failed: 'olmadı',
    noTask: 'görev yok',
    midiTooBig: 'Dosya 256 KB’tan büyük — basit bir melodi değil.',
    probeSilent: (id: string) => `${id} Uygulamasının penceresi yanıt vermedi`,
    frameTitle: (id: string) => `${id} Uygulamasının penceresi`,
    reloadedItself: 'pencere kendi kendine yenilendi — kapatıldı',
    notAFile: 'dosya değil',
    asks: (id: string, title: string) => `“${id}” soruyor: ${title}`,
    didNotOpen: 'Pencere açılmadı:',
    tileFailed: 'Açılmadı',
};

export default tr;
