// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const vi: PartialTranslation<typeof ru> = {
    title: 'Giọng nói đám mây',
    forApps: 'cho ứng dụng',
    intro: 'Ứng dụng đọc câu bằng giọng của máy tính, và có Khóa API thì đọc bằng giọng đám mây nữa. Nội dung câu được gửi tới nhà cung cấp và tính vào gói của bạn, nên mỗi ứng dụng đều hỏi ý bạn trước.',
    noKey: 'chưa có khóa',
    none: 'Hãy kết nối một dịch vụ có giọng nói, rồi các ứng dụng sẽ nói được bằng giọng của dịch vụ đó.',
    connected: 'đã kết nối',
    check: 'Kiểm tra',
    works: (voices: number) => `Hoạt động. Số giọng: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Còn ${left} ${unit} trên ${limit}${tier ? `, gói ${tier}` : ''}`,
    removeKey: 'Gỡ khóa',
    removeTitle: (title: string) => `Gỡ khóa ${title}?`,
    removeText: 'Ứng dụng sẽ không còn đọc bằng giọng của nó.',
    remove: 'Gỡ',
};

export default vi;
