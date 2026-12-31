// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const vi: PartialTranslation<typeof ru> = {
    attention: 'Nên xem lại',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'không hoạt động',
    notChosen: 'chưa chọn',
    limit: 'giới hạn',
    look: 'cần xem lại',
    preparing: (percent: number | null) => (percent === null ? 'đang chuẩn bị' : `đang chuẩn bị, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Nơi nhận dạng giọng nói',
    whereVoice: 'Nơi phát giọng nói',
    whereModel: 'Nơi Mô hình suy nghĩ',
    whereAbout: 'Thiết bị đã chọn hoạt động khi đang kết nối. Khi không có, Ngôi nhà lấy thiết bị tiếp theo theo thứ tự.',
    whereHome: 'Do Ngôi nhà quyết định',
    whereHomeSub: 'Theo thứ tự các Turbo trong “Thiết bị”',
    whereNow: 'Đang hoạt động',
    whereAway: 'Không kết nối',
    // Voice
    // Agent
    // Connections
    nobody: 'Không có ai',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave chọn mô hình',
    modelPair: (fast: string, smart: string) => `Nhanh: ${fast}, thông minh: ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Chưa kết nối gì',
    connectedMore: (names: string, more: number) => `${names} và ${more} nữa`,
    // Devices
    // This computer
    launchAtLogin: 'Khởi động khi đăng nhập',
    launchAtLoginSub: 'DuoWave khởi động cùng máy tính và chạy ở chế độ nền.',
    launchAtLoginSub__mac: 'DuoWave khởi động cùng máy Mac và chạy ở chế độ nền.',
    keepAwake: 'Không cho máy tính ngủ',
    keepAwake__mac: 'Không cho máy Mac ngủ',
    keepAwakeSub: 'Agent hoàn thành Công việc trong khi bạn vắng mặt. Màn hình có thể tối đi.',
};

export default vi;
