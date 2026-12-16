// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const vi: PartialTranslation<typeof ru> = {
    modelsTitle: 'Mô hình và agent',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Dịch vụ đám mây',
    alice: 'Loa',
    columnTitle: 'Loa',
    columnSub: 'nghe và nói',
    computerTitle: 'Máy tính',
    pcOffSub: 'có thể tắt',
    pcHelpsSub: 'đang hỗ trợ',
    homeSubPc: 'loa và máy tính trong mạng của bạn',
    captionPc: 'Thính giác và giọng nói hoạt động tại nhà, trên máy tính. Chỉ có văn bản yêu cầu được gửi ra ngoài, tới mô hình và dịch vụ đám mây.',
    homeSubStation: 'chỉ có loa, không cần máy tính',
    captionStation: 'Hub chạy ngay trên loa. Loa hoặc đám mây nghe và nói, tùy bạn chọn, còn mô hình trên đám mây lo việc suy nghĩ.',
    homeSubTogether: 'loa và máy tính cùng nhau',
    captionTogether: 'Khi máy tính bật, nó nhận diện giọng nói và đọc câu trả lời. Khi tắt, đám mây hoặc loa sẽ làm việc đó, nên loa không bao giờ im lặng.',
    capEar: 'Thính giác',
    capVoice: 'Giọng nói',
    capConn: 'Kết nối',
    silent: 'Giọng nói không có chỗ nào để đi: Hub chạy trên máy tính, mà máy tính đang ngủ.',
    mapLabel: (text: string) => `Sơ đồ: giọng nói đi đâu. ${text}`,
    zoneHome: 'Ngôi nhà',
    zoneCloud: 'Đám mây',
    zoneCloudSub: 'qua internet',
    legendHome: 'ở lại nhà',
    legendNet: 'qua internet',
    legendGateway: 'Hub',
    legendSettings: 'cài đặt',
    hears: 'Nghe',
    thinks: 'Suy nghĩ',
    speaks: 'Nói',
};

export default vi;
