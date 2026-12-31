// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Một' : n} ${plural(n, { one: 'công việc', other: 'công việc' })}`;

const vi: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} đang chờ bạn`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'một' : running) : things(running)} đang chạy`);
        return parts.length ? `${name}. ${parts.join(', ')}. Cài đặt nhanh` : `${name}. Cài đặt nhanh`;
    },
    waitingWord: (n: number) => (n === 1 ? 'đang chờ bạn' : 'đang chờ bạn'),
    runningWords: (n: number) => `${n} đang chạy`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Xem thêm',
    foldChanged: (n: number) => `Đã thay đổi: ${n}`,
    backTo: (label: string) => `Quay lại: ${label}`,
    close: 'Đóng',
    more: 'Thêm',
    page: {
        title: 'Bộ thành phần',
        lead: 'Mỗi phần được vẽ theo các bảng của canvas «Một giao diện DuoWave». Hãy đối chiếu với chúng.',
        buttons: 'Nút',
        dark: 'Lưu',
        plain: 'Hủy',
        outline: 'Chỉnh sửa',
        danger: 'Ngắt kết nối',
        busy: 'Đang lưu',
        switches: 'Công tắc và lựa chọn',
        rows: 'Các dòng',
        rowTitle: 'Thính giác',
        rowSub: 'Nhận diện giọng nói trên máy tính này',
        rowSub__mac: 'Nhận diện giọng nói trên máy Mac này',
        works: 'hoạt động',
        toggleTitle: 'Không để máy tính ngủ',
        toggleSub: 'Agent làm xong các công việc trong lúc bạn vắng mặt. Màn hình có thể tắt.',
        fields: 'Các trường',
        fieldLabel: 'Chữ ký tin nhắn',
        search: 'Tìm một Kết nối',
        cards: 'Các thẻ',
        cardTitle: 'Tin tức về Linux 6.18',
        cardSub: 'Agent đang đọc các nguồn: 4 trên 6',
        stop: 'Dừng',
        progress: 'Nguồn đã đọc',
        board: 'Bảng Dự án',
        boardPlan: [
            { text: 'Tìm chuyến bay thẳng buổi sáng', state: 'done' as const },
            { text: 'Một khách sạn yên tĩnh gần biển', state: 'working' as const },
            { text: 'Đặt bàn cho buổi tối đầu tiên', state: 'pending' as const },
            { text: 'Đặt và thanh toán', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Các cửa sổ',
        openWindow: 'Mở một cửa sổ',
        openConfirm: 'Hỏi',
        windowTitle: 'Telegram',
        windowAbout: 'đã kết nối',
        innerTitle: 'Viết cho ai',
        innerOpen: 'Mở cửa sổ từ cửa sổ',
        confirmTitle: 'Ngắt kết nối Telegram?',
        confirmText: 'DuoWave sẽ ngừng nhắn tin cho bạn và nhận Công việc từ đó. Bạn có thể kết nối lại bất cứ lúc nào.',
        chips: ['Bình thường', 'Ngắn hơn', 'Chi tiết hơn', 'Có đùa', 'Nghiêm khắc hơn'],
        segments: ['Màn hình chính', 'Danh sách', 'Danh mục'],
        filters: ['Tất cả', 'Trên Màn hình chính', 'Do bạn thực hiện'],
        chip: 'Tiện ích',
    },
};

export default vi;
