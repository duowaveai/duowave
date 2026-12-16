// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const tr: PartialTranslation<typeof ru> = {
    viewerLabel: 'Görüntüleyici',
    close: 'Kapat',
    previous: 'Geri',
    next: 'İleri',
    counter: (n: number, of: number) => `${n} / ${of}`,
    fullscreen: 'Tam ekran',
    share: 'Paylaş',
    original: 'Orijinali indir',
    opening: 'Açılıyor…',
    notShown: 'Tarayıcı bu dosyayı göstermiyor, ama indirebilirsiniz.',
    notPlayed: 'Tarayıcı bu dosyayı oynatmıyor, ama indirebilirsiniz.',
    failed: 'açılamadı',
    noViewer: "Panel'in görüntüleyicisi burada yok",
    nothing: 'gösterilecek bir şey yok',
    ownPath: 'kendi klasöründeki bir dosyanın yolu gerekiyor, örneğin episodes/01.mp4',
    draftNoFolder: 'taslak dosyasının kendi klasörü yok',
    model3d: '3D model',
    model3dHint: 'Parmakla veya fareyle çevirin, iki parmakla veya tekerlekle yakınlaştırın',
    model3dLoading: 'Model yükleniyor…',
    model3dFailed: 'Model açılamadı',
    model3dTooBig: 'Model 20 MB üzerinde: burada çevrilemiyor',
    model3dNoGl: 'Burada 3D çizilmiyor',
    model3dFile: 'Bu, yazdırma veya başka bir 3D programı için bir dosya: indirebilirsiniz.',
};

export default tr;
