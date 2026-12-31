// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const vi: PartialTranslation<typeof ru> = {
    hearing: 'Thính giác',
    duowaveHears: 'Trên đám mây, DuoWave nghe theo gói đăng ký của bạn. Âm thanh các câu bạn nói sẽ được gửi lên đám mây của DuoWave.',
    bridge: 'Nghe qua internet trong khi tải xuống',
    choose: 'Chọn',
    downloadModel: (title: string) => `Tải xuống ${title}`,
    languageNeeds: (language: string) => `Ngôn ngữ “${language}” cần một mô hình khác`,
    languageNeedsSub: 'Nó chỉ tải một lần và tự khởi động',
    change: 'Thay đổi',
    aliceVoice: 'Loa',
    samplePhrase: 'Xin chào! Đây là giọng nói mà tôi dùng để trả lời.',
};

export default vi;
