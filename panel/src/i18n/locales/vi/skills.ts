// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const words: PartialTranslation<typeof ru> = {
    tabsLabel: 'Các mục của Ứng dụng',
    tabMine: 'Của tôi',
    tabConnections: 'Kết nối',
    fromApps: 'Từ Ứng dụng',
    back: 'Ứng dụng',
    workshop: 'Xưởng',
    contributedFailed: (title: string, plugin: string) =>
        `Không mở được “${title}”: Ứng dụng “${plugin}” bị lỗi (chi tiết trong bảng điều khiển của trình duyệt). Các Ứng dụng khác vẫn hoạt động.`,
    placeFromApp: 'từ Ứng dụng',
    unsupportedTitle: 'Chưa hỗ trợ',
    teach: 'Dạy',
};

export default words;
