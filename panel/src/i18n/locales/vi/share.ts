// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const vi: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'liên kết của ứng dụng do quản trị viên cho phép',
    cannotAsk: 'Bảng điều khiển không thể hỏi',
    badSender: 'from: person hoặc app/<id>',
    cannotShare: 'Bảng điều khiển không thể hiện “Chia sẻ”',
    fileNotHouse: 'tệp phải là một địa chỉ trong thư mục của Ngôi nhà: files/…',
    nothingToSend: 'không có gì để gửi: cần address hoặc text',
    cannotRecord: 'Bảng điều khiển không thể ghi âm',
    folderNotHouse: 'thư mục phải là một địa chỉ trong thư mục của Ngôi nhà: files/…',
    recordCancelled: 'đã hủy ghi âm',
    recordBusy: 'đang có một bản ghi âm khác',
    draftNoShare: 'bản nháp không gửi được',
    draftNoFolder: 'bản nháp chưa có thư mục riêng',
    draftSettings: 'cài đặt của bản nháp được đổi trong xưởng',
    settingsAdminOnly: 'cài đặt của ứng dụng do quản trị viên đổi',
    title: 'Chia sẻ',
    textOnly: 'văn bản',
    fileNotReady: (why: string) => `Tệp chưa sẵn sàng: ${why}`,
    menuFailed: (why: string) => `Menu không mở được: ${why}`,
    savedToVideos: (name: string) => `Đã lưu vào “Video”: ${name}`,
    downloaded: 'Đã tải xuống',
    textCopied: 'Đã sao chép văn bản',
    copyRefused: 'Trình duyệt không cho sao chép. Hãy chọn văn bản và tự sao chép.',
    pageOpened: (title: string, fromApp: boolean) =>
        `Trang “${title}” đã mở ở tab mới: hãy chọn tệp ở đó ${fromApp ? 'từ “Video” hoặc mục tải xuống' : 'từ thư mục của bạn'}.`,
    sent: (title: string) => `Đã gửi: ${title}`,
    done: 'Xong',
    sendMenu: 'Gửi…',
    saveToVideos: 'Lưu vào “Video”',
    download: 'Tải xuống',
    copyText: 'Sao chép văn bản',
    sending: 'Đang gửi…',
    gatewaySendsTitle: 'DuoWave gửi',
    pagesTitle: 'Các nền tảng, bạn tự tải tệp lên',
    send: 'Gửi',
    openPage: 'Mở',
    recordTitle: 'Ghi âm bằng giọng của bạn',
    upTo: (seconds: number) => `tối đa ${seconds} giây`,
    saving: 'Đang lưu…',
    record: 'Ghi âm',
    stop: (seconds: number) => `Dừng · ${seconds} giây`,
    cancel: 'Hủy',
    micToApp: 'Bảng điều khiển mở micrô, cửa sổ của ứng dụng không bao giờ lấy được nó. Bản ghi âm sẽ vào thư mục của ứng dụng.',
    intoFolder: (name: string) => `Bản ghi âm sẽ vào “${name}”.`,
    asks: (title: string) => `“${title}” xin`,
    once: 'Trả lời một lần, sau đó không hỏi nữa. Bạn có thể đổi trong “Liên kết” của ứng dụng.',
    allowAll: 'Cho phép tất cả',
    notNow: 'Để sau',
    leavesHouseShort: 'rời khỏi nhà',
};

export default vi;
