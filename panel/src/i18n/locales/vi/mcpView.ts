// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const vi: PartialTranslation<typeof ru> = {
    closed: 'Đã đóng cửa sổ',
    stopped: 'Cửa sổ gửi quá nhiều lần nên đã bị dừng.',
    failed: (why: string) => `Cửa sổ không mở được. ${why}`,
    fullscreen: 'Toàn màn hình',
    inline: 'Thoát toàn màn hình',
    close: 'Đóng cửa sổ',
    frameTitle: (tool: string, server: string) => `Cửa sổ “${tool}”, máy chủ “${server}”`,
    asked: (list: string) => `Cửa sổ cần thêm địa chỉ: ${list}. Bạn có thể cho phép trong “Kết nối”.`,
    callTitle: 'Cửa sổ yêu cầu chạy một công cụ',
    callOk: 'Chạy',
    messageTitle: 'Cửa sổ muốn gửi nội dung vào cuộc trò chuyện',
    messageOk: 'Gửi',
    linkTitle: 'Mở liên kết?',
    linkText: (server: string, url: string) => `Cửa sổ “${server}” mở ${url}`,
    linkOk: 'Mở',
    declined: 'Người dùng không đồng ý.',
    appFrameTitle: (title: string) => `Cửa sổ “${title}”`,
    appFailed: (why: string) => `Cửa sổ không mở được: ${why}`,
    appNoResources: 'Cửa sổ ứng dụng không đọc được tài nguyên. Hãy lấy dữ liệu bằng hàm của ứng dụng.',
    appFileTooBig: 'Hình ảnh quá lớn cho cửa sổ.',
};

export default vi;
