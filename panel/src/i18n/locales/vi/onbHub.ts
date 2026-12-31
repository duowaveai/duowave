// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const vi: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'laptop',
        weak: 'hơi yếu để tự chạy các mô hình',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Mỗi từ khóa trên loa dùng 8–14 MB RAM.',
    },
    mind: {
        why: {
            parakeet: 'hiểu 25 ngôn ngữ châu Âu và chạy nhanh trên máy tính này',
            parakeet__mac: 'hiểu 25 ngôn ngữ châu Âu và chạy nhanh trên máy Mac này',
            whisperTurbo: 'hiểu gần như mọi ngôn ngữ và chạy tốt trên máy tính này',
            whisperTurbo__mac: 'hiểu gần như mọi ngôn ngữ và chạy tốt trên máy Mac này',
            gigaam: 'hiểu tiếng Nga tốt nhất và tiết kiệm RAM',
            whisperSmall: 'nhẹ: không làm máy yếu quá tải',
            piper: 'nghe tự nhiên và chạy trên bộ vi xử lý',
            alba: 'ngôn ngữ này chưa có giọng riêng, tạm dùng giọng tiếng Anh',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} trong ${total} MB`,
    },
    more: {
        phoneTitle: 'Điện thoại',
        phoneLead: 'Bảng điều khiển và trò chuyện từ điện thoại. Hướng camera vào mã.',
        phoneQr: 'Hiện mã',
        phoneNext: 'Mã cho điện thoại',
        speakerTitle: 'Loa',
        speakerLead: 'Yandex Station nghe và trả lời trong phòng.',
        speakerMac: 'Mac sẽ xin quyền mạng cục bộ: DuoWave nhờ đó tìm thấy loa.',
        speakerRoot: 'Loa phải có root và SSH.',
        speakerGuide: 'Cách lấy root',
        speakerOpen: 'Tìm loa',
        speakerNext: 'Tìm loa',
        speakerDone: 'Đã kết nối',
        turboLead: 'Một mini-PC, Mac mini hoặc máy tính khác sẽ gánh phần việc nặng: giọng nói, mô hình và Agent.',
        turboOpen: 'Thêm Turbo',
        turboWait: 'Mã 6 chữ số của nó sẽ hiện ở đây. Đang chờ máy tính đó hỏi kết nối.',
        turboJoined: (name: string) => (name ? `“${name}” đã kết nối` : 'Turbo đã kết nối'),
        turboNext: 'Máy tính thứ hai',
        wordDownloads: (size: string) => `Tải xuống ${size}`,
        deviceTitle: 'Thiết bị DuoWave',
        deviceLead: 'Một chìa khóa nhỏ tròn có màn hình, nơi Deevi sinh sống: nó lắng nghe và trả lời. Còn nữa: đồng hồ, tai nghe và mọi thứ có micrô.',
        soon: 'Sắp có',
        again: 'Mở',
        done: 'Xong',
    },
    done: {
        dictationOff: 'tắt',
        notChosen: 'chưa chọn',
    },
};

export default vi;
