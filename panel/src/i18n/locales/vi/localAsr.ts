// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const vi: PartialTranslation<typeof ru> = {
    backendMetal: 'GPU của Mac',
    backendVulkan: 'GPU',
    backendCuda: 'GPU NVIDIA',
    backendRocm: 'GPU AMD',
    backendCpu: 'CPU',
    backendThis: 'máy tính này',
    backendThis__mac: 'máy Mac này',

    downloading: (done: number, total: number) => `đang tải mô hình · ${done} / ${total} MB`,
    loadingWhile: (serving: string) => `đang tải mô hình mới trong khi ${serving} vẫn hoạt động`,
    loading: 'đang tải mô hình…',
    readyHere: (where: string, device: string, fallback: string) => `đang chạy tại đây, trên ${where}${device}${fallback}`,
    gpuFailed: ', GPU gặp lỗi',
    failedServing: (serving: string) => `${serving} đang chạy, còn mô hình mới không khởi động được`,
    failed: 'không chạy',
    noModel: 'chưa chọn mô hình',

    titleFailed: 'Không bật được nhận dạng giọng nói',
    titleSetup: 'Đang chuẩn bị để lắng nghe',
    downloadingNote: 'Tải mô hình nhận dạng giọng nói một lần duy nhất. Sau đó mô hình chạy trên máy tính này, không cần mạng.',
    downloadingNote__mac: 'Tải mô hình nhận dạng giọng nói một lần duy nhất. Sau đó mô hình chạy trên máy Mac này, không cần mạng.',
    progressLabel: 'Mô hình nhận dạng',
    notStarted: 'Nhận dạng giọng nói không khởi động được.',
    listening: (serving: string) => `Hiện tại ${serving} đang lắng nghe.`,
    retrying: 'Đang thử lại…',
    retry: 'Thử lại',
};

export default vi;
