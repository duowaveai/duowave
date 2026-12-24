// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const words: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `Cài ${name}`,
    lead: 'Tôi sẽ cài mọi thứ cần thiết và báo bạn khi có thể gọi nó.',
    what: 'Những gì sẽ được cài',
    rights: 'Cho phép ngay',
    cancel: 'Để sau',
    start: 'Cài tất cả',
    close: 'Đóng',
    hide: 'Thu gọn',
    retry: 'Thử lại',
    open: 'Mở',
    later: 'Tiếp tục từ thẻ của Ứng dụng — trình hướng dẫn sẽ hiện chỗ đã dừng.',
    resume: 'Tiếp tục cài',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} sẽ trả lời tại nhà`,
    stepVoice: 'Giọng nói trên máy tính',
    stepApp: (name: string) => `${name} đang khởi động`,


    sayWord: (word: string) => `Hãy nói: “${word}, bạn khỏe không?”`,
    sayPhrase: (word: string, phrase: string) => `Hãy nói: “${word}, ${phrase}”`,
    vpnPhrase: 'bật VPN',
    readyApp: (name: string) => `Xong: ${name} đang chạy`,
    settling: (name: string) => `${name} vẫn đang hoàn tất`,
    settlingModel: (name: string, percent: number) => `${name} đang hoàn tất · mô hình ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} đang hoàn tất · giọng nói ${percent} %`,
    settlingStalled: (name: string) => `${name} đang hoàn tất · tải xuống bị đứng — đang thử lại`,
    settlingAway: (name: string) => `${name} đang hoàn tất · đang chờ máy tính`,
    settlingFailed: (name: string) => `${name}: giọng nói không cài được`,
    settlingTitle: (name: string) => `${name} đang hoàn tất`,
    settlingAbout: 'Nhân vật và từ khóa của nó đã sẵn sàng. Giọng nói đang được cài trên máy tính — giọng cũ sẽ trả lời đến lúc đó, giọng mới sẽ tự bật.',
    settlingModelRow: 'Mô hình giọng nói',
    settlingModelWait: 'đang chuẩn bị tải xuống',
    settlingModelDone: 'đã cài',
    settlingAwayLong: 'máy tính đang ngoại tuyến — sẽ tiếp tục khi máy trở lại',
    settlingVoiceRow: 'Giọng nói của nhân vật',
    settlingVoiceOn: 'đang bật',
    settlingVoiceLater: 'sau mô hình',
    settlingDrop: 'Ngừng theo dõi',
    settlingNothingToRetry: 'Không có gì để thử lại: giọng nói không còn chờ mô hình nữa.',
    pillWaits: (name: string) => `${name} — đang chờ Loa`,
    pillPreparing: (name: string) => `${name} — đang chuẩn bị trên Loa`,
    pillBlocked: (name: string) => `${name}: Loa không tải được bộ dữ liệu`,
    blockedTitle: (name: string) => `${name} chưa cài được`,
    blockedText: (why: string) => `Loa không tải được bộ dữ liệu với nhân vật này. Tôi thử lại hai phút một lần. Lý do: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'nguồn dữ liệu không phản hồi',
    blockedDrop: 'Không cài',
    blockedKeep: 'Chờ',
    pillGoing: (name: string, percent: number) => `Đang cài ${name}, ${percent}%`,
    pillMany: (count: number, percent: number) => `Đang cài ${count} ${plural(count, { one: 'ứng dụng', other: 'ứng dụng' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Xong: ${name}`,
    engineSection: 'Mô hình giọng nói',
    engineOnReady: (engine: string) => `Giọng nói trên ${engine} — đã được cài sẵn`,
    engineOther: 'Chọn mô hình khác',
    engineReady: 'đã có trên máy tính',
    engineLoading: (percent: number) => `đang tải · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `tải ${gb} GB · RAM khoảng ${ram} GB`,
    engineWay: { snapshot: 'giọng nói đã sẵn sàng cho mô hình này', reference: 'tạo giọng nói từ mẫu', none: '' },
    engineNoRoom: (need: string, free: string) => `không đủ chỗ: cần ${need} GB, còn trống ${free} GB`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `Còn trống ${free} GB trên máy tính: ${names.join(' và ')} không vừa. ${fit} ${size ? `vừa — ${size} GB` : 'đã được cài sẵn'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `Máy tính còn trống ${free} GB. Mô hình nhỏ nhất, ${smallest}, cần ${need} GB. Hãy giải phóng thêm ${more} GB.`,
    ramShort: (need: string, free: string) => `RAM khá căng: giọng nói cần khoảng ${need} GB, còn trống ${free} GB — có thể bị giật.`,
    turboAway: (computer: string) => `Máy tính “${computer}” đang ngoại tuyến — giọng nói sẽ cài khi máy thức dậy. Lựa chọn vẫn được giữ.`,
    stepModel: (engine: string, computer: string) => `Mô hình ${engine} trên “${computer}”`,
    stepVoiceOn: (name: string, computer: string) => `Giọng nói của ${name} trên “${computer}”`,
    doneTitle: 'Xong',
    alice: 'Loa',
};

export default words;
