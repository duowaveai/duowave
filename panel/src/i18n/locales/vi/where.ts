// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Áp dụng cho mọi thiết bị cùng lúc',
    asleep: { mac: 'Có hiệu lực khi máy Mac thức dậy', computer: 'Có hiệu lực khi máy tính thức dậy' },
    screens: 'Áp dụng cho mọi màn hình của bạn',
    each: 'Áp dụng riêng cho từng thiết bị',
    own: {
        mac: 'Chỉ áp dụng cho máy Mac này',
        computer: 'Chỉ áp dụng cho máy tính này',
        speaker: 'Chỉ áp dụng cho loa này',
        phone: 'Chỉ áp dụng cho điện thoại này',
        browser: 'Chỉ áp dụng cho trình duyệt này',
    },
    far: {
        mac: 'Chỉ đổi được ngay trên máy Mac',
        computer: 'Chỉ đổi được ngay trên máy tính',
        phone: 'Chỉ đổi được ngay trên điện thoại',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Điều gì thay đổi',
    when: 'Khi nào',
    who: 'Ai đổi được',
    kept: 'Lưu ở đâu',
    whatOnly: (name: string) => `Chỉ ${name}`,
    whatBrowser: 'Chỉ trình duyệt này',
    whatScreens: 'Mọi màn hình của bạn. Người khác trong nhà có lựa chọn riêng',
    whatEach: 'Thiết bị mà bạn mở trang của nó',
    whenOnce: 'Ngay lập tức',
    whenAwake: 'Ngay lập tức. Thiết bị đang ngủ sẽ nhận khi thức dậy',
    whenWakes: { mac: 'Khi máy Mac thức dậy. Trước lúc đó hub nhớ lựa chọn của bạn', computer: 'Khi máy tính thức dậy. Trước lúc đó hub nhớ lựa chọn của bạn' },
    whoOwner: 'Chủ nhà, từ bất kỳ thiết bị nào',
    whoYou: 'Bạn, từ bất kỳ thiết bị nào',
    whoHere: {
        mac: 'Bạn, ngay trên máy Mac',
        computer: 'Bạn, ngay trên máy tính',
        phone: 'Bạn, ngay trên điện thoại',
        browser: 'Bạn, ngay trong trình duyệt đó',
    },
    whoEach: 'Bạn đổi trên máy tính và điện thoại của mình, chủ nhà đổi trên loa',
    keptHub: 'Trên hub',
    keptHubOn: (name: string) => `Trên hub, hiện là ${name}`,
    keptHere: {
        mac: 'Trên máy Mac này',
        computer: 'Trên máy tính này',
        phone: 'Trên điện thoại này',
        browser: 'Trong trình duyệt này',
    },
    keptFar: {
        mac: 'Ngay trên máy Mac',
        computer: 'Ngay trên máy tính',
        phone: 'Ngay trên điện thoại',
    },
    keptEach: 'Ngay trên thiết bị, với loa thì trên hub',

    // The list of the settings
    groupAll: 'Dùng chung cho mọi thiết bị',
    groupDevices: 'Thiết bị',
    add: 'Thêm',
    // The search: an app that keeps settings of its own
    apps: 'Ứng dụng',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Máy Mac này',
            computer: 'Máy tính này',
            speaker: 'Loa này',
            phone: 'Điện thoại này',
        },
        hereHub: { mac: 'Máy Mac này, hub', computer: 'Máy tính này, hub' },
        hereHelps: { mac: 'Máy Mac này, giúp hub', computer: 'Máy tính này, giúp hub' },
        farHub: 'Hub, giữ cài đặt',
        farHelps: 'Turbo, giúp hub',
        farPhone: 'Trò chuyện, giọng nói và cài đặt',
        hears: 'Nghe và trả lời',
        relay: 'Mở bảng điều khiển từ mọi mạng',
    },
    // The dot of a device that sleeps or does not answer
    away: 'ngoại tuyến',
    online: 'trực tuyến',
};

export default words;
