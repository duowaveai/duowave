// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const vi: PartialTranslation<typeof ru> = {
    pageVoice: 'Giọng nói',
    pageVoiceSub: 'Ai nói, mô hình, giọng nói của bạn',
    pageHearing: 'Thính giác',
    pageHearingSub: 'Ai nghe, mô hình, từ khóa',

    waitTitle: 'Giọng nói đang chờ',
    waitPill: (name: string) => `${name} đang chờ bạn quyết định`,
    waitPillFailed: (name: string) => `${name}: giọng nói không khởi động được`,
    waitPillModel: (name: string, model: string) => `${name}: đang cài ${model}`,
    waitPillAnyModel: (name: string) => `${name}: đang cài mô hình giọng nói`,
    waitPillBackup: (name: string) => `${name}: đang cài giọng dự phòng`,
    backupCant: (name: string) => `Giọng nói của ${name} không chạy được trên máy tính này.`,
    backupCant__mac: (name: string) => `Giọng nói của ${name} không chạy được trên máy Mac này.`,
    backupInstall: (name: string, voice: string) => `Đang cài giọng dự phòng ${voice}. Ở đây ${name} sẽ nói bằng giọng đó.`,
    backupChip: (name: string) => `${name} · giọng dự phòng`,
    waitPillFile: (name: string) => `${name}: đang tải giọng nói`,
    waitPillImprint: (name: string) => `${name}: đang lấy giọng nói`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Một giọng nói đang chờ bạn quyết định',
    waitOn: (computer: string) => `trên “${computer}”`,
    waitMeanwhile: 'Cho đến khi bạn trả lời, giọng cũ vẫn nói.',
    waitLater: 'Quyết định sau',
    waitAdminOnly: 'Chỉ chủ nhà mới trả lời được.',

    modelTitle: (name: string) => `Mô hình giọng nói của “${name}”`,
    modelSub: (computer: string) => `Phát trên “${computer}”`,
    modelNow: (engine: string, state: string) => `Hiện là ${engine}, ${state}`,
    modelApply: (engine: string) => `Chuyển sang ${engine}`,
    modelApplied: 'Đã lưu lựa chọn: mô hình sẽ được cài trên máy tính và giọng nói tự chuyển.',
    modelAway: 'Máy tính có giọng nói đang ngoại tuyến. Bạn có thể chọn mô hình khi máy trở lại.',
    modelNone: 'Máy tính không có mô hình nào để giọng này phát được, nên giọng dự phòng sẽ nói.',
    modelNoRoom: (list: string, free: string) => `Các mục này không đủ chỗ trên ổ đĩa: ${list}. Còn trống ${free} GB.`,
    ownHereOnly: 'Giọng nói riêng được ghi trên máy tính Turbo. Hãy mở DuoWave trên máy đó: “Cài đặt” → “Deevi”.',

    ownRowSub: 'Giọng nói từ bản ghi của bạn',
    ownCount: (n: number) => `Số giọng đã lấy: ${n}`,
    ownCreate: 'Tạo giọng nói của bạn',

    computerVoices: 'Giọng nói của máy tính',
    computerHearing: 'Thính giác của máy tính',

    wordTitle: 'Từ khóa đánh thức',
    wordsTitle: 'Các từ',
    wordIs: (word: string) => `Phản hồi khi nghe “${word}”.`,
    wordDefault: (word: string) => `Phản hồi khi nghe “${word}”, như mặc định.`,
    wordAbout: 'Từ khóa riêng đi kèm với nhân vật. Chưa có từ nào, bạn có thể tìm trong danh mục.',
    wordAboutMany: 'Chỉ nghe một từ: bật từ khác thì từ cũ sẽ tắt. Từ đang tắt không chiếm bộ nhớ của Loa.',
    wordAliceOnly: (word: string) => `Chỉ “${word}”`,
    wordListening: 'Đang nghe',
    wordOff: 'Tắt',
    wordTurnOn: 'Bật',
    wordTurnOff: 'Tắt',
    wordFind: 'Tìm từ khóa',
    wordRemoveAll: 'Xóa tất cả các từ',
    wordRemoveAllTitle: 'Xóa tất cả các từ?',
    wordRemoveAllText: 'Các từ sẽ bị xóa khỏi Loa, giải phóng bộ nhớ và dung lượng. Loa sẽ phản hồi với từ khóa riêng của nó. Bạn có thể khôi phục các từ từ danh mục.',
    wordOpen: 'Chọn nhân vật',

    briefTitle: 'Giọng nói và thính giác',
    briefVoice: 'Giọng nói',
    briefHearing: 'Thính giác',
    briefVoiceAbout: 'Ai nói, mô hình, giọng nói của bạn',
    briefHearingAbout: 'Mô hình nhận dạng',

    onbOwnTitle: 'Hoặc giọng nói của bạn',
    onbOwnAbout: 'Loa có thể trả lời bằng giọng của bạn: đọc to một phút văn bản, giọng nói sẽ sẵn sàng trong một phút.',
    onbOwnCreate: 'Tạo giọng nói của bạn',
    onbOwnOn: 'Xong: Loa nói bằng giọng của bạn.',
    onbOwnStationMissed: (problem: string) => `Giọng nói đã sẵn sàng, nhưng loa chưa chuyển: ${problem}. Hãy chuyển trong “Cài đặt” → “Deevi”.`,
};

export default vi;
