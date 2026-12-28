// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const vi: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `Chặn “${name}”?`,
    blockText: 'Nó sẽ ngừng trả lời cho đến khi bạn cho phép lại.',
    blockOk: 'Chặn',
    addressUnknown: 'không rõ địa chỉ',
    lastSeen: (address, ago) => `${address} · thấy ${ago}`,
    feedNoAnswer: (error) => `Nguồn cập nhật không trả lời: ${error}`,
    latestInstalled: 'Đã cài bản mới nhất.',
    installTitle: (version) => `Cài bản ${version}?`,
    installTextStation: 'DuoWave sẽ khởi động lại, Loa tự kết nối lại.',
    installTextDevice: 'DuoWave sẽ khởi động lại, Bảng điều khiển sẽ tự đợi nó.',
    installTextFromComputer: 'Máy tính đang chạy Loa sẽ cài bản này: sao chép Cài đặt, thử bản mới từ RAM rồi khởi động lại DuoWave. Loa tự kết nối lại.',
    fromComputerStarted: 'Máy tính đang cài bản mới lên Loa — mất khoảng một phút.',
    installOk: 'Cài',
    updates: 'Cập nhật',
    version: (version) => `bản ${version}`,
    urgent: 'Cập nhật khẩn cấp',
    urgentText: 'Nó sửa một lỗi quan trọng trong bản này.',
    urgentAuto: 'DuoWave sẽ tự cài trong vòng một giờ; bạn cũng có thể cài ngay bây giờ.',
    urgentManual: 'Hãy cài càng sớm càng tốt.',
    availableVersion: 'Có bản mới: ',
    noFeed: 'Chưa đặt nguồn cập nhật: DuoWave không kiểm tra bản mới.',
    checking: 'Đang kiểm tra bản mới…',
    noNewVersions: (ago: string) => `Không có phiên bản mới, đã kiểm tra ${ago}`,
    notChecked: 'Chưa kiểm tra.',
    installing: 'Đang cài. DuoWave sẽ khởi động lại và quay lại sau vài giây.',
    trialTrying: (version, until) =>
        `Bản ${version} đang được thử từ Bộ nhớ của Loa đến ${until}. Nếu lỗi, Loa tự quay về bản trước.`,
    trialWaiting: (version) =>
        `Bản ${version} đã thử xong và thay chỗ bản trước: DuoWave sẽ khởi động lại vài giây khi Loa rảnh.`,
    trialStuck: (version, why) => `Bản ${version} đang chạy từ RAM nhưng chưa ghi lên ổ đĩa: ${why}`,
    trialAppsPaused: 'Các Ứng dụng của Loa tạm tắt trong lúc thử và sẽ tự bật lại.',
    check: 'Kiểm tra',
    installingShort: 'Đang cài…',
    updateWindowTitle: (version: string) => `Đang cập nhật lên ${version}`,
    updateWindowStarting: 'Bắt đầu tải xuống…',
    updateWindowDownloaded: (done: string, total: string) => `Đã tải ${done} / ${total} MB`,
    updateWindowDownloadedSoFar: (done: string) => `Đã tải ${done} MB`,
    updateWindowInstalling: 'Đang cài bản mới…',
    updateWindowRestarting: 'DuoWave đang khởi động lại. Bảng điều khiển sẽ tự quay lại.',
    updateWindowKeepOn: 'Hãy giữ máy tính bật và không đóng DuoWave. Khi mọi thứ sẵn sàng, Ứng dụng sẽ tự khởi động lại.',
    updateWindowHide: 'Ẩn',
    updateWindowFailed: 'Cập nhật không cài được',
    updateWindowRetry: 'Thử lại',
    updateWindowDone: (version: string) => `Xong: đã cài bản ${version}`,
    update: 'Cập nhật',
    updateBoth: (version) => `Cập nhật máy tính và Loa lên ${version}`,
    installTextComputerFirst:
        'Máy tính chỉ cài cho Loa đúng bản của nó, mà bản đó cũ hơn. Trước tiên DuoWave trên máy tính này cập nhật — nó khởi động lại và cửa sổ mở lại. Sau đó máy tính tự cài bản mới lên Loa: sao chép Cài đặt, thử từ RAM rồi khởi động lại DuoWave. Bạn không cần bấm gì thêm.',
    computerFirstStarted: (version) => `DuoWave trên máy tính này đang cập nhật. Khi máy chạy ${version}, Loa sẽ tự cập nhật theo.`,
    followsComputer: (version) => `Loa cập nhật lên ${version} sau máy tính — tự động, khi máy chạy bản mới.`,
    stationAhead: (station, computer) =>
        `Loa đang chạy DuoWave ${station}, mới hơn máy tính này (${computer}). Hãy cập nhật DuoWave trên máy tính.`,
    computerFailed: (error) => `Máy tính không cập nhật được Loa: ${error}`,
    installTextOwn: 'DuoWave trên máy tính này khởi động lại, cửa sổ mở lại.',
    urgentByComputer: 'Máy tính đang chạy Loa sẽ tự cài khi trực tuyến; bạn cũng có thể cài ngay bây giờ.',
    installAlone: 'Cài không cần máy tính',
    installAloneTitle: (version) => `Cài ${version} không cần máy tính?`,
    installAloneText:
        'Thường máy tính đang chạy Loa cập nhật cho nó: sao chép Cài đặt và cài bản của máy. Không có máy, Loa tự tải bản mới từ nguồn cập nhật, kiểm tra chữ ký và thử từ RAM — nếu lỗi, Loa quay về bản trước. Khi máy tính quay lại, hãy cập nhật DuoWave trên máy too.',
};

export default vi;
