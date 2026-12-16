// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const vi: PartialTranslation<typeof ru> = {
    hearingTitle: 'Nghe qua đám mây',
    voiceTitle: 'Giọng nói qua đám mây',
    hearingWindow: 'Nghe trên đám mây',
    voiceWindow: 'Giọng nói trên đám mây',
    hearingAbout: 'Một dịch vụ trên internet nhận diện lời nói, không cần mô hình của máy tính và không cần đám mây của Loa. Mỗi câu được gửi đi thành một yêu cầu riêng.',
    voiceAbout: 'Một dịch vụ trên internet đọc to câu trả lời, không cần mô hình của máy tính và không cần đám mây của Loa.',
    service: 'Dịch vụ',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Địa chỉ riêng',
    off: 'Tắt',
    model: 'Mô hình',
    voice: 'Giọng nói',
    url: 'Địa chỉ dịch vụ',
    urlHint: 'https://… /v1, tương thích OpenAI',
    keyOf: (service: string) => `Khóa API ${service}`,
    keyShared: (service: string) => `Khóa API ${service} đã có sẵn: trùng với khóa của mô hình.`,
    keySharedNote: 'Khóa này dùng chung với mô hình: khóa mới sẽ thay thế ở cả hai nơi.',
    keyOwn: 'Đã lưu khóa API.',
    keyOptional: 'Khóa API, nếu dịch vụ yêu cầu',
    newKey: 'Khóa API mới',
    save: 'Lưu',
    check: 'Kiểm tra',
    works: 'Hoạt động tốt.',
    ready: 'hoạt động',
    notReady: 'chưa cài đặt',
    fromEnv: 'Được đặt trong .env của DuoWave. Lưu tại đây để quản lý từ Bảng điều khiển.',
    keyKept: 'Khóa API được giữ trong kho của DuoWave.',
    adminOnly: 'Chỉ quản trị viên mới cài đặt được.',
    whereKey: 'Lấy khóa API ở đâu',
    saved: 'Đã lưu. Có hiệu lực từ câu tiếp theo.',
};

export default vi;
