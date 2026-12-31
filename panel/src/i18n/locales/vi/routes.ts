// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const vi: PartialTranslation<typeof ru> = {
    whoAnswers: 'Ai trả lời',
    pillOwn: 'của mình',
    pillOwnYandex: 'của mình + loa',
    pillYandex: 'Loa',
    pillYandexOwn: 'Loa + của mình',
    pillOff: 'tắt',
    noteOwn: 'chỉ code của chúng tôi trả lời',
    noteOwnYandex: 'của chúng tôi trước, phần không biết thì loa tiếp lời',
    noteYandex: 'giao hoàn toàn cho loa',
    noteOff: 'không ai: yêu cầu sẽ vào “Chưa hỗ trợ”',
    musicOwn: 'chỉ thư mục “Nhạc” của bạn và các ứng dụng nhạc',
    musicOwnYandex: 'thư mục “Nhạc” của bạn trước, bài nào không có thì loa phát',
    musicFolder: 'Thư mục “Nhạc”',
    musicEmpty: 'Còn trống. Hãy đặt bài hát của bạn vào đây',
    musicAlso: {
        mac: (name: string) => `Thư mục “Nhạc” trên máy Mac “${name}” cũng được phát`,
        computer: (name: string) => `Thư mục “Nhạc” trên máy tính “${name}” cũng được phát`,
    },
    waitingGateway: 'Đang chờ Hub…',
    search: 'Tìm kiếm',
    searchLabel: 'Tìm kiếm theo tính năng',
    changeSuffix: ', thay đổi',
    served: (mine: number, yandex: number) => `bởi chúng tôi ${mine}, bởi loa ${yandex}`,
    noRequests: 'chưa có yêu cầu nào',
    noOwnImplementation: 'chưa có bản triển khai riêng',
    nothingFound: 'Không tìm thấy gì.',
    relayNote: 'Hiện đang là chế độ “Loa”: điều này có tác dụng trong “Loa + AI của bạn” và “AI của bạn”. ',
    ownNote: 'Hiện đang là “AI của bạn”: các bước “Loa” bị bỏ qua, còn trong “Loa + AI của bạn” chúng hoạt động như cũ. ',
    mayEditNote: 'Nhấn vào một dòng để chọn ai trả lời. Lựa chọn có tác dụng ngay, không cần khởi động lại. ',
    adminOnlyNote: 'Chỉ chủ nhà mới được chọn ai trả lời. ',
    envDefault: 'ROUTES trong .env vẫn là mặc định cho cơ sở dữ liệu mới.',
    envChanged: ' Hiện đang áp dụng các thay đổi từ Bảng điều khiển. ',
    envIsDefault: ' Hiện đang áp dụng mặc định. ',
    count: (n: number) => `${n} ${plural(n, { one: 'tính năng', other: 'tính năng' })}.`,
    sheetLabel: (title: string) => `Ai trả lời: ${title}`,
    close: 'Đóng',
    withoutYandexInOwn: 'Loa không trả lời trong “AI của bạn”.',
    willBecome: (to: string, from: string) => `Sẽ thành “${to}” thay vì “${from}”`,
    applying: 'Đang áp dụng…',
    apply: 'Áp dụng',
    cancel: 'Hủy',
    adminOnly: 'Chỉ chủ nhà mới được chọn ai trả lời.',
};

export default vi;
