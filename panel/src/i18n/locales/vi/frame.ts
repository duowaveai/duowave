// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const words: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Cửa sổ: ứng dụng đã bị lỗi',
    appCrashed: 'Cửa sổ của ứng dụng đã bị lỗi:',
    moduleNotHere: 'mô-đun không thuộc Hub này',
    noPlugin: 'mô-đun không xuất plugin: export default definePlugin({…})',
    noPart: (part: string) => `ứng dụng không có “${part}”`,
    failed: 'không thành công',
    noTask: 'không có tác vụ',
    midiTooBig: 'Tệp vượt quá 256 KB — đây không phải giai điệu đơn giản.',
    probeSilent: (id: string) => `cửa sổ của ứng dụng ${id} không phản hồi`,
    frameTitle: (id: string) => `Cửa sổ của ứng dụng ${id}`,
    reloadedItself: 'cửa sổ tự tải lại — đã đóng',
    notAFile: 'không phải tệp',
    asks: (id: string, title: string) => `“${id}” hỏi: ${title}`,
    didNotOpen: 'Cửa sổ không mở được:',
    tileFailed: 'Không mở được',
};

export default words;
