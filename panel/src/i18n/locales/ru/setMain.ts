// Тексты «Дома» (docs/plans/one-interface.md): карточки «Кто что делает» и что подключено (screens/who-does.tsx).

export default {
    attention: 'Нужно взглянуть',
    whereYandex: 'Яндекс',
    // Состояние справа
    broken: 'не работает',
    notChosen: 'не выбрана',
    limit: 'лимит',
    look: 'есть замечание',
    preparing: (percent: number | null) => (percent === null ? 'готовится' : `готовится, ${percent}%`),
    // Слух
    // Модель
    // «Где работает» as a choice (stage 10, item 6)
    whereHearing: 'Где распознаётся речь',
    whereVoice: 'Где звучит голос',
    whereModel: 'Где думает модель',
    whereAbout: 'Выбранное устройство работает, пока оно на связи. Когда его нет, дом берёт следующее по порядку.',
    whereHome: 'Как решит дом',
    whereHomeSub: 'По порядку Турбо в «Устройствах»',
    whereNow: 'Работает сейчас',
    whereAway: 'Не на связи',
    // Голос
    // Агент
    nobody: 'Никто',
    // Модели, которые думают: выбирает DuoWave или быстрая и умная
    modelAutoShort: 'Модели выбирает DuoWave',
    modelPair: (fast: string, smart: string) => `Быстрая ${fast}, умная ${smart}`,
    // Подключения
    connectedNone: 'Пока ничего не подключено',
    connectedMore: (names: string, more: number) => `${names} и ещё ${more}`,
    // Устройства
    // Этот компьютер
    launchAtLogin: 'Запускать при входе',
    launchAtLoginSub: 'DuoWave стартует вместе с компьютером и работает в фоне.',
    launchAtLoginSub__mac: 'DuoWave стартует вместе с Маком и работает в фоне.',
    keepAwake: 'Не давать компьютеру засыпать',
    keepAwake__mac: 'Не давать Маку засыпать',
    keepAwakeSub: 'Агент доделывает работы, пока вас нет. Экран может гаснуть.',
};
