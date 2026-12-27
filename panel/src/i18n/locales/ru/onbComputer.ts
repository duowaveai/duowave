// Первые шаги на своём компьютере без колонки (docs/plans/onboarding-computer.md): старт, микрофон, ваш ИИ, первая
// фраза, агент на Mac, инструменты. Шаги колонки — в onboarding.ts и соседних файлах.

import { plural } from '../../format';

export default {
    mic: {
        check: 'Проверить',
        stop: 'Хватит',
        idle: 'Нажмите «Проверить» и скажите пару слов.',
        listening: 'Слышу вас. Скажите что-нибудь. Полоска показывает, как вас слышно.',
        heard: 'Всё слышно. Запись нигде не сохраняется.',
        level: 'Уровень звука',
        unavailable: 'Микрофон здесь недоступен.',
        output: 'Динамики',
        outputSystem: 'Как в системе',
        listen: 'Послушать',
        chimed: 'Сигнала не было? Выберите другие динамики.',
    },
    hello: {
        listening: 'Слушаю…',
        keyOwn: 'Своя',
        keyPress: 'Нажмите клавиши…',
        atTalk: 'у разговора',
        atDictation: 'у диктовки',
        atTalkHint: 'Эту клавишу держит разговор',
        atDictationHint: 'Эту клавишу держит диктовка',
        heard: 'Услышал',
        thought: 'Подумал',
        said: 'Сказал',
        pendingHeard: 'Распознаю…',
        pendingThought: 'Думаю…',
        pendingSaid: 'Озвучиваю ответ…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1).replace('.', ',')} с`,
        allGood: 'Всё работает. Скажите ещё что-нибудь или посмотрите примеры.',
        textOnly: 'Ответ пришёл текстом: голос ещё не готов.',
        notReady: 'Пока это готовится, можно идти дальше.',
    },
    tools: {
        looking: 'Ищу инструменты на этом компьютере…',
        pluginRun: 'Выполнить',
        pluginCancel: 'Не надо',
        pluginRunning: 'Выполняю…',
        pluginByHand: 'Выполните их сами в терминале:',
        pluginElsewhere: (path: string) => `Claude Code уже знает другой плагин DuoWave из папки ${path}. Уберите его в терминале командами claude plugin uninstall duowave@duowave-local и claude plugin marketplace remove duowave-local, потом установите этот.`,
        copy: 'Скопировать',
        copied: 'Скопировано',
    },
};
