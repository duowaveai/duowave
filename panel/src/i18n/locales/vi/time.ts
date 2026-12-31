// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'Một ngày ở nhà, kèm giờ yên lặng',
    night: 'Yên lặng',
    day: 'DuoWave có thể nói trước',
    dayAll: 'Không có giờ yên lặng',
    fromChip: 'Từ',
    toChip: 'Đến',
    fromLabel: 'Giờ yên lặng bắt đầu',
    toLabel: 'Giờ yên lặng kết thúc',
    now: (time: string) => `Bây giờ ${time}`,
    dnd: 'Không làm phiền',
    dndOn: (at: string) => `Yên lặng đến ${at}: DuoWave, tác nhân và ứng dụng chỉ trả lời. Tin mới sẽ chờ.`,
    dndOff: 'Bật khi bạn cần yên lặng ngay lúc này. Tự tắt sau 12 giờ.',
    quiet: 'Giờ yên lặng',
    quietAbout: 'Trong thời gian này, DuoWave, các agent và ứng dụng chỉ trả lời, không tự nói trước. Tin tức sẽ chờ đến sáng.',
    quietOff: 'Tắt: DuoWave, các agent và ứng dụng có thể nói bất cứ lúc nào.',
    when: 'Khi nào yên lặng',
    until: 'đến',
    zone: 'Múi giờ',
    zoneAbout: 'Giờ yên lặng, lịch, công việc ban đêm và giờ trong câu trả lời đều theo múi giờ này.',
    zoneOwn: 'Như trên máy tính này',
    zoneOwn__mac: 'Như trên máy Mac này',
    zoneOwnStation: 'Như trên loa',
    zoneNone: 'Chưa chọn',
    zoneNoneAbout: 'Máy tính này không cho biết múi giờ. Hãy chọn thành phố hoặc quốc gia nơi bạn sống.',
    zoneNoneAbout__mac: 'Máy Mac này không cho biết múi giờ. Hãy chọn thành phố hoặc quốc gia nơi bạn sống.',
    zonePick: 'Chọn múi giờ',
    zoneSearch: 'Thành phố hoặc quốc gia',
    zoneNotFound: 'Không tìm thấy gì. Hãy thử một quốc gia hoặc thành phố lớn hơn.',
    zoneMore: (n: number) => `Đang hiện ${n} kết quả đầu tiên. Hãy thu hẹp tìm kiếm.`,
    nightWork: 'Công việc ban đêm',
    nightAbout: 'Deevi sắp xếp bộ nhớ và bài học trong lúc bạn ngủ.',
    schedule: 'Lịch',
    toTime: 'Giờ yên lặng và lịch',
    toTimeSub: 'Khi agent im lặng, các theo dõi, lời nhắc và công việc theo giờ của nó',
};

export default words;
