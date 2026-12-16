// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const vi: PartialTranslation<typeof ru> = {
    pressureNormal: 'bộ nhớ còn đủ',
    pressureWarn: 'bộ nhớ sắp hết',
    pressureCritical: 'bộ nhớ sắp hết hoàn toàn',
    segSystem: 'Hệ thống và Loa',
    segGateway: 'DuoWave',
    segPlugins: 'Ứng dụng',
    segFree: 'Còn trống',
    title: 'Tài nguyên của Loa',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Các ứng dụng được dùng ${budget} MB bộ nhớ. Ứng dụng chỉ chiếm phần của mình khi đang được tải. Ứng dụng nhàn rỗi sẽ được gỡ ra và trả lại bộ nhớ. Hệ thống và Loa giữ lại dự phòng ${reserve} MB.`,
    actionWarn: ' Khi bộ nhớ sắp hết hoàn toàn, ứng dụng không bị tắt, Bảng điều khiển chỉ cảnh báo.',
    actionOff: ' Khi bộ nhớ sắp hết hoàn toàn, ứng dụng được bật gần nhất trong số các ứng dụng đang tải sẽ tự tắt.',
    disk: (free: number, packages: number, reserve: number) =>
        `Bộ nhớ trong: còn trống ${free} MB, ứng dụng chiếm ${packages} MB, và giữ thêm ${reserve} MB cho bản cập nhật DuoWave.`,
    pictures: (used: string, limit: string | null) => `Hình ảnh ứng dụng: ${used} MB${limit ? ` trên ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `bộ nhớ ${used} trên ${budget} MB`,
    lineBudget: (budget: number) => `hạn mức bộ nhớ ${budget} MB`,
    lineCalls: (n: number) => `${n} lượt gọi`,
    lineErrors: (n: number) => `${n} lỗi`,
};

export default vi;
