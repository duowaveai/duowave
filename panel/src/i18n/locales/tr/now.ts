// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const tr: PartialTranslation<typeof ru> = {
    title: 'Şimdi',
    view: 'Nasıl gösterilsin',
    desk: 'Ana ekran',
    list: 'Liste',
    loading: 'Neler oluyor, okunuyor…',
    unavailable: '«Şimdi» akışı yüklenemedi.',
    nothing: 'Şu an hiçbir şey olmuyor ve sizi bekleyen bir şey yok.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'İş sizi' : 'İş sizi'} bekliyor, ${going} tane sürüyor.`
            : going > 0
              ? `${going} tane İş sürüyor.`
              : 'Şu an hiçbir şey olmuyor.',
    all: 'Tüm liste',
    hintsLead: 'Örneğin şöyle deyin:',
    toolsHint: 'Yapay zekâ araçlarınızı bağlayın; İşleri burada görünür. Bu, Uygulamalar altında, Bağlantılar sekmesinde.',
    toolsOpen: 'Bağla',
};

export default tr;
