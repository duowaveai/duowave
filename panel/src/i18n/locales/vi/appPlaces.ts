// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Thêm',
    moreCount: (n: number) => `Thêm ${n}`,
    moreApps: 'Ứng dụng khác',
    fold: 'Thu gọn',
    pageComes: 'Ứng dụng đang tải',
    pageAway: 'Hub không trả lời. Trang sẽ mở khi Hub hoạt động trở lại.',
    title: 'Ứng dụng trong menu',
    setup: 'Hiện gì ở bên trái và phía dưới',
    tune: 'Tùy chỉnh',
    side: 'Bên trái',
    dock: 'Phía dưới',
    inSide: (app: string) => `${app}, bên trái`,
    inDock: (app: string) => `${app}, phía dưới`,
    drag: 'Kéo để sắp xếp lại',
    move: (app: string) => `${app}: di chuyển bằng mũi tên lên và xuống`,
    moved: (app: string, at: number, of: number) => `${app}: vị trí ${at} trên ${of}`,
    under: 'trong “Thêm”',
    sideNote: 'Khi có hơn sáu ứng dụng, năm ứng dụng đầu luôn hiện, phần còn lại được thu gọn.',
    dockNote: (n: number) => `Phía dưới màn hình này vừa ${n} ứng dụng. Nếu bạn chọn nhiều hơn, nút cuối sẽ thành “Thêm”.`,
    dockEverywhere: 'Máy tính vừa bốn ứng dụng, điện thoại vừa hai. Phần còn lại nằm trong “Thêm”.',
    appsCome: 'Các ứng dụng đang tải',
    away: 'Hub không trả lời. Bạn có thể sắp xếp menu khi Hub hoạt động trở lại.',
    none: 'Các ứng dụng có trang riêng sẽ xuất hiện ở đây.',
    newApps: 'Ứng dụng mới',
    after: 'Sau khi cài, đặt ứng dụng',
    afterAbout: 'Chỉ ứng dụng có trang riêng',
    afterAsks: 'Theo yêu cầu của ứng dụng',
    afterSide: 'Bên trái',
    afterNone: 'Không đặt ở đâu',
    where: 'Hiện ở đâu',
    whereSide: 'Trong danh sách bên trái',
    whereDock: 'Phía dưới',
    whole: 'Tất cả ứng dụng trong menu',
    news: (n: number) => `${n} mới`,
    hasNews: 'Có mục mới',
    showNews: 'Hiện số',
    showNewsAbout: 'Có bao nhiêu mục mới trong ứng dụng',
    newsOf: (app: string) => `${app}, số mục mới`,
};

export default words;
