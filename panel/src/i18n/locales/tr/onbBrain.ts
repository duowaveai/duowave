// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const tr: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Davet kodunuz var mı?',
    dwInviteLabel: 'Davet kodu',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Uygula',
    dwInviteWhy: 'Giriş yapmadan önce girin: davet hediyesi yalnızca sitedeki ilk girişinizde verilir.',
    dwNoCode: 'Kodsuz bağla',

    keyUnknown: 'Bu anahtardan hizmeti tanıyamadım. “Ayarlar” → “Düşünme” bölümüne ekleyin; orada hizmeti kendiniz seçebilirsiniz.',
    keyUnknownNote: 'Bu anahtardan hizmeti tanıyamadım. Adresini girin — OpenAI uyumlu herhangi biri olur.',
    keyUrlLabel: 'Hizmet adresi',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Model',
    keyModelPlaceholder: 'Model — hizmet kendisi belirtmiyorsa',
    keyNeedsUrl: 'Hizmet adresini girin: https:// ile başlar.',

    localAgain: 'Yeniden kontrol et',
    localFoundNote: (model: string) => `${model} cevap veriyor ve sorular evden hiç çıkmıyor. Sizin için seçtik; değiştirmek için “Ayarlar” → “Düşünme” bölümüne gidin.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} cevap veriyor. Bu bilgisayardaki model cevap vermezse soru, internet üzerinden “${title}” adlı yedeğe gider. Değiştirmek için “Ayarlar” → “Düşünme” bölümüne gidin.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} cevap veriyor; zor sorular internet üzerinden “${title}” modeline gider. Değiştirmek için “Ayarlar” → “Düşünme” bölümüne gidin.`,
    noBackup: 'Yedeksiz',

    step: {
        waitTitle: (name: string) => `${name} sayfasında sizi bekliyoruz`,
        waitNote: 'Sayfayı tarayıcıda açtık. Giriş yapın ve “İzin ver” düğmesine basın. Burada her şey kendiliğinden olur.',
        openAgain: 'Yeniden aç',
        manual: 'Kendiliğinden dönmedi mi?',
        inviteSet: 'Davet kodu girildi. Hediye giriş ile birlikte gelir.',
        thinks: (model: string) => `Düşünen: ${model}`,
        connect: 'Bağla',
        hearingList: 'Ne dinliyor',
        hearCloud: 'İnternet üzerinden',
        keyOfService: (names: string) => (names ? `Bir servisin anahtarı gerekiyor: ${names}.` : 'Bir servisin anahtarı gerekiyor.'),
        serviceKey: 'Servisin anahtarı',
        keyUnknown: 'Bu anahtarın hangi servise ait olduğu anlaşılmıyor. Servisi ayarlarda, “Konuşma” sayfasında bağlayın.',
        voiceList: 'Hangi sesle cevap verir',
        voiceDownload: 'seçildiğinde iner',
        voicesMore: 'Başka sesler ve kendi sesiniz Ayarlar’da.',
        voiceDuowaveHead: 'Abonelikle DuoWave',
        voiceCloudHead: 'İnternet üzerinden',
        voiceBy: (service: string) => `${service}, internet üzerinden`,
        voiceCloud: 'İnternet üzerinden bir ses',
    },
};

export default tr;
