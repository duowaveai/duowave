// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const vi: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Có mã mời?',
    dwInviteLabel: 'Mã mời',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Áp dụng',
    dwInviteWhy: 'Nhập mã trước khi đăng nhập: quà mời chỉ được tặng ở lần đăng nhập đầu tiên trên trang.',
    dwNoCode: 'Kết nối không cần mã',

    keyUnknown: 'Tôi không nhận ra dịch vụ từ khóa này. Thêm nó trong “Cài đặt” → “Suy nghĩ”, nơi bạn có thể tự chọn dịch vụ.',
    keyUnknownNote: 'Tôi không nhận ra dịch vụ từ khóa. Hãy nhập địa chỉ của nó — bất kỳ dịch vụ nào tương thích OpenAI đều được.',
    keyUrlLabel: 'Địa chỉ dịch vụ',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Mô hình',
    keyModelPlaceholder: 'Mô hình — nếu dịch vụ không tự nêu tên',
    keyNeedsUrl: 'Nhập địa chỉ dịch vụ: nó bắt đầu bằng https://.',

    localAgain: 'Kiểm tra lại',
    localFoundNote: (model: string) => `${model} trả lời, và câu hỏi không rời khỏi nhà. Chúng tôi đã chọn nó cho bạn; để đổi, vào “Cài đặt” → “Suy nghĩ”.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} trả lời. Khi mô hình trên máy tính này im lặng, câu hỏi sẽ chuyển sang mô hình dự phòng “${title}” qua internet. Để đổi, vào “Cài đặt” → “Suy nghĩ”.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} trả lời; câu hỏi khó chuyển sang “${title}” qua internet. Để đổi, vào “Cài đặt” → “Suy nghĩ”.`,
    noBackup: 'Không dùng dự phòng',

    step: {
        waitTitle: (name: string) => `Đang chờ bạn trên trang ${name}`,
        waitNote: 'Chúng tôi đã mở trang đó trong trình duyệt. Đăng nhập và nhấn “Cho phép”. Mọi thứ ở đây tự xảy ra.',
        openAgain: 'Mở lại',
        manual: 'Không tự quay lại?',
        inviteSet: 'Mã mời đã được nhập. Quà đến cùng lần đăng nhập.',
        thinks: (model: string) => `${model} suy nghĩ`,
        connect: 'Kết nối',
        hearingList: 'Cái gì lắng nghe',
        hearCloud: 'Qua internet',
        keyOfService: (names: string) => (names ? `Cần khóa của một dịch vụ: ${names}.` : 'Cần khóa của một dịch vụ.'),
        serviceKey: 'Khóa của dịch vụ',
        keyUnknown: 'Nhìn khóa này không biết là của dịch vụ nào. Hãy kết nối dịch vụ trong cài đặt, ở trang “Trò chuyện”.',
        voiceList: 'Giọng nào trả lời',
        voiceDownload: 'tải về khi được chọn',
        voicesMore: 'Các giọng khác và giọng của bạn có trong “Cài đặt”.',
        voiceDuowaveHead: 'DuoWave theo gói đăng ký',
        voiceCloudHead: 'Qua internet',
        voiceBy: (service: string) => `${service}, qua internet`,
        voiceCloud: 'Giọng nói từ internet',
    },
};

export default vi;
