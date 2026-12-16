// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'đoạn', other: 'đoạn' });

const words: PartialTranslation<typeof ru> = {
    reading: 'Đang đọc các cuộc họp',
    notHere: 'Các cuộc họp được ghi âm trong Ứng dụng DuoWave trên máy tính này.',

    recordSection: 'Ghi âm',
    start: 'Bắt đầu ghi âm',
    startSub: 'Micrô của bạn và âm thanh máy tính, tức là những người khác trong cuộc gọi, đều được ghi âm. Bản ghi lời nói xuất hiện ngay trong lúc ghi.',
    startSubMic: 'Micrô của bạn được ghi âm. Bản ghi lời nói xuất hiện ngay trong lúc ghi.',
    stop: 'Dừng',
    recording: 'Đang ghi âm',
    microphone: (name: string) => `Micrô: ${name}`,
    fellBack: 'Micrô đã chọn không có, micrô tự động đang lắng nghe.',
    withSystem: 'Âm thanh máy tính cũng được ghi âm.',
    withoutSystem: 'Âm thanh máy tính không được ghi âm, chỉ có micrô.',
    finishing: (left: number) => (left > 0 ? `Đang hoàn tất bản ghi lời nói: còn ${left} ${pieces(left)}.` : 'Đang lưu cuộc họp.'),
    waitingWords: 'Các từ sẽ hiện ở đây ngay khi được nhận dạng.',
    missed: (n: number) => `${n} ${pieces(n)} không nhận dạng được. Âm thanh của chúng vẫn có trong bản ghi.`,
    micStopped: (problem: string) => `Micrô ngừng lắng nghe: ${problem}`,
    systemStopped: (problem: string) => `Âm thanh máy tính ngừng được ghi âm: ${problem}`,
    savingFailed: (problem: string) => `Bản ghi không được lưu vào ổ đĩa: ${problem}`,
    you: 'Bạn',
    others: 'Người khác',

    settingsSection: 'Cách ghi âm',
    systemSound: 'Âm thanh máy tính',
    systemSoundSub: 'Giọng nói của những người khác trong Zoom, Meet, Telegram và các cuộc gọi khác. Không có nó thì chỉ micrô của bạn được ghi âm.',
    systemSoundMac: 'Mac ghi được âm thanh của mình từ macOS 14.6. Trên máy Mac này chỉ micrô được ghi âm.',
    systemSoundLinux: 'Trên Linux, âm thanh máy tính chưa được ghi âm. Chỉ micrô được ghi âm.',
    systemSoundNo: 'Máy tính này không thể ghi âm thanh của chính nó. Chỉ micrô được ghi âm.',
    systemSoundAsk: 'Lần đầu tiên, macOS sẽ xin quyền ghi âm thanh máy tính.',
    languageTitle: 'Ngôn ngữ cuộc họp',
    languageSub: 'Ngôn ngữ mọi người nói. Ghi chú cũng được viết bằng ngôn ngữ đó.',
    hearingTitle: 'Bộ nhận dạng',
    hearingNote: 'Âm thanh chỉ được gửi lên đám mây khi bạn chọn đám mây.',
    micTitle: 'Micrô',

    notesSection: 'Ghi chú',
    templateTitle: 'Kiểu ghi chú',
    templateSub: 'Cách Mức Độ Suy Luận sắp xếp cuộc họp: đã bàn gì, đã quyết gì, ai làm gì.',
    templates: {
        standard_meeting: 'Cuộc họp thường',
        daily_standup: 'Họp đứng hằng ngày',
        project_sync: 'Đồng bộ dự án',
        retrospective: 'Nhìn lại',
        client_call: 'Gọi cho khách hàng',
    },
    notesAtEnd: 'Ghi chú ngay sau cuộc họp',
    notesAtEndSub: 'Nếu không, bạn tạo ghi chú bằng “Tạo ghi chú” ở cuộc họp.',
    writer: (model: string) => `Mức Độ Suy Luận viết ghi chú: ${model}.`,
    writerAny: 'Mức Độ Suy Luận viết ghi chú.',
    writerCloud: 'Đây là Mô hình đám mây: bản ghi lời nói được gửi đến nó để viết ghi chú.',
    writerNone: 'Mức Độ Suy Luận viết ghi chú, nhưng chưa được thiết lập.',
    openModel: 'Mở “Mô hình”',

    listSection: 'Các cuộc họp đã ghi',
    listEmpty: 'Chưa có cuộc họp nào. Bắt đầu ghi âm khi có cuộc gọi.',
    untitled: (when: string) => `Cuộc họp ${when}`,
    minutes: (n: number) => `${n} phút`,
    stateCut: 'Bị ngắt',
    stateRecording: 'Đang ghi',
    notesChip: 'Ghi chú',
    writingChip: 'Đang viết ghi chú',
    kept: 'Âm thanh, bản ghi lời nói và ghi chú được lưu trên máy tính này, trong thư mục dữ liệu của DuoWave.',

    back: 'Các cuộc họp',
    notFound: 'Không có cuộc họp này.',
    cut: 'Bản ghi bị ngắt: Ứng dụng đã đóng trước khi kết thúc. Mọi thứ đến điểm lưu cuối cùng vẫn được giữ lại.',
    makeNotes: 'Tạo ghi chú',
    remakeNotes: 'Tạo lại',
    writingNotes: 'Đang viết ghi chú…',
    noNotes: 'Chưa có ghi chú.',
    notesFailed: (problem: string) => `Tạo ghi chú không thành công: ${problem}`,
    copyNotes: 'Sao chép',
    copied: 'Đã sao chép',
    transcript: 'Bản ghi lời nói',
    transcriptEmpty: 'Cuộc họp không có từ nào.',
    reveal: (mac: boolean) => (mac ? 'Hiện trong Finder' : 'Hiện trong thư mục'),
    remove: 'Xóa cuộc họp',
    removeTitle: 'Xóa cuộc họp?',
    removeText: 'Âm thanh, bản ghi lời nói và ghi chú sẽ bị xóa khỏi máy tính này. Không thể khôi phục lại.',
    removeYes: 'Xóa',
};

export default words;
