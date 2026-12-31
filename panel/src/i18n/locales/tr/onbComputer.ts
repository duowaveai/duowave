// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import ru from '../ru/onbComputer';

const tr: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Kontrol et',
        stop: 'Yeter',
        idle: '«Kontrol et»e basın ve birkaç kelime söyleyin.',
        listening: 'Sizi duyuyorum. Bir şey söyleyin. Çubuk, ne kadar iyi duyulduğunuzu gösterir.',
        heard: 'İyi duyuluyorsunuz. Hiçbir yere kayıt yapılmıyor.',
        level: 'Ses seviyesi',
        unavailable: 'Mikrofon burada kullanılamıyor.',
        output: 'Hoparlörler',
        outputSystem: 'Sistemdeki gibi',
        listen: 'Dinle',
        chimed: 'Sinyal yok mu? Başka hoparlörler seçin.',
    },
    hello: {
        listening: 'Dinliyorum…',
        keyOwn: 'Kendi tuşunuz',
        keyPress: 'Tuşlara basın…',
        atTalk: 'konuşmada',
        atDictation: 'diktede',
        atTalkHint: 'Bu tuşu konuşma kullanıyor',
        atDictationHint: 'Bu tuşu dikte kullanıyor',
        heard: 'Duydu',
        thought: 'Düşündü',
        said: 'Söyledi',
        pendingHeard: 'Algılıyorum…',
        pendingThought: 'Düşünüyorum…',
        pendingSaid: 'Yanıt seslendiriliyor…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} sn`,
        allGood: 'Her şey çalışıyor. Başka bir şey söyleyin veya örneklere bakın.',
        textOnly: 'Yanıt metin olarak geldi: Ses henüz hazır değil.',
        notReady: 'Bu hazırlanırken devam edebilirsiniz.',
    },
    tools: {
        looking: 'Bu bilgisayarda araçlar aranıyor…',
        looking__mac: 'Bu Mac’te araçlar aranıyor…',
        pluginRun: 'Çalıştır',
        pluginCancel: 'Şimdi değil',
        pluginRunning: 'Çalıştırılıyor…',
        pluginByHand: 'Bunları terminalde kendiniz çalıştırın:',
        pluginMoves: 'Claude Code şu anda bu bilgisayardaki başka bir DuoWave’e bağlı. Aşağıdaki komutlar onu buraya bağlar.',
        pluginMoves__mac: 'Claude Code şu anda bu Mac’teki başka bir DuoWave’e bağlı. Aşağıdaki komutlar onu buraya bağlar.',
        copy: 'Kopyala',
        copied: 'Kopyalandı',
    },
};

export default tr;
