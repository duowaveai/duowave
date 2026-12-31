// Тексты: screens/ask.tsx — «Спросить ИИ», проверочный разговор с моделью и инструментами серверов MCP.

export default {
    title: 'Спросить ИИ',
    aboutStation: 'Та же модель и те же инструменты, что у колонки, только без неё.',
    aboutComputer: 'Тот же разговор, что голосом, только текстом и со всеми подключёнными серверами.',
    metaModel: 'модель',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · инструментов MCP: ${tools}`,
    unreachable: 'DuoWave не отвечает. Попробуйте ещё раз.',
    questionLabel: 'Вопрос',
    placeholder: 'Например: что у нас на сегодня в Todoist?',
    ask: 'Спросить',
    restart: 'Заново',
    introStation:
        'Спросите то, что спросили бы колонку: модель ответит словами и, если нужно, вызовет инструменты подключённых серверов. Команды самой колонке здесь не выполняются.',
    introComputer:
        'Спросите то, что спросили бы голосом: модель ответит словами и, если нужно, вызовет инструменты подключённых серверов. Это тот же разговор, что по кнопке «Сказать».',
    firstWord: (seconds: string) => `Первое слово за ${seconds} с`,
    outsideText: 'текст из интернета',
    waitingServer: 'Жду ответа сервера',

    // Лист, что спрашивает перед важным шагом (screens/ask-sheet.tsx; docs/plans/landing-chat-tasks.md, §5–§7).
    sheet: {
        allow: 'Разрешить',
        decline: 'Отклонить',
        open: 'Открыть',
        keep: 'Сохранить в Документы',
        details: 'Подробнее',
        fewer: 'Скрыть подробности',
        always: 'Всегда можно',
        alwaysNote: 'Такой шаг больше не будет спрашивать.',
        savedHere: 'Сохранено на этом компьютере',
        savedHere__mac: 'Сохранено на этом Маке',
        allowed: 'Разрешено',
        declined: 'Отклонено',
        failed: 'Не вышло',
        noAnswer: 'Ответа не было',
        later: 'Не сейчас',
        putOff: 'Отложено',
        unfold: (head: string) => `Развернуть: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Разрешить это можно дома, в окне DuoWave.',
        tapOnly: 'Только нажатием',
        working: 'Отправляю ответ…',
    },
};
