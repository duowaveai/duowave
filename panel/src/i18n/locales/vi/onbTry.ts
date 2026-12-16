// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const words: PartialTranslation<typeof ru> = {
    title: 'Thử nói',
    howComputer: 'Bạn tự nói hoặc chạm vào một dòng — tôi sẽ cho bạn xem nó trông thế nào. Trong lúc DuoWave làm việc, bạn vẫn có thể nói tiếp.',
    howStation: 'Nói với Loa — kết quả sẽ hiện ở đây, trên Màn hình chính. Chạm vào một dòng để xem nó trông thế nào.',
    wake: { station: 'từ của Loa', computer: 'Deevi' },
    readyTitle: 'Vẫn chưa sẵn sàng hết',
    setupInstalling: (title: string, done: number, total: number) => `${title} vẫn đang cài: xong ${done} trên ${total}.`,
    setupWakeMeanwhile: (wake: string) => `Trong lúc đó, hãy nói “${wake}”.`,
    setupWordWaits: (word: string) => `Từ “${word}” bắt đầu hoạt động khi bạn chọn Suy nghĩ: nó chỉ được nghe trong chế độ “Loa + AI của bạn”.`,
    setupNoThinking: (name: string) => `Đã chọn nhân vật “${name}”, nhưng tạm thời Loa vẫn trả lời. Nhân vật sẽ nói khi bạn chọn Suy nghĩ.`,
    setupVoiceAway: (name: string) => `Giọng nói của “${name}” chỉ phát từ máy tính Turbo. Chưa có máy nào thì câu trả lời dùng giọng của Loa.`,
    ask: (name: string, text: string) => `“${name}, ${text}”`,

    keyAlt: '⌥',
    keySpace: 'Phím cách',
    keyBody: 'Giữ và nói, thả ra thì DuoWave suy nghĩ. Hoặc dùng nút màu chanh trong thanh dock.',
    stationChip: (name: string) => `“${name}, …”`,
    stationBody: 'Nói với Loa như bình thường. Việc gì xong sẽ hiện ở đây, trên Màn hình chính.',

    stageLabel: 'Diễn ra thế nào',
    again: 'Lần nữa',

    demos: {
        widget: { phrase: 'làm một tiện ích theo tỷ giá đô la', kind: 'tiện ích trong một phút — sau đó trò chuyện với nó' },
        game: { phrase: 'làm một trò chơi — rắn neon', kind: 'trò chơi theo mô tả — mở trong cửa sổ' },
        search: { phrase: 'tìm xem rạp đang chiếu gì', kind: 'tìm trên web — trả lời bằng giọng nói và thẻ' },
        memory: { phrase: 'nhớ giúp: Mia bị dị ứng hạt', kind: 'bộ nhớ — dùng chung cho mọi nhân vật' },
        links: { phrase: 'bạn nhớ gì về Mia?', kind: 'liên kết — ai là gì của ai' },
        sleep: {
            phrase: 'bạn hiểu ra điều gì trong đêm?',
            phraseStation: 'bạn hiểu ra điều gì trong đêm?',
            kind: 'ngủ — ban đêm DuoWave dọn dẹp',
        },
    },

    status: {
        hearing: 'Đang nghe…',
        busy: 'Đang làm, bạn cứ nói tiếp',
        done: 'Xong',
        thinking: 'Đang nghĩ…',
        asleep: 'Đang ngủ · mơ',
        awake: 'Đã thức',
        station: (status: string) => `Loa · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Tiện ích mới · đang vẽ…',
        name: 'Tỷ giá đô la',
        kind: 'tiện ích',
        price: '92,40 ₽',
        change: '▲ 0,3 % hôm nay',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ 0,1 %',
        making: 'Đang làm tiện ích “Tỷ giá đô la”…',
        ready: 'Xong. Đặt lên Màn hình chính nhé?',
        toDesk: 'Lên Màn hình chính',
        tryOn: 'Thử xem',
        landed: 'Tiện ích đã ở trên Màn hình chính. Giờ bạn có thể trò chuyện với nó.',
        talk: 'thêm đồng euro và báo tôi nếu đô la vượt 95',
        watch: 'Đã thêm euro. Đang theo dõi: tôi sẽ báo nếu đô la vượt 95 ₽',
        helpTitle: 'Bạn có thể trò chuyện với tiện ích',
        help1: 'tỷ giá bây giờ bao nhiêu?',
        help1Tail: ' — trả lời bằng giọng nói theo dữ liệu mới',
        help2: 'làm nó to hơn',
        help2Tail: ' — làm lại tiện ích: phiên bản mới lên Màn hình chính sau khoảng một phút',
        help3: 'để như cũ',
        help3Tail: ' — đưa phiên bản trước trở lại',
        helpNote: 'Tỷ giá tự cập nhật; câu trả lời bằng giọng nói dùng dữ liệu mới.',
    },

    game: {
        workshop: 'Xưởng · Rắn neon',
        codeComment: '// sân 20×20, rắn lớn lên nhờ thức ăn',
        todo1: 'Sân 20×20 và thức ăn',
        todo2: 'Điều khiển bằng phím mũi tên',
        todo3: 'Điểm và kỷ lục',
        todoCheck: 'Đang kiểm tra xem mọi thứ có chạy không…',
        name: 'Rắn neon',
        score: 'Điểm 3 · kỷ lục 12',
        keys: 'Mũi tên để lái, phím cách để tạm dừng',
        making: 'Đang làm trò chơi “Rắn neon”…',
        done: 'Xong: trò chơi đã nằm trong Ứng dụng.',
        play: 'Chơi',
    },

    search: {
        searching: 'Đang tìm trên web…',
        source1: 'lịch chiếu của thành phố',
        source2: 'website rạp chiếu phim',
        source3: 'đánh giá của khán giả',
        note: 'Bật tìm kiếm web trong Ứng dụng → Kết nối: Exa hoặc Apify — hoặc chọn một mô hình có tìm kiếm.',
        title: 'Đang chiếu',
        sources: '3 nguồn · Exa',
        film1: '“Bến cảng yên tĩnh”',
        film1About: 'tâm lý · 2 giờ 05 phút',
        film2: '“Người đưa thư giữa những vì sao”',
        film2About: 'hoạt hình · 1 giờ 32 phút',
        film3: '“Chuyến phà cuối cùng”',
        film3About: 'giật gân · 1 giờ 58 phút',
        reply: '“Hiện đang chiếu ba phim. Bạn muốn nghe về phim nào không?”',
        suggest: 'Biến điều này thành tiện ích “Lịch chiếu” nhé?',
        make: 'Làm luôn',
    },

    memory: {
        saved: 'Đã nhớ: Mia bị dị ứng hạt',
        undo: 'Hoàn tác',
        ask: 'tối nay nấu gì đây?',
        reply: '“Mì Ý với rau và phô mai — không có hạt, Mia ăn được. Gửi công thức nhé?”',
        homeTitle: 'Bộ nhớ nằm ngay trong Ngôi nhà của bạn',
        homeBody:
            'Nó được lưu và sắp xếp trên Loa hoặc máy tính, chứ không phải trên đám mây của ai khác. Mô hình đám mây chỉ nhận những gì cần cho câu trả lời — bạn xem được trong cửa sổ Bộ nhớ. Để không gửi gì cả, hãy chọn mô hình trên máy tính.',
        homeNote: 'Bộ nhớ dùng chung cho mọi nhân vật trong nhà. Bất kỳ mục nào cũng có thể xóa — “quên vụ hạt đi”.',
    },

    links: {
        main: 'Mia · con gái',
        allergy: 'dị ứng hạt · mới',
        brother: 'anh trai — Pete',
        cat: 'mèo Peach',
        birthday: 'sinh nhật — 3 tháng 3',
        infer: 'suy đoán: thức dậy lúc 7 ngày thường',
        why: 'vì sao: báo thức 7:00 năm ngày liên tiếp',
        reply: '“Mia là con gái bạn, bé bị dị ứng hạt. Anh trai là Pete, con mèo là Peach, sinh nhật là 3 tháng 3.”',
        more: 'Liên kết — ai là gì của ai, kèm ngày tháng. Màu tím là suy đoán: chấp nhận hoặc từ chối trong cửa sổ Bộ nhớ.',
    },

    sleep: {
        time: '04:00 · cả nhà đang ngủ',
        dream: 'DuoWave đang mơ: xem lại chuyện trong ngày.',
        row1: 'Đã gộp các mục trùng: “Mia không ăn hạt” và “Mia bị dị ứng”',
        row2: 'Pete chuyển trường mới — mục cũ đã đóng kèm ngày',
        row3: '“Thứ Sáu” đã thành ngày cụ thể: 21 tháng 11',
        row4: 'Đã ghi tóm tắt ngày vào nhật ký',
        title: 'Trong đêm',
        where: 'cửa sổ Bộ nhớ',
        summary: '2 mục trùng đã gộp · 1 dữ liệu lỗi thời · ngày cụ thể thay cho “thứ Sáu”',
        infer: 'suy đoán: tối thứ Sáu nhà bạn ăn pizza',
        accept: 'Chấp nhận',
        reject: 'Từ chối',
        note: 'Chế độ ngủ tắt cho đến khi bạn bật: Bộ nhớ → Cài đặt. Mọi thay đổi trong đêm đều có thể hoàn tác.',
    },

    phone: {
        widget: {
            title: 'Tiện ích “Tỷ giá đô la” đã ở trên Màn hình chính',
            body: 'Sau đó bạn trò chuyện với nó: “tỷ giá bây giờ bao nhiêu?”, “thêm euro”, “làm to hơn”.',
            grey: '',
        },
        game: {
            title: 'Trò chơi đã nằm trong Ứng dụng',
            body: 'Mở trên điện thoại với điều khiển vuốt. Muốn sửa — “làm con rắn nhanh hơn”.',
            grey: '',
        },
        search: {
            title: 'Thẻ “Đang chiếu”',
            body: 'Ba phim kèm thể loại và thời lượng, cộng câu trả lời bằng giọng nói.',
            grey: 'Bật tìm kiếm web trong Ứng dụng → Kết nối: Exa hoặc Apify — hoặc một mô hình có tìm kiếm.',
        },
        memory: {
            title: 'Đã nhớ',
            body: 'Sau đó, “tối nay nấu gì đây?” sẽ nhận câu trả lời không có hạt.',
            grey: 'Bộ nhớ nằm trong nhà, trên Loa hoặc máy tính. Mô hình đám mây chỉ nhận những gì cần cho câu trả lời.',
        },
        links: {
            title: 'Mia — con gái',
            body: 'Dị ứng hạt · anh trai Pete · mèo Peach · sinh nhật 3 tháng 3. Suy đoán: thức dậy lúc 7 ngày thường.',
            grey: '',
        },
        sleep: {
            title: 'Trong đêm',
            body: '2 mục trùng đã gộp, 1 dữ liệu lỗi thời, “thứ Sáu” thành ngày cụ thể. Suy đoán “tối thứ Sáu nhà bạn ăn pizza” — chấp nhận hoặc từ chối.',
            grey: 'Chế độ ngủ tắt cho đến khi bạn bật: Bộ nhớ → Cài đặt.',
        },
    },
};

export default words;
