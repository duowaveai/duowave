// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const words: PartialTranslation<typeof ru> = {
    title1: 'Tất cả những gì bạn có thể',
    title2: 'thêm vào DuoWave',
    about: 'Cửa hàng trong DuoWave: nhân vật, giọng nói, tính cách và ứng dụng. Tất cả cài và gỡ chỉ với một lần chạm.',
    checkSigned: 'Danh mục chỉ có những thứ đã được kiểm tra. Mỗi ứng dụng hiển thị nó có thể truy cập gì và chạy ở đâu.',
    checkUpdates: 'Bản cập nhật tự đến; số lượng hiện trên “Ứng dụng”.',
    checkSources: 'Nguồn của chính bạn: thêm các nguồn của tác giả khác bằng đường link.',
    ownLine: 'Không có trong danh mục? Hãy nói thứ bạn cần và DuoWave sẽ tự làm ứng dụng, như con rắn ở bước trước.',
    open: 'Mở danh mục',
    tabsLabel: 'Hiển thị gì',
    tabs: {
        apps: 'Ứng dụng',
        chars: 'Nhân vật',
        voices: 'Giọng nói',
        manners: 'Tính cách',
    },
    abouts: {
        apps: 'Ứng dụng là tiện ích trên Màn hình chính, kỹ năng giọng nói và cửa sổ. Mỗi ứng dụng hiển thị nơi nó chạy: trên Loa, trên máy tính hay trực tuyến.',
        chars: 'Nhân vật là tính cách kết hợp với giọng nói. Đổi nhân vật là đổi ngay người trả lời; Bộ nhớ của Ngôi nhà vẫn dùng chung.',
        voices: 'Giọng nói có thể cài riêng và gán cho bất kỳ nhân vật nào. Chạm để nghe thử.',
        manners: 'Tính cách là cách nhân vật nói: giọng điệu, độ dài câu trả lời, những gì nó nhớ. Dưới đây là vài ví dụ để bạn hình dung.',
    },
    install: 'Cài đặt',
    installing: 'Đang cài…',
    installed: 'Đã cài ✓',
    update: 'Cập nhật',
    switchOn: 'Bật',
    make: 'Tạo',
    chipRecommended: 'đề xuất',
    wordLine: (word: string) => `Từ khóa: “${word}”`,
    chipSoon: 'sắp có',
    chipHave: 'có sẵn',
    chipExample: 'ví dụ',
    chipUpdate: 'bản cập nhật',
    chipBoth: 'trên Loa và máy tính',
    reading: 'Đang đọc danh mục…',
    noApps: 'Danh mục chưa có ứng dụng cho Ngôi nhà này — bạn có thể tự tạo: “Tạo của riêng bạn”.',
    noChars: 'Danh mục chưa có nhân vật nào — thêm qua lời mời hoặc tự tạo trong “Nhân vật”.',
    more: (count: number) => `Còn ${count} nữa trong danh mục.`,
    examples: {
        own: { t: 'Tạo của riêng bạn', s: 'Mô tả thứ bạn cần: một tiện ích, một kỹ năng hay một cửa sổ. Xưởng sẽ làm và hiển thị cho bạn.' },
        vEn: { t: 'Giọng nói tiếng Anh', s: 'Giọng nói cho tiếng Anh: nhân vật trả lời bằng ngôn ngữ bạn hỏi.' },
        vOwn: { t: 'Giọng nói của riêng bạn', s: 'Giọng nói làm từ mẫu giọng, tạo trong phòng thí nghiệm giọng nói trên máy tính này.',
        s__mac: 'Giọng nói làm từ mẫu giọng, tạo trong phòng thí nghiệm giọng nói trên máy Mac này.' },
        mShort: { t: 'Ngắn gọn, đúng trọng tâm', s: 'Một đến hai câu, không mở đầu dài dòng. “Đi làm mất bao lâu?” — “22 phút.”' },
        mNanny: { t: 'Người trông trẻ', s: 'Nhẹ nhàng, đơn giản và quan tâm, dành cho trẻ em: chuyện cổ tích, “tại sao trời màu xanh”.' },
        mTeacher: { t: 'Giáo viên tiếng Anh', s: 'Trả lời và sửa luôn trong lúc nói: “đúng là I went, không phải I goed”.' },
        mCook: { t: 'Đầu bếp', s: 'Công thức nấu từ những gì có trong nhà, và nhớ ai không ăn gì.' },
        mCoach: { t: 'Huấn luyện viên', s: 'Thúc đẩy bạn, đếm hiệp và thời gian nghỉ, khen khi bạn xứng đáng.' },
        mOwn: { t: 'Tính cách của riêng bạn', s: 'Mô tả bằng lời nhân vật nên như thế nào, với bất kỳ giọng nói nào.' },
    },
};

export default words;
