// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversationsText = (n: number) => `${n} ${plural(n, { one: 'cuộc trò chuyện', other: 'cuộc trò chuyện' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Ngủ thủ công · ${day}, ${time}`,
    nightAt: (day: string) => `Đêm ${day}`,
    running: 'Đang chạy…',
    rolledBack: 'Đã hoàn tác. Mọi thứ nó đã làm đều trở lại như cũ.',
    didNothing: 'Không làm gì.',
    stateDone: 'xong',
    stateNothing: 'không có việc',
    stateWaiting: 'đang chờ',
    stateFailed: 'lỗi',
    orderMerge: (said: string) => `Đã gộp trùng lặp: ${said}`,
    orderClose: (said: string) => `Không còn như vậy nữa: ${said}`,
    orderPast: (said: string) => `Đã chuyển vào lịch sử: ${said}`,
    orderDate: (said: string) => `Ngày tháng thay cho “ngày mai”: ${said}`,
    orderAlias: (summary: string) => `Một tên khác: ${summary}`,
    orderImportance: (said: string) => `Đã tính lại mức quan trọng: ${said}`,
    orderRewrite: (said: string) => `Đã viết lại: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `Nhật ký: ${name} · ${day}`,
    homeSummary: (day: string) => `Tóm tắt ngày cho Ngôi nhà · ${day}`,

    offTitle: 'Sự chiêm nghiệm đang tắt',
    offAbout:
        'Bật lên, thì ban đêm Bộ nhớ sẽ suy nghĩ lại các cuộc trò chuyện trong ngày: gộp trùng lặp, đóng cái đã lỗi thời và viết bản tóm tắt của ngày. Sáng ra có báo cáo ở đây, và mọi thay đổi đều có thể hoàn tác.',
    turnOn: 'Bật',
    nights: 'Các đêm',
    sleeping: 'Đang ngủ…',
    runNow: 'Chạy giấc ngủ ngay',
    sleepAt: (time: string, owner: string) => `Giấc ngủ bắt đầu lúc ${time} theo đồng hồ của ${owner}, nếu một phần đang bật có việc.`,
    sleepingNow: 'Đang ngủ ngay bây giờ.',
    pendingList: (n: number) => `Đang chờ chiêm nghiệm: ${conversationsText(n)}.`,
    pickModel: 'Chọn Mô hình cho Bộ nhớ',
    reading: 'Đang đọc…',
    noNights: 'Chưa có đêm nào. Đêm không có trò chuyện thì trôi qua không có việc.',
    unfinished: 'chưa xong',

    nightTitle: 'Đêm',
    rollbackTitle: 'Hoàn tác đêm này?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Mọi thứ đã làm trong đêm này trở lại như cũ, và những gì đêm đã đọc, đêm sau sẽ đọc lại.'
            : parts.length === 1
              ? `Mọi thứ phần giấc ngủ “${parts[0]}” đã làm trong đêm này trở lại như cũ, và những gì nó đã đọc, đêm sau sẽ đọc lại.`
              : `Mọi thứ các phần giấc ngủ ${formatList(parts.map((part) => `“${part}”`))} đã làm trong đêm này trở lại như cũ, và những gì chúng đã đọc, đêm sau sẽ đọc lại.`,
    rollbackOk: 'Hoàn tác',
    undone: 'đã hoàn tác',
    undo: 'Hoàn tác',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `từ ${from}`,
    headManual: (day: string) => `Ngủ thủ công, ${day}`,
    headNight: (day: string) => `Đêm ${day}`,
    runningSpan: (span: string) => `Đang chạy ${span}`,
    attempts: (n: number) => `lần thử: ${n}`,
    thought: (n: number) => `đã suy nghĩ: ${conversationsText(n)}`,
    rollBackNight: 'Hoàn tác đêm',
    rolledBackAt: (time: string) =>
        `Đêm đã được hoàn tác lúc ${time}. Mọi thứ nó đã làm đều trở lại như cũ, và những gì nó đã đọc, đêm sau sẽ đọc lại.`,
    parts: 'Các phần của giấc ngủ',
    partsRunning: 'Các phần của giấc ngủ vẫn đang chạy…',
    partsSilent: 'Các phần của giấc ngủ không nói gì.',
    orderGroup: (n: number) => `Trật tự · ${n}`,
    lessonsGroup: (n: number) => `Bài học của Công việc · ${n}`,
    lessonsAbout: 'Một bài học chỉ được dùng trong các Công việc của thư mục khi đã được chấp nhận. Bài bị từ chối sẽ không bao giờ được đề xuất lại.',
    lessonAccept: 'Chấp nhận',
    lessonReject: 'Từ chối',
    lessonWaits: 'đang chờ quyết định',
    lessonAccepted: 'đã chấp nhận',
    lessonRejected: 'đã từ chối',
    lessonClosed: 'không còn như vậy nữa',
    lessonNoFolder: 'thư mục không còn nữa',
    notesGroup: (n: number) => `Tóm tắt ngày · ${n}`,
    summaryOrDiary: 'Tóm tắt hoặc nhật ký',
    nextStep: 'Kết luận, bài học của các nhân vật và kế hoạch cho ngày mai sẽ xuất hiện ở bước tiếp theo của sự chiêm nghiệm.',

    cloudTitle: 'Suy nghĩ trên đám mây?',
    cloudText: (title: string) => `Các cuộc trò chuyện mà Bộ nhớ suy nghĩ sẽ được gửi tới ${title}. Mô hình tại nhà thì không cần điều này.`,
    cloudOk: 'Cho phép',
    brainName: 'Mô hình của câu trả lời',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, đang suy nghĩ ${where}`,
    whereCloud: 'trên đám mây. Những gì nó suy nghĩ sẽ được gửi đến đó.',
    whereHome: 'tại nhà. Không có gì ra ngoài.',
    noHomeModel: 'Không có Mô hình nào ở nhà, nên Bộ nhớ đang chờ. Hãy chọn một Mô hình trên đám mây trong danh sách hoặc thêm một Mô hình ở nhà.',
    noBrainModel: 'Chưa chọn Mô hình nào trên trang “Mô hình”, nên Bộ nhớ đang chờ.',
    modelGone: 'Mô hình này không còn trên trang “Mô hình” nữa, nên Bộ nhớ đang chờ. Hãy chọn Mô hình khác.',
    modelTitle: 'Mô hình cho Bộ nhớ',
    modelAbout:
        'Nó suy nghĩ thay cho Bộ nhớ: sự chiêm nghiệm ban đêm, rồi duyệt lại các cuộc trò chuyện. Nó được chọn riêng với Mô hình của câu trả lời, ở nhà hoặc trên đám mây.',
    addHomeModel: 'Mô hình ở nhà được thêm trên trang “Mô hình”: Ollama hoặc LM Studio trên máy tính này.',
    optionHome: 'Của mình, ở nhà',
    optionHomeIs: (title: string, model: string) => `Của mình, ở nhà: ${title}, ${model}`,
    optionBrain: 'Giống Mô hình của câu trả lời',
    optionBrainIs: (title: string, model: string) => `Giống Mô hình của câu trả lời: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Ở nhà',
    groupCloud: 'Trên đám mây',
    notInBrain: (model: string) => `${model}: không có trên trang “Mô hình”`,

    settingsTitle: 'Giấc ngủ và sự chiêm nghiệm',
    waitingHere: 'Nó đang chờ Mô hình cho Bộ nhớ. Mô hình được chọn ở trên, trong “Cách nó ghi nhớ”.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Mô hình cho Bộ nhớ ${title}, ${model}, suy nghĩ ${cloud ? 'trên đám mây' : 'tại nhà'}.`,
    sleepLabel: 'Giấc ngủ',
    sleepAbout: (owner: string, zone: string | null) =>
        `Ban đêm, vào giờ yên tĩnh theo đồng hồ của ${owner}${zone ? ` (${zone})` : ''}, nếu một phần đang bật có việc.`,
    sleepTimeLabel: 'Giờ ngủ',
    runNowTitle: 'Ngủ ngay',
    runNowAbout: 'Chạy giấc ngủ mà không cần chờ đến đêm.',
    runShort: 'Chạy',
    reflection: 'Sự chiêm nghiệm',
    reflectionDefault: 'Tắt theo mặc định.',
    reflectionAbout:
        'Ban đêm nó suy nghĩ lại các cuộc trò chuyện trong ngày. Sáng ra có báo cáo trong “Qua đêm”, mọi thay đổi đều có thể hoàn tác, và cả đêm có thể được hoàn tác.',
    partOrder: 'Trật tự',
    partOrderAbout:
        'Gộp trùng lặp, đóng cái đã lỗi thời, liên kết các tên khác, đổi “ngày mai” thành ngày tháng, chuyển quá khứ vào lịch sử và tính lại mức quan trọng.',
    partDay: 'Tóm tắt ngày',
    partDayAbout: 'Viết bản tóm tắt ngắn cho Ngôi nhà và một mục trong nhật ký của nhân vật đã nói, bằng giọng của nhân vật đó.',
    workLessons: 'Bài học của Công việc',
    workLessonsDefault: 'Tắt theo mặc định.',
    workLessonsAbout:
        'Ban đêm nó đọc những gì đã xảy ra trong các thư mục Công việc trong ngày và đề xuất bài học: ở đây chạy kiểm thử thế nào, chỗ nào có bẫy, người ta đã sửa gì. Sáng ra bạn chấp nhận hoặc từ chối chúng trong “Qua đêm”.',
    senseLessons: 'Sense học hỏi',
    senseLessonsDefault: 'Tắt theo mặc định.',
    senseLessonsAbout:
        'Ban đêm nó tìm trong nhật ký sự kiện xem bạn đã sửa Sense và cửa sổ trò chuyện ở đâu, rồi đề xuất ví dụ và dịch chuyển ngưỡng. Chúng được chấp nhận trong Cài đặt → Sense.',
    senseGroup: (n: number) => `Sense học hỏi · ${n}`,
    senseAbout: 'Những gì nó tìm thấy chỉ được dùng khi đã được chấp nhận trong Cài đặt → Sense (hoặc khi bật “Tự áp dụng” ở đó).',
    senseStates: {
        proposed: 'đang chờ quyết định',
        applied: 'đang dùng',
        rejected: 'đã từ chối',
        removed: 'đã gỡ',
        reset: 'đã trả lại như cũ',
        rolled_back: 'đã hoàn tác',
        gone: 'không còn lưu nữa',
    },
    senseWindow: 'cửa sổ',
    nextStepShort: 'Kết luận, bài học của các nhân vật và kế hoạch cho ngày mai sẽ xuất hiện ở bước tiếp theo.',
};

export default words;
