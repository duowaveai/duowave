// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const vi: PartialTranslation<typeof ru> = {
    title: 'Bây giờ',
    view: 'Cách hiển thị',
    desk: 'Màn hình chính',
    list: 'Danh sách',
    loading: 'Đang đọc những gì đang diễn ra…',
    unavailable: 'Không tải được danh sách «Bây giờ».',
    nothing: 'Không có gì đang diễn ra và không có gì chờ bạn.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} Công việc đang chờ bạn, ${going} đang diễn ra.`
            : going > 0
              ? `${going} Công việc đang diễn ra.`
              : 'Hiện không có gì đang diễn ra.',
    all: 'Toàn bộ danh sách',
    hintsLead: 'Hãy nói, ví dụ:',
    toolsHint: 'Kết nối các công cụ AI của bạn và Công việc của chúng sẽ hiện ở đây. Việc này nằm trong Ứng dụng, tab Kết nối.',
    toolsOpen: 'Kết nối',
};

export default vi;
