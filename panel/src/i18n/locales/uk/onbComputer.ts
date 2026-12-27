// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const words: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Перевірити',
        stop: 'Досить',
        idle: 'Натисніть «Перевірити» й скажіть кілька слів.',
        listening: 'Чую вас. Скажіть щось. Смужка показує, як вас чути.',
        heard: 'Все чути добре. Нікуди нічого не записується.',
        level: 'Рівень звуку',
        unavailable: 'Мікрофон тут недоступний.',
        output: 'Динаміки',
        outputSystem: 'Як у системі',
        listen: 'Послухати',
        chimed: 'Сигналу не було? Виберіть інші динаміки.',
    },
    hello: {
        listening: 'Слухаю…',
        keyOwn: 'Своя',
        keyPress: 'Натисніть клавіші…',
        atTalk: 'для розмови',
        atDictation: 'для диктування',
        atTalkHint: 'Цю клавішу тримає розмова',
        atDictationHint: 'Цю клавішу тримає диктування',
        heard: 'Почув',
        thought: 'Подумав',
        said: 'Сказав',
        pendingHeard: 'Розпізнаю…',
        pendingThought: 'Думаю…',
        pendingSaid: 'Озвучую відповідь…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} с`,
        allGood: 'Все працює. Скажіть ще щось або подивіться приклади.',
        textOnly: 'Відповідь прийшла текстом: голос ще не готовий.',
        notReady: 'Поки це готується, можна йти далі.',
    },
    tools: {
        looking: 'Шукаю інструменти на цьому комп’ютері…',
        pluginRun: 'Виконати',
        pluginCancel: 'Не треба',
        pluginRunning: 'Виконую…',
        pluginByHand: 'Виконайте їх самі в терміналі:',
        pluginElsewhere: (path: string) => `Claude Code уже знає інший плагін DuoWave з теки ${path}. Приберіть його в терміналі командами claude plugin uninstall duowave@duowave-local і claude plugin marketplace remove duowave-local, потім установіть цей.`,
        copy: 'Копіювати',
        copied: 'Скопійовано',
    },
};

export default words;
