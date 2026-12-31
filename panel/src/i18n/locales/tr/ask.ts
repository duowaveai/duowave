// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const tr: PartialTranslation<typeof ru> = {
    title: "Yapay zekâya sor",
    aboutStation: 'Hoparlörle aynı Model ve araçlar, sadece kendisi olmadan.',
    aboutComputer: 'Sesli yapılanla aynı sohbet, sadece yazıyla ve tüm bağlı sunucularla.',
    metaModel: 'model',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP araçları: ${tools}`,
    unreachable: 'DuoWave yanıt vermiyor. Yeniden deneyin.',
    questionLabel: 'Soru',
    placeholder: 'Örneğin: bugün Todoist’te neler var?',
    ask: 'Sor',
    restart: 'Baştan başla',
    introStation:
        'Hoparlöre soracağınız şeyi sorun: Model sözle yanıt verir ve gerekirse bağlı sunucuların araçlarını çağırır. Hoparlörün kendisine verilen komutlar burada çalıştırılmaz.',
    introComputer:
        'Sesli soracağınız şeyi sorun: Model sözle yanıt verir ve gerekirse bağlı sunucuların araçlarını çağırır. Bu, “Söyle” düğmesiyle yapılanla aynı sohbettir.',
    firstWord: (seconds: string) => `İlk kelime ${seconds} sn`,
    outsideText: 'internetten metin',
    waitingServer: 'Sunucu yanıtı bekleniyor',

    sheet: {
        allow: 'İzin ver',
        decline: 'Reddet',
        open: 'Aç',
        keep: 'Belgeler’e kaydet',
        details: 'Ayrıntılar',
        fewer: 'Ayrıntıları gizle',
        always: 'Her zaman izinli',
        alwaysNote: 'Böyle bir adım bir daha sormayacak.',
        savedHere: 'Bu bilgisayara kaydedildi',
        savedHere__mac: 'Bu Mac’e kaydedildi',
        allowed: 'İzin verildi',
        declined: 'Reddedildi',
        failed: 'Olmadı',
        noAnswer: 'Yanıt gelmedi',
        later: 'Şimdi değil',
        putOff: 'Ertelendi',
        unfold: (head: string) => `Aç: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Buna evde, DuoWave penceresinde izin verebilirsiniz.',
        tapOnly: 'Yalnızca dokunarak',
        working: 'Yanıt gönderiliyor…',
    },
};

export default tr;
