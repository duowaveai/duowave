// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const words: PartialTranslation<typeof ru> = {
    keepNone: 'Không giữ',
    keepWeek: 'Một tuần',
    keepMonth: 'Một tháng',
    keepYear: 'Một năm',
    keepDays: (days: number) => `${days} ngày`,
    noSessions: 'Hub không trả về phiên nào. Hãy thử lại sau.',

    stationTitle: 'Loa',
    disconnected: (ago: string) => `mất kết nối ${ago}`,
    connected: (ago: string) => `đã kết nối ${ago}`,
    firmware: 'phần mềm firm',
    events: 'sự kiện',
    canSpeak: 'có thể nói',
    yandexOn: 'Đám mây của Loa đã kết nối',
    yandexOff: 'Không có đám mây của Loa',

    noWords: 'Không có từ nào',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` lúc ${time}`,
    noSteps: 'Không có bước nào: yêu cầu kết thúc trước khi bắt đầu.',

    keepLabel: 'Giữ nhật ký',
    keepAria: 'Giữ nhật ký yêu cầu trong bao lâu',
    deleteAllNow: 'Toàn bộ nhật ký yêu cầu sẽ bị xóa ngay bây giờ.',
    deleteOlderNow: (days: number) => `Các yêu cầu cũ hơn ${days} ngày sẽ bị xóa ngay bây giờ.`,
    delete: 'Xóa',

    requests: 'Yêu cầu',
    notKept: 'không giữ',
    keptFor: (days: number) => `giữ trong ${days} ngày`,
    emptyStation: 'Chưa có gì. Hãy hỏi Loa, và yêu cầu sẽ hiện ở đây khi nó trả lời.',
    emptyComputer: 'Chưa có gì. Nhấn “Nói” và hỏi, yêu cầu sẽ hiện ở đây khi DuoWave trả lời.',
    loading: 'Đang tải…',
    more: 'Thêm',

    noRightStation: 'Những gì nói với Loa chỉ hiển thị với người được quản trị viên cấp quyền xem nhật ký.',
    noRightComputer: 'Những gì nói với DuoWave chỉ hiển thị với người được quản trị viên cấp quyền xem nhật ký.',
    unsupported: 'Chưa hỗ trợ',
    unsupportedEmpty: 'Trống: mọi yêu cầu đều đã được ai đó xử lý.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `bằng từ “${name ?? '…'}”` : activator === 'button' ? 'bằng nút' : activator === 'answer' ? 'câu trả lời cho một câu hỏi' : 'gõ chữ',
    firstWord: (time: string) => `từ đầu tiên sau ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `token ${input} → ${output}${cached ? `, ${cached} từ bộ nhớ đệm` : ''}${rounds > 1 ? `, ${rounds} vòng` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Suy nghĩ',
    thinkingCard: (tokens: string, n: number) => `thẻ ${tokens} ${plural(n, { one: 'token', other: 'token' })}`,
    thinkingFast: (step: string) => `đường nhanh: ${step}`,
    thinkingOpened: (groups: string) => `đã mở: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'vòng', other: 'vòng' })}`,
    thinkingFirstWord: (time: string) => `từ đầu tiên ${time}`,
    thinkingShadow: {
        hit: 'thẻ trong bóng: sẽ đủ',
        miss: 'thẻ trong bóng: sẽ không đủ',
        none: 'thẻ trong bóng: không cần công cụ',
    },
    thinkingWaits: (n: number) => `chờ: ${n}`,
    thinkingNext: {
        cut: 'bị ngắt lời',
        repeated: 'nhắc lại',
        not_that: 'không phải',
        answered: 'đã trả lời câu hỏi',
    },
    thinkingGroups: {
        weather: 'thời tiết',
        news: 'tin tức',
        calendar: 'lịch',
        timers: 'hẹn giờ',
        alarms: 'báo thức',
        memory: 'bộ nhớ',
        works: 'công việc',
        music: 'nhạc',
        radio: 'radio',
        sound: 'âm thanh',
    },
};

export default words;
