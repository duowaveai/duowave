// Тексты: cards/*.

export default {
    lineLabel: (from: string, to: string, min: string, max: string) => `Линия: от ${from} до ${to}, наименьшее ${min}, наибольшее ${max}`,
    barsLabel: (values: string) => `Столбики: ${values}`,
    ready: 'готово',
    pictureMissing: (name?: string) => `Картинка не найдена${name ? `: ${name}` : ''}`,
    fieldLabel: 'Поле карточки',
    send: 'Отправить',
    progress: 'Сколько сделано',
    nothingYet: 'Пока показывать нечего.',
    notACard: (fn: string) => `Функция ${fn} вернула не карточку.`,
    loading: 'Загружаю…',
    fnFailed: (fn: string) => `${fn} не отработала`,
    loadingCard: 'Загружаю карточку…',
    // The parts `items` and `file` (cards/card.tsx, cards/file-part.tsx).
    thingsLabel: 'Вещи карточки',
    open: 'Открыть',
    saveToDocuments: 'Сохранить в «Документы»',
    fileSaved: (name: string) => `Сохранено в «Документы» как «${name}»`,
    fileGone: 'Файла уже нет',
    fileKinds: {
        pdf: 'PDF',
        table: 'таблица',
        document: 'документ',
        text: 'текст',
        slides: 'презентация',
        archive: 'архив',
        sound: 'звук',
        video: 'видео',
        file: 'файл',
    },
};
