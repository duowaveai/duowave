// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const id: PartialTranslation<typeof ru> = {
    tabsLabel: 'Bagian aplikasi',
    tabMine: 'Milik saya',
    tabConnections: 'Koneksi',
    fromApps: 'Dari aplikasi',
    back: 'Aplikasi',
    workshop: 'Bengkel',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” tidak terbuka: aplikasi “${plugin}” mengalami kesalahan (detail di konsol browser). Aplikasi lain tetap berfungsi.`,
    placeFromApp: 'dari aplikasi',
    unsupportedTitle: 'Belum didukung',
    teach: 'Ajari',
};

export default id;
