// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const vi: PartialTranslation<typeof ru> = {
    viewerLabel: 'Xem',
    close: 'Đóng',
    previous: 'Quay lại',
    next: 'Tiếp',
    counter: (n: number, of: number) => `${n} trên ${of}`,
    fullscreen: 'Toàn màn hình',
    share: 'Chia sẻ',
    original: 'Tải bản gốc',
    opening: 'Đang mở…',
    notShown: 'Trình duyệt không hiển thị tệp này, nhưng bạn có thể tải xuống.',
    notPlayed: 'Trình duyệt không phát tệp này, nhưng bạn có thể tải xuống.',
    failed: 'không mở được',
    noViewer: 'trình xem của Bảng điều khiển không có ở đây',
    nothing: 'không có gì để xem',
    ownPath: 'cần đường dẫn tới tệp trong thư mục của chính nó, ví dụ episodes/01.mp4',
    draftNoFolder: 'bản nháp chưa có thư mục riêng',
    model3d: 'Mô hình 3D',
    model3dHint: 'Xoay bằng ngón tay hoặc chuột, thu phóng bằng hai ngón tay hoặc con lăn',
    model3dLoading: 'Đang tải mô hình…',
    model3dFailed: 'Không mở được mô hình',
    model3dTooBig: 'Mô hình trên 20 MB: không thể xoay ở đây',
    model3dNoGl: '3D không hiển thị được ở đây',
    model3dFile: 'Đây là tệp để in hoặc dùng chương trình 3D khác: bạn có thể tải xuống.',
};

export default vi;
