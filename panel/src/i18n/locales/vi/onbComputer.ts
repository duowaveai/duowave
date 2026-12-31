// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const words: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Kiểm tra',
        stop: 'Dừng',
        idle: 'Bấm Kiểm tra và nói vài từ.',
        listening: 'Tôi nghe thấy bạn. Hãy nói gì đó. Thanh hiển thị mức độ nghe rõ của bạn.',
        heard: 'Bạn được nghe rất rõ. Không ghi âm ở bất kỳ đâu.',
        level: 'Mức âm thanh',
        unavailable: 'Micro không khả dụng ở đây.',
        output: 'Loa',
        outputSystem: 'Như trong hệ thống',
        listen: 'Nghe thử',
        chimed: 'Không nghe thấy tiếng chuông? Hãy chọn Loa khác.',
    },
    hello: {
        listening: 'Đang nghe…',
        keyOwn: 'Tự chọn',
        keyPress: 'Bấm các phím…',
        atTalk: 'dành cho trò chuyện',
        atDictation: 'dành cho nhập bằng giọng nói',
        atTalkHint: 'Phím này đang được dùng để trò chuyện',
        atDictationHint: 'Phím này đang được dùng để nhập bằng giọng nói',
        heard: 'Đã nghe',
        thought: 'Đã nghĩ',
        said: 'Đã nói',
        pendingHeard: 'Đang nhận diện…',
        pendingThought: 'Đang nghĩ…',
        pendingSaid: 'Đang đọc câu trả lời…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} giây`,
        allGood: 'Mọi thứ đều chạy. Hãy nói gì đó khác hoặc xem các ví dụ.',
        textOnly: 'Câu trả lời đến dưới dạng văn bản: Giọng nói chưa sẵn sàng.',
        notReady: 'Trong lúc chờ, bạn có thể tiếp tục.',
    },
    tools: {
        looking: 'Đang tìm công cụ trên máy tính này…',
        looking__mac: 'Đang tìm công cụ trên máy Mac này…',
        pluginRun: 'Chạy',
        pluginCancel: 'Để sau',
        pluginRunning: 'Đang chạy…',
        pluginByHand: 'Tự chạy chúng trong terminal:',
        pluginMoves: 'Claude Code hiện đang kết nối với một DuoWave khác trên máy tính này. Các lệnh bên dưới sẽ chuyển nó về đây.',
        pluginMoves__mac: 'Claude Code hiện đang kết nối với một DuoWave khác trên máy Mac này. Các lệnh bên dưới sẽ chuyển nó về đây.',
        copy: 'Sao chép',
        copied: 'Đã sao chép',
    },
};

export default words;
