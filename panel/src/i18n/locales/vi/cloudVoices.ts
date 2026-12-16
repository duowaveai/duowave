// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const vi: PartialTranslation<typeof ru> = {
    title: 'Giọng nói đám mây',
    forApps: 'cho ứng dụng',
    intro: 'Ứng dụng đọc câu bằng giọng của máy tính, và có Khóa API thì đọc bằng giọng đám mây nữa. Nội dung câu được gửi tới nhà cung cấp và tính vào gói của bạn, nên mỗi ứng dụng đều hỏi ý bạn trước.',
    keySet: (hint: string) => `khóa …${hint}`,
    noKey: 'chưa có khóa',
    cloud: 'đám mây',
    paid: 'trả phí',
    connected: 'đã kết nối',
    check: 'Kiểm tra',
    works: (voices: number) => `Hoạt động. Số giọng: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Còn ${left} ${unit} trên ${limit}${tier ? `, gói ${tier}` : ''}`,
    newKey: 'Khóa mới',
    keyOf: (title: string) => `Khóa ${title}`,
    save: 'Lưu',
    removeKey: 'Gỡ khóa',
    whereKey: 'Lấy khóa ở đâu',
    keyByPeople: 'Người có quyền tạo Kết nối sẽ dán khóa vào.',
    removeTitle: (title: string) => `Gỡ khóa ${title}?`,
    removeText: 'Ứng dụng sẽ không còn đọc bằng giọng của nó.',
    remove: 'Gỡ',
    removed: 'Đã gỡ khóa.',
};

export default vi;
