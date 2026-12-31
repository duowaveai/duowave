// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const vi: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Cho DuoWave hai quyền',
    stepAboutMac:
        'macOS hỏi trước khi một chương trình có thể nghe bạn hoặc tìm thiết bị trong mạng nhà bạn. Nhấn “Cho phép” ở đây, rồi trong cửa sổ macOS.',
    stepTitleWindows: 'Windows đang chặn something',
    stepAboutWindows: 'Không có điều này, DuoWave không tìm thấy Loa hoặc không nghe được bạn. Mỗi dòng có một nút để sửa.',
    later: 'Để sau',
    allDone: 'Đã cho phép tất cả. Tiếp tục nào.',

    localNetwork: 'Mạng cục bộ',
    localNetworkWhy: 'Để tìm Loa và các máy tính khác trong nhà.',
    microphone: 'Micrô',
    microphoneWhy: 'Để nghe bạn khi bạn nhấn “Nói” hoặc phím trò chuyện.',
    microphoneWhyWindows: 'Windows đã tắt micrô cho các chương trình, nên DuoWave không nghe được bạn.',
    notifications: 'Thông báo',
    notificationsWhy: 'Để báo bạn khi một Công việc xong hoặc Deevi cần bạn trả lời.',
    accessibility: 'Trợ năng',
    accessibilityWhy: 'Để đưa văn bản đã nhập bằng giọng nói vào bất kỳ chương trình nào.',
    screenRecording: 'Ghi màn hình',
    screenRecordingWhy: 'Để điều khiển màn hình bằng giọng nói: DuoWave nhìn thấy chỗ cần nhấn.',
    firewall: 'Tường lửa',
    firewallWhy: 'Tường lửa Windows không cho các thiết bị khác kết nối tới máy tính này: Loa, điện thoại, máy tính thứ hai.',
    firewallWhyLinux: 'Tường lửa (ufw hoặc firewalld) không cho Loa, điện thoại và Hub kết nối tới máy tính này và khiến chúng không tìm thấy nó.',
    networkProfile: 'Mạng công cộng',
    networkProfileWhy: (names: string) =>
        `Windows đánh dấu mạng “${names}” là công cộng. Trên mạng như vậy, Windows không cho ai kết nối tới máy tính.`,

    granted: 'Đã cho phép',
    waiting: 'Đang chờ bạn trả lời',
    ask: 'Cho phép',
    open: 'Mở cài đặt',
    allowFirewall: 'Cho phép trong tường lửa',

    noWindowMac: 'Không thấy cửa sổ macOS, hoặc bạn đã nhấn “Không cho phép”? Mở Cài đặt và bật DuoWave.',
    stepsMicrophoneWindows: 'Trong Cài đặt, bật “Quyền truy cập micrô” và “Cho phép ứng dụng dành cho máy tính truy cập micrô của bạn”.',
    stepsNetworkWindows: 'Mở mạng mà máy tính này đang kết nối và chọn “Mạng riêng tư”.',
    stepsFirewall: 'Windows sẽ xin quyền quản trị viên.',
    stepsFirewallLinux: 'Hệ thống sẽ xin mật khẩu của bạn. DuoWave chỉ mở cổng và tìm thiết bị của mình cho các mạng nhà thôi.',
    notHere: 'Các nút chỉ hoạt động trong Ứng dụng DuoWave trên máy tính này.',
    notHere__mac: 'Các nút chỉ hoạt động trong Ứng dụng DuoWave trên máy Mac này.',
    failed: 'Không thành công. Thử lại nhé.',

    pictureCaption: 'Cửa sổ macOS trông như thế này. Hãy nhấn “Cho phép” trong đó.',
    promptLocalNetwork: 'Cho phép “DuoWave” tìm thiết bị trong mạng cục bộ?',
    promptLocalNetworkBody: 'Bộ định tuyến tìm Loa trong mạng nhà bạn và giao tiếp với nó.',
    promptMicrophone: '“DuoWave” muốn truy cập Micrô.',
    promptMicrophoneBody: 'DuoWave nghe bạn khi bạn nhấn “Nói” hoặc phím trò chuyện, và ghi âm giọng của bạn để tạo giọng nói riêng.',
    promptDeny: 'Không cho phép',
    promptAllow: 'Cho phép',
    guideIn: 'Trong Cài đặt hệ thống, mở',
    guideFind: 'Tìm DuoWave và bật nó lên.',

    guideMicrophone: 'Micrô',
    guideLocalNetwork: 'Mạng cục bộ',
    guideNotifications: 'Thông báo',
    guideAccessibility: 'Trợ năng',
    guideScreenRecording: 'Ghi màn hình và âm thanh hệ thống',
    guideDoneTitle: 'Xong',
    guideDone: 'Bạn có thể đóng phần cài đặt rồi.',
    guideClose: 'Đóng gợi ý',

    sectionTitle: 'Quyền trên máy tính này',
    sectionTitle__mac: 'Quyền trên máy Mac này',
    sectionAbout: 'Những gì hệ thống cần cho phép DuoWave. Các dấu tích tự cập nhật.',
    sectionEmpty: 'Không cần cho phép gì trên máy tính này.',

    micForComputer: 'Máy tính sẽ tự nghe bạn. Hãy cho phép micrô.',
};

export default vi;
