// Тексты: screens/agent-connect.tsx — лист «Подключить агента» (docs/plans/own-agent/first-version.md).

export default {
    title: 'Подключить агента',
    lead: 'На этом компьютере или в облаке. Нужны только адрес и ключ.',
    address: 'Адрес агента',
    key: 'Ключ',
    whereTitle: 'Где взять адрес и ключ',
    whereHermes:
        'В Hermes включите API-сервер: API_SERVER_ENABLED=true и ключ не короче 16 знаков в API_SERVER_KEY. Потом запустите hermes gateway. Адрес на этом компьютере: http://127.0.0.1:8642.',
    whereOpenclaw:
        'В OpenClaw включите вход для заданий настройкой gateway.http.endpoints.chatCompletions.enabled. Ключом служит токен шлюза OpenClaw.',
    connect: 'Проверить и подключить',
    checking: 'Проверяю…',
    // Агент подключён
    speakTitle: 'Чтобы агент мог и сам заговорить',
    speakPaste: 'Вставьте это в настройки агента.',
    snippetLabel: 'Строки для настроек агента',
    keyOnce: 'Ключ показан один раз.',
    // Агент на этом компьютере, но в контейнере: там 127.0.0.1 — сам контейнер.
    boxesTitle: 'Если агент в контейнере',
    boxesLead: 'Тогда в строках выше замените адрес DuoWave на этот:',
    boxDocker: 'Docker',
    boxDockerLinux: 'Docker на Linux',
    boxWsl: 'WSL',
    cloudOnly: 'Агент в облаке пока только отвечает на задания.',
    // Встроенный агент на Mac (docs/plans/own-agent/home-agent.md, этап 1): карточка «Агент» в «Подключениях» и шаг
    // «Агент» первых шагов. Память — диск, ОЗУ — оперативная.
    own: {
        name: 'Агент',
        inVm: 'Агент работает в своей виртуальной машине с Linux. Ключи остаются в Связке ключей этого Mac.',
        needs: (disk: string, ram: string) => `Займёт около ${disk} памяти и ${ram} ОЗУ, пока работает.`,
        downloading: (done: string, total: string) => `Скачиваю машину: ${done} из ${total} МБ`,
        downloadingSome: (done: string) => `Скачиваю машину: ${done} МБ`,
        unpacking: 'Распаковываю машину',
        starting: 'Запускаю агента',
        stopping: 'Останавливаю',
        running: 'Работает на этом Mac',
        off: 'Выключен',
        failed: 'Агент не запустился.',
        retrySoon: 'Скоро попробую снова.',
        pillFailed: 'не запустился',
        progressLabel: 'Машина агента',
        turnOff: 'Выключить',
        retry: 'Повторить',
        remove: 'Удалить',
        removeTitle: 'Удалить агента с этого Mac?',
        removeText: 'Машина агента и её файлы удалятся. Чтобы включить агента снова, машину придётся скачать заново.',
        notesTitle: 'Удалить и заметки агента?',
        notesText: 'Это его заметки, навыки и прошлые разговоры. Если их оставить, агент вспомнит их, когда вы включите его снова.',
        notesDrop: 'Удалить заметки',
        notesKeep: 'Оставить заметки',
    },
};
