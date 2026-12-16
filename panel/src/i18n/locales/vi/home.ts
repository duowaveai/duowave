// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const vi: PartialTranslation<typeof ru> = {
    modeRelay: 'Loa',
    modeGateway: 'Loa + AI của bạn',
    modeOwn: 'AI của bạn',
    modeUnavailable: 'Hiện chưa thể bật chế độ này ở đây.',
    modeGroup: 'Ai trả lời',
    switching: 'Đang chuyển — Loa sẽ kết nối lại trong vài giây…',
    reconnecting: 'Loa đang kết nối lại ở chế độ mới…',
    collapse: 'thu gọn',
    more: 'chi tiết',
    adminSwitches: ' Do quản trị viên chuyển.',
    yandexEar: 'Tai nghe đám mây của Loa',
    yandexEarNote: 'Khi không có tai nghe riêng, đám mây của Loa sẽ nhận diện câu hỏi và AI của bạn trả lời. Khi đó giọng nói sẽ được gửi lên đám mây của Loa.',
    autoNow: (mode, reason, since, from) => `Hiện là “${mode}”: ${reason} từ ${since}. Tôi sẽ quay lại “${from}” khi có lại.`,
    stayIn: (mode) => `Ở lại “${mode}”`,
    warnTitle: 'Đang chọn giọng của Loa — sẽ không phát được nếu thiếu đám mây của Loa',
    warnText: 'Ở chế độ “AI của bạn”, giọng của chúng tôi sẽ nói thay thế (hoặc Loa sẽ im lặng nếu không có máy chủ giọng nói riêng). Hãy chọn giọng của riêng bạn — hoặc tiếp tục như vậy.',
    pickOwnVoice: 'Chọn giọng của riêng bạn',
    proceed: 'Tiếp tục',
    cancel: 'Hủy',
    whoAnswered: 'Ai đã trả lời bao nhiêu',
    relayObserves: 'Chế độ “Loa”: Loa trả lời, DuoWave chỉ quan sát.',
    warmingUp: 'DuoWave đang khởi động — mục này sẽ hiện trong giây lát.',
    legendOwn: 'riêng',
    legendYandex: 'Loa',
    legendOff: 'tắt',
    capabilities: (n) => `${n} ${plural(n, { one: 'khả năng', other: 'khả năng' })}`,
    sayToStation: 'Nói gì đó với Loa — ai đã trả lời sẽ hiện ở đây.',
    servedSince: (own, yandex) => `đã phục vụ từ lúc bật: bởi chúng tôi — ${own} · bởi Loa — ${yandex}`,
    couldNot: (n) => ` · không xử lý được — ${n}`,
    recentRequests: 'Các yêu cầu gần đây',
    conversationHistory: 'Lịch sử hội thoại',
    notYet: 'Chưa hỗ trợ',
    allCount: (n) => `Tất cả ${n}`,
    quoted: (text) => `“${text}”`,
};

export default vi;
