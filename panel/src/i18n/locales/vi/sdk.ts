// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const vi: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Bàn phím',

    // midi.ts
    noBrowserMidi: 'Cửa sổ này không có MIDI trong trình duyệt (Ứng dụng DuoWave, Safari): chính máy tính lắng nghe bàn phím.',
    httpNoMidi: 'Trình duyệt không cấp MIDI cho trang ở địa chỉ nhà (http): hãy mở Bảng điều khiển trên máy tính có bàn phím.',
    exampleKeyboard: 'Ví dụ: bàn phím trên màn hình. Bàn phím của bạn sẽ kết nối sau khi trả lời “có”.',
    gatewayNoKeyboardBrowser: 'Hub không có bàn phím. Bàn phím ở thiết bị này à? Hãy kết nối qua trình duyệt.',
    gatewayNoKeyboard: 'Hub không có bàn phím.',
    plugKeyboardBrowser: 'Cắm bàn phím vào máy tính đang chạy DuoWave (USB). Bàn phím ở thiết bị này à? Hãy kết nối qua trình duyệt.',
    plugKeyboard: 'Cắm bàn phím vào máy tính đang chạy DuoWave (USB).',
    midiDenied: 'Trình duyệt không cho phép MIDI: quyền truy cập nằm trong cài đặt trang web (biểu tượng ổ khóa trên thanh địa chỉ).',
    browserNoKeyboard: 'Trình duyệt không thấy bàn phím: hãy cắm bàn phím vào thiết bị này.',
    midiTooBig: 'Tệp lớn hơn 256 KB — đây không phải một giai điệu đơn giản.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} không chạy được`,
    appOffOnStation: (title: string) => `Ứng dụng “${title}” đang tắt trên Loa.`,
};

export default vi;
