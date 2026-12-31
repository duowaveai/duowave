// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const words: PartialTranslation<typeof ru> = {
    title: 'Đọc',
    stationOnline: 'Loa đang trực tuyến',
    stationOffline: 'Loa đang ngoại tuyến',
    placeholder: 'Đọc gì đây?',
    inputLabel: 'Văn bản cần đọc',
    sendLabel: 'Đọc',
    said: 'Loa đã đọc xong.',
    noAnswer: 'Loa không phản hồi. Có thể Loa đang bận, bạn thử lại nhé.',
    noSession: 'Không có phiên kết nối trực tiếp với Loa.',
    failed: 'Không thành công. Bạn thử lại nhé.',
    voiceLabel: 'Đọc bằng giọng nào',
    voiceOwn: 'Giọng của nhân vật',
    voiceAlice: 'Loa',
    onStation: 'Sẽ phát trên Loa.',
    onComputer: 'Sẽ phát trên máy tính này.',
    onComputer__mac: 'Sẽ phát trên máy Mac này.',
    saying: 'Đang đọc…',
    saidHere: 'Đã đọc.',
    noOwnVoiceHere: 'Máy tính này không có giọng nói riêng. Hãy chọn giọng trong “Cài đặt” → “Deevi”.',
    noOwnVoiceHere__mac: 'Máy Mac này không có giọng nói riêng. Hãy chọn giọng trong “Cài đặt” → “Deevi”.',
    rowTitle: 'Đọc văn bản',
    rowSub: 'DuoWave sẽ đọc những gì bạn viết',
};

export default words;
