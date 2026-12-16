// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const tr: PartialTranslation<typeof ru> = {
    tabsLabel: 'Uygulama bölümleri',
    tabMine: 'Uygulamalarım',
    tabConnections: 'Bağlantılar',
    fromApps: 'Uygulamalardan',
    back: 'Uygulamalar',
    workshop: 'Atölye',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” açılmadı: “${plugin}” uygulamasında hata var (ayrıntılar tarayıcı konsolunda). Diğer uygulamalar çalışıyor.`,
    placeFromApp: 'uygulamadan',
    unsupportedTitle: 'Henüz desteklenmiyor',
    teach: 'Öğret',
};

export default tr;
