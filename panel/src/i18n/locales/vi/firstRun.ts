// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const words: PartialTranslation<typeof ru> = {
    title: (name: string) => `DuoWave đang chạy trên Loa “${name}”`,
    about: 'Loa tự trả lời, kể cả khi máy tính đang ngủ. Khi bật, máy tính này có thể hỗ trợ Loa: nhận diện giọng nói, đọc câu trả lời, nhận các công việc nặng, lưu bản sao cài đặt. Bạn có thể chuyển DuoWave sang máy tính sau: “Cài đặt” → trang của Loa → “Chọn hub khác”.',
    about__mac: 'Loa tự trả lời, kể cả khi máy Mac đang ngủ. Khi bật, máy Mac này có thể hỗ trợ Loa: nhận diện giọng nói, đọc câu trả lời, nhận các công việc nặng, lưu bản sao cài đặt. Bạn có thể chuyển DuoWave sang máy Mac sau: “Cài đặt” → trang của Loa → “Chọn hub khác”.',
    help: 'Máy tính làm Turbo cho Loa',
    help__mac: 'Máy Mac làm Turbo cho Loa',
    moreStations: (names: string) => `Thêm Loa có DuoWave: ${names}.`,
};

export default words;
