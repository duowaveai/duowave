// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const vi: PartialTranslation<typeof ru> = {
    save: 'Lưu',
    cancel: 'Hủy',
    close: 'Đóng',
    delete: 'Xóa',
    remove: 'Gỡ bỏ',
    add: 'Thêm',
    edit: 'Sửa',
    retry: 'Thử lại',
    back: 'Quay lại',
    next: 'Tiếp',
    done: 'Xong',
    yes: 'Có',
    no: 'Không',
    ok: 'OK',
    on: 'Bật',
    off: 'Tắt',
    enable: 'Bật',
    disable: 'Tắt',
    loading: 'Đang tải…',
    wait: 'Chờ một chút…',
    saved: 'Đã lưu',
    error: 'Lỗi',
    errorCode: (status: number) => `Lỗi ${status}`,
    gatewayUnavailable: 'Không kết nối được với Hub — vui lòng thử lại.',
    notFromGateway: 'Tệp không đến từ Hub',
    stationAnswersAgain: 'Loa đang trả lời lại — vui lòng thử lại.',
    more: 'Thêm nữa',
    show: 'Hiện',
    hide: 'Ẩn',
    open: 'Mở',
    copy: 'Sao chép',
    copied: 'Đã sao chép',
    search: 'Tìm kiếm',
    nothingFound: 'Không tìm thấy gì',
    language: 'Ngôn ngữ',
    minutes: (n: number) => `${n} ${plural(n, { one: 'phút', other: 'phút' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'giây', other: 'giây' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'giờ', other: 'giờ' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'ngày', other: 'ngày' })}`,
};

export default vi;
