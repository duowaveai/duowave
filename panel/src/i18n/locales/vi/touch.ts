// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'bước', other: 'bước' });

const words: PartialTranslation<typeof ru> = {
    reading: 'Đang đọc…',
    notHere: 'Điều khiển màn hình hoạt động trong Ứng dụng DuoWave trên Mac dùng chip Apple silicon.',

    // Model
    modelSection: 'Mô hình',
    modelTitle: 'Dexter-1',
    phaseOff: 'Tắt',
    phaseMissing: 'Chưa tải',
    phaseInstalling: 'Đang tải',
    phaseReady: 'Đã tải, ngủ đến khi có lệnh',
    onDisk: (size: string) => `${size} trên đĩa`,
    phaseStarting: 'Đang khởi động',
    phaseRunning: 'Đang chạy',
    sleepTitle: 'Mô hình ngủ',
    sleepSub: 'Mô hình đang ngủ trả lại khoảng 4,2 GB bộ nhớ; lệnh đầu tiên sau khi ngủ phải chờ nó khởi động, tối đa một phút.',
    sleepNeverSub: 'Mô hình không bao giờ ngủ và giữ khoảng 4,2 GB bộ nhớ, đổi lại các lệnh bắt đầu ngay.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Sau ${minutes} phút không có lệnh` : `Sau ${minutes / 60} giờ không có lệnh`),
    sleepNever: 'Không bao giờ',
    phaseFailed: 'Không khởi động được',
    download: (size: string) => `Tải xuống, ${size}`,
    phaseOutdated: 'Đã có phiên bản mới',
    update: (size: string) => `Cập nhật, ${size}`,
    updateNote: (size: string) => `Đã có phiên bản Dexter mới. Mô hình đã có trên đĩa: chỉ các chương trình của nó được tải xuống, ${size}.`,
    cancel: 'Hủy',
    retry: 'Thử lại',
    stepChecking: 'Đang kiểm tra máy tính',
    stepServer: "Đang dựng môi trường cho máy chủ Dexter",
    stepClient: "Đang dựng môi trường cho ứng dụng khách Dexter",
    stepModel: (got: string, total: string) => `Đang tải mô hình: ${got} / ${total}`,
    stepVerifying: 'Đang kiểm tra các tệp',
    downloadNote: (size: string) =>
        `Chỉ Dexter-1 và môi trường của nó được tải xuống, ${size}. Thính giác, giọng nói và suy nghĩ là những gì đã chọn trong DuoWave. Khi mô hình chạy, nó dùng khoảng 4,2 GB bộ nhớ; không có lệnh thì nó ngủ, khi nào thì ngủ chọn ở dưới.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB bộ nhớ`,
    machineChip: 'Mac',
    checkAgain: 'Kiểm tra lại',
    notThisMac: 'Không dùng được trên máy này: điều khiển màn hình cần Mac dùng chip Apple silicon.',
    lowMemory: 'Bộ nhớ quá ít: cần từ 8 GB.',
    tightOn: 'Vẫn bật',
    tightText: (memory: number) => `Bộ nhớ hơi sát, ${memory} GB: điều khiển màn hình sẽ chạy, nhưng các chương trình khác sẽ bị chật.`,
    paused: 'Máy chủ Dexter đã dừng đột ngột ba lần trong năm phút và đang chờ.',
    remove: 'Xóa mô hình',
    removeAsk: 'Xóa mô hình Dexter-1?',
    removeText: 'Mô hình và môi trường của nó sẽ bị xóa. Chỉ tải lại mới khôi phục được.',

    // Permissions
    permissionsSection: 'Quyền macOS',
    accessibility: 'Trợ năng',
    accessibilitySub: 'Nhấp và gõ trong các chương trình khác.',
    screen: 'Quay màn hình',
    screenSub: 'Xem màn hình để biết chỗ cần nhấp.',
    allowed: 'Đã cho phép',
    allow: 'Cho phép',
    permissionHint: 'Nếu hệ thống không hỏi, bạn bật DuoWave trong «Cài đặt hệ thống» vừa mở. Quay màn hình có thể chỉ chạy sau khi DuoWave khởi động lại.',

    // Shared with DuoWave
    sharedSection: 'Dùng chung với DuoWave',
    thinkingTitle: 'Suy nghĩ cho màn hình',
    thinkingNone: 'Chưa chọn mô hình: chọn trong «Mô hình».',
    online: 'qua internet',
    noPictures: 'Mô hình này không nhìn thấy hình ảnh. Điều khiển màn hình cần mô hình nhìn thấy được.',
    hearingVoice: 'Thính giác và giọng trả lời',
    hearingVoiceSub: 'Giống như trong «Giọng nói và thính giác».',
    open: 'Mở',

    // How to call it
    callSection: 'Cách gọi',
    keyTitle: 'Phím riêng',
    keySub: 'Giữ phím và nói: câu nói ngay lập tức trở thành lệnh cho màn hình.',
    keyChange: 'Đổi',
    keyTaken: 'Một chương trình khác đang giữ phím này: hãy chọn phím khác.',
    keyUnreadable: 'Cái này không phải là phím: hãy chọn phím khác.',
    voiceTitle: 'Bằng giọng nói',
    voiceSub: 'Bắt đầu bằng «Trên máy tính»: «Trên máy tính, mở Ghi chú». Hoặc nhấn «Điều khiển bằng giọng»: mọi câu nói đều thành lệnh cho đến khi bạn nói «đủ rồi».',
    listen: 'Điều khiển bằng giọng',
    listeningTitle: 'Đang nghe lệnh',
    listeningSub: 'Mọi câu nói đều là lệnh cho màn hình. Nói «đủ rồi» hoặc nhấn nút để kết thúc.',
    listenStop: 'Đủ rồi',
    listenOnTitle: 'Tiếp tục nghe sau một lệnh',
    listenOnSub: 'Sau một lệnh bằng giọng nói, micrô vẫn bật. Trong khi màn hình làm việc, bạn có thể sửa nó, hỏi «đang làm gì?» hoặc nói «sau đó …». Nói «đủ rồi» để kết thúc.',
    aloudTitle: 'Trả lời thành tiếng',
    aloudSub: 'Màn hình nói to các câu trả lời. Khi tắt, chúng hiện trên hòn đảo, và một thông báo cho biết khi việc xong.',
    commandTitle: 'Hoặc gõ ra',
    commandPlaceholder: 'Ví dụ: mở Ghi chú và tạo ghi chú «Mua bánh mì»',
    commandGo: 'Làm đi',
    commandTry: 'Thử mà không nhấn',
    commandTryHint: 'Một bước trên màn hình thật: chỗ mô hình sẽ nhấn được đánh dấu trên màn hình, không nhấn gì cả',

    // Safety
    safetySection: 'An toàn',
    mayTitle: 'Những gì được phép trên màn hình',
    maySub: 'Gửi, mua hoặc xóa: chỉ khi bạn đồng ý.',
    whoTitle: 'Ai được gọi bằng giọng',
    whoValue: 'Chỉ mình bạn',
    whoStations: 'Bạn và Loa của Ngôi nhà',
    whoSub: 'Từ Mac này: bằng phím riêng, nút và các từ «Trên máy tính …». Không từ Loa.',
    whoStationsSub: 'Từ Mac này và từ Loa của Ngôi nhà: «Alice, trên máy tính …».',
    whoStationsWarn: 'Giọng nói chưa được phân biệt: bất kỳ ai gần Loa đều có thể ra lệnh cho màn hình.',
    phonesTitle: 'Điện thoại',
    phonesSub: 'Lệnh bằng giọng nói cho màn hình từ điện thoại của Ngôi nhà, ở nhà và đi vắng. Gửi, mua hoặc xóa chỉ trên Mac này.',

    // A work acts
    actingTitle: 'DuoWave đang điều khiển màn hình',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · đã xong ${done} ${steps(done)}` : line),
    actingStarted: 'Đang bắt đầu',
    stop: 'Dừng',
    escapeHint: 'Phím Escape hoặc chuột của bạn cũng dừng được.',

    // The rights sheet
    rightAct: 'Nhấp và gõ',
    rightActSub: 'Trong các Ứng dụng không có quy định riêng ở dưới.',
    rightOpen: 'Mở ứng dụng',
    rightDangerous: 'Gửi, mua, xóa',
    rightDangerousSub: 'Chỉ khi bạn nói «đồng ý» trong cửa sổ DuoWave: không bao giờ bằng giọng, không bao giờ trong thanh nổi.',
    rightOnline: 'Cho mô hình xem màn hình qua internet',
    rightOnlineSub: 'Khi việc suy nghĩ chạy ngoài Mac này, ảnh chụp màn hình sẽ được gửi đến đó.',
    passwords: 'Mật khẩu và thông tin thẻ',
    passwordsSub: 'Chỉ bạn được nhập chúng.',
    never: 'Không bao giờ',
    appsTitle: 'Ứng dụng',
    appsNone: 'Một quy định sẽ xuất hiện ở đây sau khi bạn trả lời «Luôn luôn» cho câu hỏi «Nhấp và gõ trong …?». Câu hỏi xuất hiện khi «Nhấp và gõ» là «Hỏi».',
    appRemove: 'Bỏ',
    neverApps: 'DuoWave, «Trạm kiểm soát khóa» và «Mật khẩu»: không bao giờ, bất kể bảng ghi gì.',
    limitsTitle: 'Giới hạn',
    steps: 'Số bước cho một lệnh',
    minutes: 'Số phút cho một lệnh',

    // The key
    keyWindow: 'Phím điều khiển màn hình',
    keyRecord: 'Ghi lại',
    keyPress: 'Nhấn tổ hợp phím',
    keyCancel: 'Hủy',
    keyNeedsModifier: 'Cần tổ hợp phím có ⌃, ⌥ hoặc ⌘.',
    keyUnknown: 'Không thể dùng phím này.',
    keyDefault: (label: string) => `Như cũ: ${label}`,
    keyHint: 'Giữ phím khi nói. Buông ra là DuoWave bắt đầu.',

    // The switch
    onTitle: 'Điều khiển màn hình trên Mac này',
    onSub: 'DuoWave nhấp và gõ trên màn hình theo lệnh của bạn. Mô hình Dexter-1 chạy trên Mac này.',
    experimental: 'Tính năng thử nghiệm',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Các bước của lệnh',
    notesTitle: 'Ghi chú cho ứng dụng',
    notesSub: 'Gợi ý DuoWave đọc khi làm việc trong một ứng dụng.',
    notesHint: 'Mỗi dòng là một ghi chú, tối đa năm ghi chú cho một ứng dụng. Ghi chú không thay thế các câu hỏi trong «Những gì được phép trên màn hình».',
    notesNoApps: 'Ứng dụng sẽ xuất hiện ở đây khi DuoWave đã làm việc trong đó và bạn trả lời «Luôn luôn».',
    notesPlaceholder: 'Ví dụ: chỉ trả lời trong đoạn chat riêng',
    notesSave: 'Lưu',
    notesCancel: 'Hủy',
    notesDelete: 'Xóa các ghi chú',
    notesWith: 'Có ghi chú',
    notesAdd: 'Thêm ứng dụng',
    notesPick: 'Chọn ứng dụng',
    // The layer over the screen: the question in place
};

export default words;
