// Тексты одного интерфейса (docs/plans/one-interface.md): setChar, страницы «Персонаж» и «Память».

export default {
    // Готовые манеры: наборы трёх регуляторов (screens/manners.ts), как на доске PcPersona.
    manners: {
        usual: 'Обычный',
        shorter: 'Короче',
        longer: 'Подробнее',
        jokes: 'С шутками',
        stricter: 'Строже',
    },
    /** Under «Как отвечает», over the ready manners: what a press does to the regulators below. */
    mannersNote: 'Кнопка ставит сразу три настройки ниже. Любую можно поменять и отдельно.',
    // «Все персонажи»
    path: 'Путь',
    allTitle: 'Все персонажи',
    allLead: 'Кто может отвечать. Выбранный отвечает со следующего вопроса.',
};
