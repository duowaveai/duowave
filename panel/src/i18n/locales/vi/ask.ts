// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const vi: PartialTranslation<typeof ru> = {
    title: 'Hỏi AI',
    aboutStation: 'Cùng Mô hình và công cụ như Loa, chỉ khác là không cần Loa.',
    aboutComputer: 'Cùng cuộc trò chuyện như bằng Giọng nói, chỉ khác là bằng chữ và với mọi máy chủ đã kết nối.',
    metaModel: 'mô hình',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · công cụ MCP: ${tools}`,
    unreachable: 'DuoWave không trả lời. Thử lại nhé.',
    questionLabel: 'Câu hỏi',
    placeholder: 'Ví dụ: hôm nay chúng ta có gì trong Todoist?',
    ask: 'Hỏi',
    restart: 'Bắt đầu lại',
    introStation:
        'Hỏi điều bạn sẽ hỏi Loa: Mô hình trả lời bằng chữ và nếu cần sẽ gọi công cụ của các máy chủ đã kết nối. Lệnh cho chính Loa thì không chạy ở đây.',
    introComputer:
        'Hỏi điều bạn sẽ hỏi bằng Giọng nói: Mô hình trả lời bằng chữ và nếu cần sẽ gọi công cụ của các máy chủ đã kết nối. Đây là cùng cuộc trò chuyện như với nút “Nói”.',
    firstWord: (seconds: string) => `Từ đầu tiên sau ${seconds} giây`,
    outsideText: 'văn bản từ internet',
    waitingServer: 'Đang chờ máy chủ',

    sheet: {
        allow: 'Cho phép',
        decline: 'Từ chối',
        open: 'Mở',
        keep: 'Lưu vào Tài liệu',
        details: 'Chi tiết',
        fewer: 'Ẩn chi tiết',
        always: 'Luôn cho phép',
        alwaysNote: 'Bước như vậy sẽ không hỏi lại nữa.',
        savedHere: 'Đã lưu trên máy tính này',
        savedHere__mac: 'Đã lưu trên máy Mac này',
        allowed: 'Đã cho phép',
        declined: 'Đã từ chối',
        failed: 'Không thành công',
        noAnswer: 'Không có câu trả lời',
        later: 'Để sau',
        putOff: 'Đã hoãn',
        unfold: (head: string) => `Mở rộng: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Bạn có thể cho phép việc này ở nhà, trong cửa sổ DuoWave.',
        tapOnly: 'Chỉ bằng cách chạm',
        working: 'Đang gửi câu trả lời…',
    },
};

export default vi;
