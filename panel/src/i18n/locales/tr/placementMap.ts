// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const tr: PartialTranslation<typeof ru> = {
    modelsTitle: 'Modeller ve ajanlar',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Bulut hizmeti',
    alice: 'Hoparlör',
    columnTitle: 'Hoparlör',
    columnSub: 'dinler ve konuşur',
    computerTitle: 'Bilgisayar',
    pcOffSub: 'kapatılabilir',
    pcHelpsSub: 'yardım ediyor',
    homeSubPc: 'hoparlör ve ağınızdaki bilgisayar',
    captionPc: 'Duyma ve ses Evinizde, bilgisayarda çalışır. Dışarıya yalnızca isteğin metni gider; Modele ve bulut hizmetine.',
    homeSubStation: 'yalnızca hoparlör, bilgisayar yok',
    captionStation: 'Hub doğrudan hoparlörde çalışır. Dinleyen ve konuşan, sizin seçiminize göre Hoparlör veya bulut; düşünen ise buluttaki Model.',
    homeSubTogether: 'hoparlör ve bilgisayar birlikte',
    captionTogether: 'Bilgisayar açıkken konuşmayı tanır ve yanıtları seslendirir. Kapalıyken bunu bulut veya Hoparlör yapar; böylece Hoparlör asla susmaz.',
    capEar: 'Duyma',
    capVoice: 'Ses',
    capConn: 'Bağlantılar',
    silent: 'Sesin gidecek yeri yok: Hub bilgisayarda çalışıyor, bilgisayar ise uyuyor.',
    mapLabel: (text: string) => `Şema: Sesin gittiği yer. ${text}`,
    zoneHome: 'Ev',
    zoneCloud: 'Bulut',
    zoneCloudSub: 'internet üzerinden',
    legendHome: 'Evde kalır',
    legendNet: 'internet üzerinden',
    legendGateway: 'Hub',
    legendSettings: 'Ayarlar',
    hears: 'Duyar',
    thinks: 'Düşünür',
    speaks: 'Konuşur',
};

export default tr;
