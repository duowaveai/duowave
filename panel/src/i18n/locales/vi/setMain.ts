// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const vi: PartialTranslation<typeof ru> = {
    attention: 'Nên xem lại',
    hearing: 'Thính giác',
    whereHere: 'ở đây',
    whereHelper: 'Máy hỗ trợ',
    whereCloud: 'đám mây',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Giọng nói',
    and: 'và',
    // The state on the right
    works: 'đang hoạt động',
    broken: 'không hoạt động',
    notChosen: 'chưa chọn',
    limit: 'giới hạn',
    look: 'cần xem lại',
    preparing: (percent: number | null) => (percent === null ? 'đang chuẩn bị' : `đang chuẩn bị, ${percent}%`),
    off: 'đã tắt',
    starting: 'đang khởi động',
    downloading: (percent: number | null) => (percent === null ? 'đang tải xuống' : `đang tải xuống, ${percent}%`),
    stopping: 'đang dừng',
    failed: 'lỗi',
    paused: 'đang chờ “Thử lại”',
    notHere: 'không trên máy tính này',
    // Hearing
    hearHere: 'Nhận dạng giọng nói trên máy tính này',
    hearHereStation: 'Chính Loa nhận dạng giọng nói',
    hearBy: (name: string) => `“${name}” nhận dạng giọng nói`,
    hearCloud: (name: string) => (name ? `Giọng nói được nhận dạng trên đám mây, ${name}` : 'Giọng nói được nhận dạng trên đám mây'),
    hearYandex: 'Đám mây của Loa nhận dạng giọng nói',
    hearNone: 'Hiện không ai nhận dạng giọng nói',
    // Model
    whereHearing: 'Nơi nhận dạng giọng nói',
    whereVoice: 'Nơi phát giọng nói',
    whereModel: 'Nơi Mô hình suy nghĩ',
    whereAbout: 'Thiết bị đã chọn hoạt động khi đang kết nối. Khi không có, Ngôi nhà lấy thiết bị tiếp theo theo thứ tự.',
    whereHome: 'Do Ngôi nhà quyết định',
    whereHomeSub: 'Theo thứ tự các Turbo trong “Thiết bị”',
    whereNow: 'Đang hoạt động',
    whereAway: 'Không kết nối',
    modelAuto: (provider: string) => `${provider}, DuoWave tự chọn Mô hình nhanh và Mô hình thông minh`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, nhanh ${fast}, thông minh ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Nhanh ở ${fastProvider}, thông minh ở ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Từ Cài đặt khởi chạy: ${title}, ${model}`,
    modelNone: 'Chưa chọn Mô hình nào',
    // Voice
    speakHere: 'Đáp lời thành tiếng trên máy tính này',
    speakHereStation: 'Chính Loa đáp lời thành tiếng',
    speakBy: (name: string) => `“${name}” đáp lời thành tiếng`,
    speakCloud: (name: string) => (name ? `Giọng nói đến từ đám mây, ${name}` : 'Giọng nói đến từ đám mây'),
    speakAlice: 'Đáp lời bằng giọng của Loa',
    speakNone: 'Hiện không ai đáp lời thành tiếng',
    // Agent
    agentBox: 'Trong máy Linux riêng của nó trên máy tính này',
    agentElsewhere: 'Chưa có Agent tích hợp cho máy tính này. Bạn có thể kết nối Agent của riêng mình tại trang “Agent”.',
    // Connections
    connectedNone: 'Chưa kết nối gì',
    connectedMore: (names: string, more: number) => `${names} và ${more} nữa`,
    connectedCount: (n: number) => `đã kết nối ${n}`,
    connectedZero: 'không có',
    // Devices
    count: (n: number) => (['một', 'hai', 'ba', 'bốn'][n - 1] ?? String(n)),
    hears: 'nghe',
    thinks: 'suy nghĩ',
    speaks: 'nói',
    thisComputer: 'Máy tính này',
    offline: (n: number) => `mất kết nối: ${n}`,
    // This computer
    launchAtLogin: 'Khởi động khi đăng nhập',
    launchAtLoginSub: 'DuoWave khởi động cùng máy tính và chạy ở chế độ nền.',
    keepAwake: 'Không cho máy tính ngủ',
    keepAwakeSub: 'Agent hoàn thành Công việc trong khi bạn vắng mặt. Màn hình có thể tối đi.',
};

export default vi;
