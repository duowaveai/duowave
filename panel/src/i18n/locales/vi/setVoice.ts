// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const vi: PartialTranslation<typeof ru> = {
    hearing: 'Thính giác',
    voice: 'Giọng nói',
    whereHear: 'Nơi nhận dạng',
    whereHearLabel: 'Nơi nhận dạng lời nói',
    whereSpeak: 'Nơi đọc to',
    whereSpeakLabel: 'Nơi đọc to câu trả lời',
    sideHere: 'Trên máy tính',
    sideCloud: 'Trên đám mây',
    bridge: 'Nghe qua internet trong khi tải xuống',
    cloudService: 'Dịch vụ trên đám mây',
    modelServing: 'Đang nghe',
    modelBetter: 'Chính xác hơn cho ngôn ngữ của bạn',
    modelFirst: 'Mô hình đầu tiên cho ngôn ngữ của bạn',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'đã tải xuống',
    choose: 'Chọn',
    download: 'Tải xuống',
    chooseModel: (title: string) => `Chọn ${title}`,
    downloadModel: (title: string) => `Tải xuống ${title}`,
    languageNeeds: (language: string) => `Ngôn ngữ “${language}” cần một mô hình khác`,
    languageNeedsSub: 'Nó chỉ tải một lần và tự khởi động',
    allHearing: 'Tất cả mô hình thính giác',
    hearingModels: 'Mô hình thính giác',
    where: 'Nơi hoạt động',
    whereCloud: 'Trên đám mây',
    whereYandex: 'Đám mây của Loa',
    whereNone: 'Chưa ở đâu cả',
    answerVoice: 'Giọng trả lời',
    change: 'Thay đổi',
    noVoice: 'Không có giọng nói',
    aliceVoice: 'Loa',
    cloudVoice: 'Giọng đám mây',
    computerVoice: 'Giọng máy tính',
    reading: 'Đang đọc những gì đang nghe và nói',
    samplePhrase: 'Xin chào! Đây là giọng nói mà tôi dùng để trả lời.',
};

export default vi;
