// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'Sẽ cập nhật hai thiết bị', 3: 'Sẽ cập nhật ba thiết bị', 4: 'Sẽ cập nhật bốn thiết bị' };

export default {
    lead: 'Mỗi thiết bị đang dùng phiên bản nào.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Đã có phiên bản ${version}`,
    urgent: (version: string) => `Bản cập nhật khẩn cấp ${version}`,
    will: (names: string, _several: boolean) => `Sẽ cập nhật: ${names}`,
    willCount: (n: number) => WILL[n] ?? `Sẽ cập nhật ${n} thiết bị`,
    now: (version: string) => `Đang dùng ${version}`,
    whatsNew: 'Có gì mới',
    whatsNewIn: (version: string) => `Có gì mới trong ${version}`,
    whatsNewHere: 'Có gì mới trong phiên bản này',
    all: 'Cập nhật tất cả',
    one: 'Cập nhật',
    onlyOwner: 'Chỉ chủ nhà mới cập nhật được.',
    urgentAuto: 'Bản này sửa một lỗi quan trọng. DuoWave sẽ tự cài trong vòng một giờ, hoặc bạn có thể cài ngay.',
    urgentManual: 'Bản này sửa một lỗi quan trọng. Hãy cài càng sớm càng tốt.',

    // An update goes
    goes: (version: string) => `Đang cài ${version}`,
    doneOf: (done: number, total: number) => `${done} trên ${total}`,
    left: { mac: 'Còn lại máy Mac', computer: 'Còn lại máy tính', speaker: 'Còn lại loa' },
    inTurn: 'Các thiết bị lần lượt được cập nhật',

    // Everything is fresh
    fresh: 'Mọi thứ đều là bản mới nhất',
    version: (version: string) => `Phiên bản ${version}`,
    newest: (checked: string) => `Không có bản mới hơn. ${checked}`,
    checkedToday: (time: string) => `Đã kiểm tra hôm nay lúc ${time}`,
    checkedYesterday: (time: string) => `Đã kiểm tra hôm qua lúc ${time}`,
    checkedOn: (day: string, time: string) => `Đã kiểm tra ngày ${day} lúc ${time}`,
    checking: 'Đang kiểm tra phiên bản mới',
    check: 'Kiểm tra',
    notRead: 'Không kiểm tra được phiên bản mới',
    notReadYet: 'Chưa kiểm tra phiên bản mới lần nào',
    noFeed: 'Ở đây không kiểm tra phiên bản mới',
    noFeedSub: 'Chưa chỉ định nơi lấy phiên bản mới.',

    // The computer sleeps
    asleep: (name: string) => `${name} đang ngủ`,
    speakerWaits: 'Loa đang chờ nó để cập nhật.',
    later: 'Khi nó thức dậy, việc cập nhật sẽ tự bắt đầu.',
    itself: 'Nó sẽ được cập nhật khi thức dậy.',
    wake: { mac: 'Đánh thức máy Mac', computer: 'Đánh thức máy tính' },
    waking: 'Đang đánh thức…',
    notWoke: { mac: 'Máy Mac không thức dậy. Việc cập nhật sẽ tự bắt đầu khi máy trực tuyến.', computer: 'Máy tính không thức dậy. Việc cập nhật sẽ tự bắt đầu khi máy trực tuyến.' },
    whenAwake: 'Cập nhật khi thức dậy',
    callOff: 'Hủy',

    // It did not go in
    failed: 'Không cài được phiên bản mới',
    retry: 'Thử lại',

    // Only by hand
    byHand: 'Không thể cài từ đây. Cách làm được ghi bên cạnh thiết bị.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Thiết bị theo thứ tự',
    devices: 'Thiết bị',
    fromTo: (from: string, to: string) => `Từ ${from} lên ${to}`,
    only: { itself: 'Sẽ tải xuống phiên bản mới', mac: 'Sẽ lấy phiên bản mới từ máy Mac', computer: 'Sẽ lấy phiên bản mới từ máy tính' },
    first: { itself: 'Đầu tiên, sẽ tải xuống phiên bản mới', speaker: 'Đầu tiên, sẽ tải xuống phiên bản mới', mac: 'Đầu tiên, sẽ lấy phiên bản mới từ máy Mac', computer: 'Đầu tiên, sẽ lấy phiên bản mới từ máy tính' },
    next: { itself: 'Tiếp theo, sẽ tải xuống phiên bản mới', mac: 'Tiếp theo, sẽ lấy phiên bản mới từ máy Mac', computer: 'Tiếp theo, sẽ lấy phiên bản mới từ máy tính' },
    short: { first: 'Đầu tiên', firstSpeaker: 'Đầu tiên', next: 'Tiếp theo' },
    waits: 'Đang chờ đến lượt',
    waitsFor: { mac: 'Đang chờ máy Mac', computer: 'Đang chờ máy tính' },
    downloads: 'Đang tải xuống phiên bản mới',
    sends: { mac: 'Máy Mac đang chuyển phiên bản mới cho loa', computer: 'Máy tính đang chuyển phiên bản mới cho loa' },
    installs: 'Đang cài phiên bản mới',
    restarts: 'Đang khởi động lại',
    tries: 'Đang thử phiên bản mới',
    done: 'Xong',
    sleeps: 'Đang ngủ',
    sleepsLater: 'Đang ngủ, sẽ được cập nhật khi thức dậy',
    unknown: 'Ngoại tuyến',

    // Under the list
    willRestart: 'DuoWave sẽ khởi động lại trong lúc cập nhật.',
    willRestartEach: 'Trong lúc cập nhật, DuoWave trên từng thiết bị sẽ khởi động lại.',
    keepOn: { mac: 'Đừng tắt máy Mac trong lúc cập nhật.', computer: 'Đừng tắt máy tính trong lúc cập nhật.' },
    goesBack: (version: string) => `Nếu phiên bản mới không khởi động được trên loa, loa sẽ tự quay lại ${version}.`,
    whyFirst: { mac: 'Máy Mac chuyển phiên bản mới cho loa nên được cập nhật trước.', computer: 'Máy tính chuyển phiên bản mới cho loa nên được cập nhật trước.' },
    phoneApp: (store: string) => `Ứng dụng trên điện thoại được cập nhật qua ${store}.`,
    trialTrying: (version: string, until: string) => `Loa đang thử phiên bản ${version} đến ${until}. Nếu phiên bản này không khởi động được, loa sẽ tự quay lại phiên bản trước.`,
    trialWaiting: 'Phiên bản mới đã qua thử nghiệm. Khi loa im lặng, DuoWave sẽ khởi động lại, mất vài giây.',
    trialStuck: (version: string, why: string) => `Phiên bản ${version} chạy được nhưng chưa ghi được vào loa. ${why}`,
    trialAppsPaused: 'Trong lúc thử, các ứng dụng của loa tạm tắt. Sau đó chúng sẽ tự bật lại.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'kiểm tra ngay', auto: 'tự động cập nhật loa', alone: { mac: 'cập nhật loa không cần máy Mac', computer: 'cập nhật loa không cần máy tính' }, notes: 'có gì mới trong phiên bản này' },
    checkNow: 'Kiểm tra ngay',
    auto: 'Tự động cập nhật loa',
    autoSub: { mac: 'Khi được cập nhật, máy Mac sẽ tự chuyển phiên bản mới cho loa', computer: 'Khi được cập nhật, máy tính sẽ tự chuyển phiên bản mới cho loa' },
    alone: { mac: 'Cập nhật loa không cần máy Mac', computer: 'Cập nhật loa không cần máy tính' },
    aloneSub: 'Loa sẽ tự tải xuống phiên bản mới',
    aloneTitle: { mac: 'Cập nhật loa không cần máy Mac?', computer: 'Cập nhật loa không cần máy tính?' },
    aloneText: {
        mac: 'Thông thường máy Mac chuyển phiên bản mới cho loa. Khi không có máy Mac, loa tự tải xuống phiên bản đó, kiểm tra chữ ký rồi chạy thử. Nếu phiên bản mới không khởi động được, loa sẽ quay lại phiên bản trước. Khi máy Mac trực tuyến, hãy cập nhật cả DuoWave trên đó.',
        computer: 'Thông thường máy tính chuyển phiên bản mới cho loa. Khi không có máy tính, loa tự tải xuống phiên bản đó, kiểm tra chữ ký rồi chạy thử. Nếu phiên bản mới không khởi động được, loa sẽ quay lại phiên bản trước. Khi máy tính trực tuyến, hãy cập nhật cả DuoWave trên đó.',
    },

    // The strip over a place
    strip: 'Phiên bản DuoWave mới',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Chi tiết',
    hide: 'Ẩn đến phiên bản sau',
};
