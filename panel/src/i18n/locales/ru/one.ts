// Тексты: один интерфейс (docs/plans/one-interface.md): каркас, док, лицо персонажа, «Приложения», рамка настроек.

export default {
    // Места дока
    chat: 'Чат',
    projects: 'Проекты',
    apps: 'Приложения',
    settings: 'Настройки',
    generalChat: 'Общий чат',
    // «Приложения»
    appsViews: 'Виды приложений',
    desk: 'Стол',
    list: 'Список',
    catalog: 'Каталог',
    workshop: 'Мастерская',
    fromApp: 'Из приложения',
    // Док и лицо
    dockHint: (key: string) => `Держите ${key} в любой программе или нажмите микрофон.`,
    dockHintNoKey: 'Нажмите микрофон, чтобы сказать.',
    faceCalm: 'Ничего не ждёт',
    // Панель персонажа
    facePanel: (name: string) => `${name} и работы`,
    faceTabs: 'Разделы панели',
    tabWorks: 'Работы',
    tabCan: 'Доступ',
    tabHistory: 'История',
    tabPersona: 'Персонаж',
    closePanel: 'Закрыть панель',
    // Рамка настроек
    settingsList: 'Разделы настроек',
    groupAgent: 'Агент',
    groupHome: 'Дом',
    groupSystem: 'Система',
    pages: {
        overview: { title: 'Обзор', lead: 'Всё ли работает и что подключено.' },
        model: { title: 'Модель', lead: 'Какой ИИ отвечает и чем вы за него платите.' },
        voice: { title: 'Голос и слух', lead: 'Как DuoWave вас слышит и каким голосом отвечает.' },
        character: { title: 'Персонаж', lead: 'Кто отвечает, его манера и слово.' },
        memory: { title: 'Память', lead: 'Что DuoWave помнит о вас и о доме.' },
        agent: { title: 'Агент', lead: 'Делает работы сам: ищет, читает, пишет.' },
        connections: { title: 'Подключения', lead: 'Сервисы и программы, которыми DuoWave может пользоваться.' },
        devices: { title: 'Устройства', lead: 'Что есть в доме и что каждое делает.' },
        access: { title: 'Люди и доступ', lead: 'Кто входит в пульт и что ему можно.' },
        look: { title: 'Оформление', lead: 'Тема, язык и стол.' },
        privacy: { title: 'Приватность', lead: 'Что уходит из дома и сколько хранится разговор.' },
        updates: { title: 'Обновления и копии', lead: 'Новые версии и резервные копии.' },
        developer: { title: 'Для разработчиков', lead: 'Слой разработчика и его скрытые возможности.' },
    } as Record<string, { title: string; lead: string }>,
    // «Обзор»
    now: 'Сейчас',
    thisComputer: 'Этот компьютер',
    // «Приватность»
    privacyWhat: 'Что можно посмотреть',
};
