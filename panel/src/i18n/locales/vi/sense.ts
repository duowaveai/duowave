// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const words: PartialTranslation<typeof ru> = {
    reading: 'Đang đọc…',
    // «How it learns»
    learnTitle: 'Cách nó học',
    learn: 'Học vào ban đêm',
    learnAbout:
        'Ban đêm, giấc ngủ sẽ tìm trong nhật ký sự kiện nơi bạn đã sửa Sense hoặc cửa sổ hội thoại, và tìm ra các ví dụ cùng các lần dịch ngưỡng — theo luật đơn giản, không dùng mô hình. Bạn có thể khởi động một đêm ngay trong Bộ nhớ → Giấc ngủ.',
    learnOff: 'Tắt: Sense quyết định như trong mã.',
    apply: 'Tự áp dụng',
    applyAbout: 'Những gì tìm được trong đêm được dùng ngay, và có thể gỡ bỏ ở đây. Tắt — mỗi cái chờ “Chấp nhận”.',
    onlySee: 'Chỉ người có quyền đổi cài đặt mới đổi được mục này.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Chờ quyết định · ${n}`,
    waitingAbout: 'Khi chưa được chấp nhận, Sense sẽ không dùng nó.',
    accept: 'Chấp nhận',
    reject: 'Từ chối',
    acceptAll: 'Chấp nhận tất cả',
    rejectAll: 'Từ chối tất cả',
    // «In use»
    inUseTitle: 'Đang dùng',
    noneInUse: 'Chưa có gì: Sense quyết định như trong mã.',
    remove: 'Gỡ bỏ',
    reset: 'Trả về như cũ',
    resetTitle: 'Trả về như cũ?',
    resetText:
        'Tất cả ví dụ và các lần dịch ngưỡng đang dùng sẽ bị gỡ, và Sense lại quyết định như trong mã. Những gì đang chờ quyết định vẫn được giữ.',
    resetOk: 'Trả về',
    // An example
    forSense: 'Sense',
    forWindow: 'Cửa sổ hội thoại',
    rights: {
        self: 'tự trả lời',
        new: 'một công việc mới cho Agent',
        work: 'vào Công việc mà nó nói tới',
        take: 'nói với Ngôi nhà: nhận đi',
    },
    whys: {
        undone: 'công việc bị dừng ngay',
        moved: 'lời nói đã được chuyển sang Công việc khác',
        gave_away: 'người dùng tự giao công việc đi',
        asked_agent: 'đã hỏi Agent',
        again: 'nói lại kèm Từ khóa đánh thức',
    },
    // Thresholds
    thresholdsTitle: 'Ngưỡng',
    thresholdsAbout:
        'Mỗi đêm dịch ngưỡng tối đa 0,05, và chỉ sau 20 quyết định kể từ lần dịch trước: chọn sai phía trên ngưỡng sẽ nâng nó lên, câu trả lời “tự” được sửa ngay dưới ngưỡng sẽ hạ nó xuống.',
    keys: {
        agent: 'Giao cho Agent',
        small: (lang: string) => `Mô hình nhỏ · ${lang}`,
        seat: (lang: string) => `Chỗ của Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'Sense phải chắc chắn đến mức nào để tự giao công việc cho Agent.',
        small: 'Mô hình nhỏ phải chắc chắn đến mức nào để câu trả lời của nó được giữ.',
        seat: 'Mô hình ở chỗ của Sense phải chắc chắn đến mức nào để câu trả lời của nó được giữ.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · trong mã ${code}` : `${now}, như trong mã`),
    bounds: (min: string, max: string) => `từ ${min} đến ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `sai phía trên ngưỡng: ${wrong}, được sửa phía dưới: ${missed}, quyết định: ${decisions}`,
    removeMove: (then: string) => `Gỡ bỏ — quay về ${then}`,
    // «Last 7 days»
    weekTitle: '7 ngày qua',
    weekAbout: 'Từ nhật ký sự kiện.',
    picks: 'Lời nói đi đâu',
    by: {
        sense: 'Sense',
        face: 'Người dùng',
        reader: 'Đọc câu nói',
        rules: 'Luật',
    },
    decisions: 'Quyết định của Sense',
    corrections: 'Lần sửa',
    moved: 'Lời nói đã chuyển',
    receipts: 'Nói “xong rồi” mà không có gì làm bằng chứng',
    offers: 'Đề nghị giao cho Agent',
    offersLine: (yes: number, no: number, late: number) => `có ${yes} · không ${no} · muộn ${late}`,
    window: 'Cửa sổ hội thoại',
    windowLine: (taken: number, dropped: number, missed: number) => `đã nhận ${taken} · không nhận ${dropped} · nhận nhầm ${missed}`,
};

export default words;
