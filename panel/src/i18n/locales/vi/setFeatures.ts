// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Nói, và văn bản sẽ vào nơi có con trỏ.',
    meetings: 'Ghi âm cuộc gọi và viết lại những gì đã thống nhất.',
    touch: 'Bấm và gõ trên màn hình theo lời bạn.',
    needsAccess: 'Cần cấp quyền',
    unfit: 'Không dành cho máy tính này',
    unfit__mac: 'Không dành cho máy Mac này',
    recordings: (n: number): string => (n > 0 ? `Bản ghi âm: ${n}` : 'Chưa có bản ghi âm'),

    // What a feature hears with
    auto: 'Tự động',
    thisComputer: 'Trên máy tính này',
    thisComputer__mac: 'Trên máy Mac này',
    openPage: (page: string) => `Mở “${page}”`,

    // Dictation
    moreDictation: 'Ngôn ngữ, nhận dạng, micrô, âm thanh, nhập văn bản',
    hearing: 'Thính giác',
    sound: 'Âm thanh',
    input: 'Nhập văn bản',

    // Meeting notes
    moreMeetings: 'Âm thanh máy tính, ngôn ngữ, micrô, kiểu ghi chú',
    moreMeetings__mac: 'Âm thanh máy Mac, ngôn ngữ, micrô, kiểu ghi chú',
    recent: 'Gần đây',
    all: (n: number) => `Tất cả ${n}`,
    fewer: 'Thu gọn',
    transcriptAndNotes: 'Bản ghi lời nói và ghi chú',

    // ScreenWave
    moreTouch: 'Ai được gọi, điện thoại, ghi chú cho ứng dụng',
    touchKey: 'Nhấn và nói việc cần làm.',
    change: 'Thay đổi',
    choose: 'Chọn',
    works: 'Cách hoạt động',
    touchHearing: 'Thính giác',
    touchHearingSub: 'Lệnh được nghe bằng chính thính giác dùng khi trò chuyện.',
    touchVoice: 'Giọng trả lời',
    touchVoiceSub: 'Chính là giọng Deevi dùng để trả lời.',
};

export default words;
