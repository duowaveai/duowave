// Права приложения словами — в каталоге до установки и в листе «Разрешить всё» окна приложения (этап 9 плана «Ленты»).
// Слова — из словаря (`tr.share.right*`), читаются при обращении: язык меняется без перезагрузки.

import { mcpRightWords } from '../bus/mcp-titles';
import { tr } from '../i18n';

function words(right: string): string | undefined {
    switch (right) {
        case 'call:system/brain':
            return tr.share.rightBrain;
        case 'call:system/voice':
            return tr.share.rightVoice;
        case 'call:system/voice/cloud':
            return tr.share.rightVoiceCloud;
        case 'call:system/notify':
            return tr.share.rightNotify;
        case 'call:system/schedule':
            return tr.share.rightSchedule;
        case 'call:system/memory':
            return tr.share.rightMemory;
        case 'call:system/publish':
            return tr.share.rightPublish;
        case 'call:system/hearing':
            return tr.share.rightHearing;
        case 'call:system/smart-home':
            return tr.share.rightSmartHome;
        case 'call:system/content':
            return tr.share.rightContent;
        case 'call:system/mic':
            return tr.share.rightMic;
        case 'call:system/activator':
            return tr.share.rightActivator;
        default:
            return undefined;
    }
}

/** Одно право словами: «модель «Мозга»: пишет тексты», «сеть: api.example.com». */
export function rightWords(right: string): string {
    if (right.startsWith('net:')) return tr.share.rightNet(right.slice(4));
    return words(right) ?? mcpRightWords(right)?.title ?? right;
}
