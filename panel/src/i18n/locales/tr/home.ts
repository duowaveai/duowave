// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const tr: PartialTranslation<typeof ru> = {
    modeRelay: 'Hoparlör',
    modeGateway: 'Hoparlör + sizin yapay zekânız',
    modeOwn: 'Sizin yapay zekânız',
    modeUnavailable: 'Bu mod şu an burada açılamıyor.',
    modeGroup: 'Kim cevap veriyor',
    switching: 'Geçiş yapılıyor — Hoparlör birkaç saniye içinde yeniden bağlanacak…',
    reconnecting: 'Hoparlör yeni modda yeniden bağlanıyor…',
    collapse: 'daralt',
    more: 'daha fazla',
    adminSwitches: ' Bunu bir yönetici değiştirir.',
    yandexEar: 'Hoparlörün bulut dinlemesi',
    yandexEarNote: 'Kendi dinlemeniz yokken soruyu Hoparlörün bulutu tanır, sizin yapay zekânız cevap verir. Bu sırada ses Hoparlörün bulutuna gider.',
    autoNow: (mode, reason, since, from) => `Şu an “${mode}”: ${since} beri ${reason}. Tekrar kullanılabilir olduğunda “${from}” moduna döneceğim.`,
    stayIn: (mode) => `“${mode}” modunda kal`,
    warnTitle: 'Hoparlörün sesi seçili — Hoparlörün bulutu olmadan seslenmez',
    warnText: '“Sizin yapay zekânız” modunda onun yerine bizim sesimiz konuşur (kendi ses sunucunuz yoksa Hoparlör sessiz kalır). Kendi sesinizi seçin — ya da böyle devam edin.',
    pickOwnVoice: 'Kendi sesinizi seçin',
    proceed: 'Devam et',
    cancel: 'İptal',
    whoAnswered: 'Kim ne kadar cevap verdi',
    relayObserves: '“Hoparlör” modu: Hoparlör cevap verir, DuoWave sadece izler.',
    warmingUp: 'DuoWave hazırlanıyor — bu bir saniye içinde görünecek.',
    legendOwn: 'kendi',
    legendYandex: 'Hoparlör',
    legendOff: 'kapalı',
    capabilities: (n) => `${n} ${plural(n, { one: 'yetenek', other: 'yetenek' })}`,
    sayToStation: 'Hoparlöre bir şey söyleyin — kimin cevap verdiği burada görünecek.',
    servedSince: (own, yandex) => `açıliştan beri yanıtlandı: biz — ${own} · Hoparlör — ${yandex}`,
    couldNot: (n) => ` · yanıtlanamadı — ${n}`,
    recentRequests: 'Son istekler',
    conversationHistory: 'Sohbet geçmişi',
    notYet: 'Henüz desteklenmiyor',
    allCount: (n) => `Tümü ${n}`,
    quoted: (text) => `“${text}”`,
};

export default tr;
