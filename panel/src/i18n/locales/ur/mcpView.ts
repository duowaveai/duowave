// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const ur: PartialTranslation<typeof ru> = {
    closed: 'ونڈو بند ہو گئی',
    stopped: 'ونڈو بہت زیادہ لکھ رہی تھی، اس لیے اسے روک دیا گیا۔',
    failed: (why: string) => `ونڈو نہیں کھلی۔ ${why}`,
    fullscreen: 'پوری اسکرین',
    inline: 'پوری اسکرین سے نکلیں',
    close: 'ونڈو بند کریں',
    frameTitle: (tool: string, server: string) => `ونڈو ”${tool}“، سرور ”${server}“`,
    asked: (list: string) => `ونڈو کو مزید پتے چاہئیں: ${list}۔ آپ انہیں ”کنکشنز“ میں اجازت دے سکتے ہیں۔`,
    callTitle: 'ونڈو ایک ٹول چلانے کی درخواست کرتی ہے',
    callOk: 'چلائیں',
    messageTitle: 'ونڈو بات چیت میں لکھنا چاہتی ہے',
    messageOk: 'بھیجیں',
    linkTitle: 'لینک کھولیں؟',
    linkText: (server: string, url: string) => `”${server}“ کی ونڈو ${url} کھولتی ہے`,
    linkOk: 'کھولیں',
    declined: 'شخص نے اتفاق نہیں کیا۔',
    appFrameTitle: (title: string) => `ونڈو ”${title}“`,
    appFailed: (why: string) => `ونڈو نہیں کھلی: ${why}`,
    appNoResources: 'ایپ کی ونڈو وسائل نہیں پڑھتی۔ ڈیٹا ایپ کے فنکشن سے لیں۔',
    appFileTooBig: 'تصویر ونڈو کے لیے بہت بڑی ہے۔',
};

export default ur;
