// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const tr: PartialTranslation<typeof ru> = {
    reading: 'Okunuyor…',
    // «How it learns»
    learnTitle: 'Nasıl öğrenir',
    learn: 'Gece öğrensin',
    learnAbout:
        'Gece uyku, Sense’i veya sohbet penceresini nerede düzelttiğinizi olay günlüğünde arar ve örneklerle eşik kaydırmaları bulur — basit kurallarla, modelsiz. Bir geceyi şimdi Hafıza → Uyku’dan başlatabilirsiniz.',
    learnOff: 'Kapalı: Sense kodda yazdığı gibi karar verir.',
    apply: 'Kendiliğinden uygulasın',
    applyAbout: 'Gece bulunanlar hemen kullanılır, buradan kaldırılabilir. Kapalı — her biri “Kabul” bekler.',
    onlySee: 'Bunu yalnızca Ayarları değiştirebilen kişi değiştirebilir.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Karar bekliyor · ${n}`,
    waitingAbout: 'Kabul edilene kadar Sense bunu kullanmaz.',
    accept: 'Kabul et',
    reject: 'Reddet',
    acceptAll: 'Tümünü kabul et',
    rejectAll: 'Tümünü reddet',
    // «In use»
    inUseTitle: 'Kullanımda',
    noneInUse: 'Henüz bir şey yok: Sense kodda yazdığı gibi karar verir.',
    remove: 'Kaldır',
    reset: 'Eski haline getir',
    resetTitle: 'Eski haline getirilsin mi?',
    resetText:
        'Şu anda kullanımdaki tüm örnekler ve eşik kaydırmaları gider ve Sense yine kodda yazdığı gibi karar verir. Karar bekleyenler kalır.',
    resetOk: 'Eski haline getir',
    // An example
    forSense: 'Sense',
    forWindow: 'Sohbet penceresi',
    rights: {
        self: 'kendisi yanıt versin',
        new: 'Ajana yeni görev',
        work: 'sözü edilen İşe',
        take: 'eve dendi: al',
    },
    whys: {
        undone: 'görev hemen durduruldu',
        moved: 'sözler başka bir İşe taşındı',
        gave_away: 'yüz görevi kendisi devretti',
        asked_agent: 'Ajandan istendi',
        again: 'uyandırma kelimesiyle tekrar söylendi',
    },
    // Thresholds
    thresholdsTitle: 'Eşikler',
    thresholdsAbout:
        'Bir gece eşiği en fazla 0,05 kaydırır ve yalnızca son kaydırmasından sonra 20 karar geçince: eşiğin üstündeki yanlış seçimler onu yükseltir, hemen altında düzeltilen “kendisi” yanıtları düşürür.',
    keys: {
        agent: 'Ajana ver',
        small: (lang: string) => `Küçük Model · ${lang}`,
        seat: (lang: string) => `Sense yeri · ${lang}`,
    },
    keyAbout: {
        agent: 'Sense’in bir görevi kendiliğinden Ajana verebilmesi için ne kadar emin olması gerektiği.',
        small: 'Küçük Model’in yanıtının geçerli olması için ne kadar emin olması gerektiği.',
        seat: 'Sense yerinin Modelinin yanıtının geçerli olması için ne kadar emin olması gerektiği.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · kodda ${code}` : `${now}, kodda olduğu gibi`),
    bounds: (min: string, max: string) => `${min} ile ${max} arasında`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `eşik üstünde yanlış: ${wrong}, altında düzeltilen: ${missed}, karar: ${decisions}`,
    removeMove: (then: string) => `Kaldır — ${then} olur`,
    // «Last 7 days»
    weekTitle: 'Son 7 gün',
    weekAbout: 'Olay günlüğünden.',
    picks: 'Sözler nereye gitti',
    by: {
        sense: 'Sense',
        face: 'Yüz',
        reader: 'Cümle okuma',
        rules: 'Kurallar',
    },
    decisions: 'Sense kararları',
    corrections: 'Düzeltmeler',
    moved: 'Taşınan sözler',
    receipts: 'Dayanağı yokken “yapıldı” dendi',
    offers: 'Ajana verilmesi önerildi',
    offersLine: (yes: number, no: number, late: number) => `evet ${yes} · hayır ${no} · geç ${late}`,
    window: 'Sohbet penceresi',
    windowLine: (taken: number, dropped: number, missed: number) => ` aldı ${taken} · almadı ${dropped} · yanlışlıkla ${missed}`,
};

export default tr;
