// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Đánh dấu',
    ready: 'Xong',
    title: 'Dấu',
    startOn: (title) => `Đánh dấu trong “${title}”`,
    empty: 'Chỉ một chỗ trong tệp và viết cần làm gì với nó. Các dấu sẽ tập hợp ở đây.',
    none: 'Chưa có dấu nào.',
    waiting: 'Chưa gửi',
    sent: 'Đã gửi',
    count: (count) => `${count} ${plural(count, { other: 'dấu' })}`,
    inFiles: (count) => `trong ${count} ${plural(count, { other: 'tệp' })}`,
    send: 'Gửi',
    sendAll: 'Gửi tất cả',
    toList: 'Thêm vào danh sách',
    drop: (n) => `Bỏ dấu ${n}`,
    more: (count) => `Thêm ${count}`,

    // The place.
    mark: (n, words) => (words ? `Dấu ${n}: ${words}` : `Dấu ${n}`),
    fresh: 'Dấu mới',
    page: (page) => `Trang ${page}`,
    cell: (cell) => `ô ${cell}`,
    cells: (from, to) => `các ô ${from}–${to}`,
    part: 'Một phần của trang',
    whole: 'Cả tệp',
    all: 'Cả tệp',
    answerOf: (n) => `Câu trả lời cho câu hỏi ${n}`,
    secondOrWhole: 'Giây này hoặc cả tệp',
    unpick: 'Bỏ chỗ đã chọn',

    // The line.
    show: {
        picture: 'Chạm vào chỗ trên ảnh',
        first: 'Chạm vào chỗ trên trang',
        pdf: 'Chạm vào chỗ trên trang',
        page: 'Chạm vào chỗ trên trang',
        text: 'Chọn từ hoặc đoạn văn',
        markdown: 'Chọn từ hoặc đoạn văn',
        document: 'Chọn từ hoặc đoạn văn',
        message: 'Chọn từ hoặc đoạn văn',
        table: 'Chạm vào một ô',
        film: 'Chạm vào khung hình hoặc viết',
        sound: 'Kéo dọc thanh thời gian',
    },
    here: 'Sửa gì ở đây?',
    toWhole: 'Làm gì với cả tệp?',
    change: 'Sửa dấu',
    answer: 'Câu trả lời của bạn',
    noRoom: {
        many: 'Mỗi lần gửi tối đa 50 dấu. Hãy gửi những dấu này rồi bắt đầu danh sách mới.',
        long: 'Quá dài cho một dấu, tối đa 1000 ký tự.',
        all: 'Các dấu đã có quá nhiều chữ. Hãy gửi những dấu này rồi bắt đầu danh sách mới.',
    },

    // The track of a film or a sound.
    play: 'Phát',
    pause: 'Tạm dừng',
    track: 'Thời gian',

    // The task that makes them.
    doing: 'Đang sửa',

    // What became of it.
    states: { wait: 'Đang chờ', done: 'Đã xong', asks: 'Cần câu trả lời', left: 'Chưa làm', said: 'Đã trả lời trong trò chuyện' },
    was: 'Trước',
    became: 'Sau',
    compare: 'So sánh các phiên bản',
};

export default words;
