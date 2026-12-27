// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const ur: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'دعوتی کوڈ ہے؟',
    dwInviteLabel: 'دعوتی کوڈ',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'لگائیں',
    dwInviteWhy: 'سائن ان سے پہلے داخل کریں: دعوت کا تحفہ صرف سائٹ پر آپ کے پہلے سائن ان پر ملتا ہے۔',
    dwNoCode: 'کوڈ کے بغیر جوڑیں',

    keyUnknown: 'میں اس کلید سے سروس نہیں پہچان سکا۔ اسے ”ترتیبات“ → ”ماڈل“ میں شامل کریں، وہاں آپ سروس خود چن سکتے ہیں۔',
    keyUnknownNote: 'میں کلید سے سروس نہیں پہچان سکا۔ اس کا پتہ لکھیں — کوئی بھی OpenAI-کی مطابق سروس چلے گی۔',
    keyUrlLabel: 'سروس کا پتہ',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'ماڈل',
    keyModelPlaceholder: 'ماڈل — اگر سروس خود نہ بتائے',
    keyNeedsUrl: 'سروس کا پتہ لکھیں: یہ https:// سے شروع ہوتا ہے۔',

    localAgain: 'دوبارہ جانچیں',
    localFoundNote: (model: string) => `${model} جواب دیتا ہے، اور سوالات گھر سے باہر نہیں جاتے۔ ہم نے آپ کے لیے اسے چنا ہے؛ بدلنے کے لیے ”ترتیبات“ → ”ماڈل“ جائیں۔`,
    localFoundBackup: (model: string, title: string) =>
        `${model} جواب دیتا ہے۔ جب اس کمپیوٹر کا ماڈل خاموش ہو تو سوال بیک اپ ”${title}“ کو انٹرنیٹ پر جاتا ہے۔ بدلنے کے لیے ”ترتیبات“ → ”ماڈل“ جائیں۔`,
    localFoundSmart: (model: string, title: string) =>
        `${model} جواب دیتا ہے؛ مشکل سوالات ”${title}“ کو انٹرنیٹ پر جاتے ہیں۔ بدلنے کے لیے ”ترتیبات“ → ”ماڈل“ جائیں۔`,
    noBackup: 'بغیر بیک اپ',

    step: {
        waitTitle: (name: string) => `ہم ${name} کے صفحے پر آپ کا انتظار کر رہے ہیں`,
        waitNote: 'ہم نے اسے براؤزر میں کھول دیا ہے۔ سائن ان کریں اور ”اجازت دیں“ دبائیں۔ یہاں سب کچھ خود ہو جائے گا۔',
        openAgain: 'دوبارہ کھولیں',
        manual: 'خود واپس نہیں آیا؟',
        inviteSet: 'دعوتی کوڈ داخل ہے۔ تحفہ سائن ان کے ساتھ آئے گا۔',
        thinks: (model: string) => `${model} سوچتا ہے`,
        connect: 'جوڑیں',
        hearingList: 'کیا سنتا ہے',
        hearCloud: 'انٹرنیٹ پر',
        hearCloudSub: 'OpenAI یا Groq کی کلید چاہیے۔',
        hearKey: 'OpenAI یا Groq کی کلید',
        hearKeyUnknown: 'یہ نہ OpenAI کی کلید ہے نہ Groq کی۔',
        voiceList: 'کس آواز سے جواب دے',
        voiceDownload: 'چننے پر اترے گا',
        voicesMore: 'مزید آوازیں اور آپ کی اپنی آواز ترتیبات میں ہیں۔',
        voiceCloudHead: 'انٹرنیٹ سے',
        voiceCloudSub: 'OpenAI، انٹرنیٹ پر',
        voiceCloud: 'انٹرنیٹ کی آواز',
        voiceCloudKey: 'OpenAI کی کلید چاہیے۔',
        voiceKey: 'OpenAI کی کلید',
        voiceKeyUnknown: 'یہ OpenAI کی کلید نہیں ہے۔',
    },
};

export default ur;
