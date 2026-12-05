// Тексты «Встреч» (docs/plans/hearing-core-and-apps.md, этап 3): «Настройки» → «Встречи», запись звонка или встречи,
// её расшифровка и заметки. Русский — исходный словарь.
import { plural } from '../../format';

const pieces = (n: number) => plural(n, { one: 'кусок', few: 'куска', many: 'кусков', other: 'куска' });

export default {
    reading: 'Читаю встречи',
    notHere: 'Встречи записываются в приложении DuoWave на этом компьютере.',

    // Запись
    recordSection: 'Запись',
    start: 'Начать запись',
    startSub: 'Записываются ваш микрофон и звук компьютера, то есть собеседники в звонке. Расшифровка идёт по ходу.',
    startSubMic: 'Записывается ваш микрофон. Расшифровка идёт по ходу.',
    stop: 'Остановить',
    recording: 'Идёт запись',
    microphone: (name: string) => `Микрофон: ${name}`,
    fellBack: 'Выбранного микрофона нет, слушает автоматический.',
    withSystem: 'Звук компьютера тоже записывается.',
    withoutSystem: 'Звук компьютера не записывается, только микрофон.',
    finishing: (left: number): string => (left > 0 ? `Дописываю расшифровку: осталось ${left} ${pieces(left)}.` : 'Сохраняю встречу.'),
    waitingWords: 'Слова появятся здесь, как только их распознают.',
    missed: (n: number) => `Не распознано ${n} ${pieces(n)}. Их звук есть в записи.`,
    micStopped: (problem: string) => `Микрофон перестал слышать: ${problem}`,
    systemStopped: (problem: string) => `Звук компьютера перестал записываться: ${problem}`,
    savingFailed: (problem: string) => `Запись не сохраняется на диск: ${problem}`,
    you: 'Вы',
    others: 'Собеседники',

    // Как записывать
    settingsSection: 'Как записывать',
    systemSound: 'Звук компьютера',
    systemSoundSub: 'Голоса собеседников в Zoom, Meet, Telegram и других звонках. Без него запишется только ваш микрофон.',
    systemSoundMac: 'Свой звук Mac записывает начиная с macOS 14.6. На этом Mac запишется только микрофон.',
    systemSoundLinux: 'На Linux звук компьютера пока не записывается. Запишется только микрофон.',
    systemSoundNo: 'Этот компьютер не может записать свой звук. Запишется только микрофон.',
    systemSoundAsk: 'В первый раз macOS спросит разрешение записывать звук компьютера.',
    languageTitle: 'Язык встречи',
    languageSub: 'На каком языке говорят. На нём же пишутся заметки.',
    hearingTitle: 'Что распознаёт',
    hearingNote: 'Звук уходит в облако, только если выбрано облако.',
    micTitle: 'Микрофон',

    // Заметки
    notesSection: 'Заметки',
    templateTitle: 'Вид заметок',
    templateSub: 'Как «Мышление» разложит встречу: о чём говорили, что решили, кто что делает.',
    templates: {
        standard_meeting: 'Обычная встреча',
        daily_standup: 'Ежедневная планёрка',
        project_sync: 'Сверка по проекту',
        retrospective: 'Ретроспектива',
        client_call: 'Звонок клиенту',
    } as Record<string, string>,
    notesAtEnd: 'Заметки сразу после встречи',
    notesAtEndSub: 'Иначе их делают кнопкой «Сделать заметки» у встречи.',
    writer: (model: string) => `Заметки пишет «Мышление»: ${model}.`,
    writerAny: 'Заметки пишет «Мышление».',
    writerCloud: 'Это облачная модель: для заметок расшифровка уходит к ней.',
    writerNone: 'Заметки пишет «Мышление», а оно пока не настроено.',
    openModel: 'Открыть «Модель»',

    // Список
    listSection: 'Записанные встречи',
    listEmpty: 'Встреч пока нет. Начните запись, когда начнётся звонок.',
    untitled: (when: string) => `Встреча ${when}`,
    minutes: (n: number) => `${n} мин`,
    stateCut: 'Прервана',
    stateRecording: 'Пишется',
    notesChip: 'Заметки',
    writingChip: 'Пишутся заметки',
    kept: 'Звук, расшифровка и заметки хранятся на этом компьютере, в папке данных DuoWave.',

    // Одна встреча
    back: 'Встречи',
    notFound: 'Такой встречи нет.',
    cut: 'Запись прервалась: приложение закрылось раньше. Сохранено всё до последней точки сохранения.',
    makeNotes: 'Сделать заметки',
    remakeNotes: 'Сделать заново',
    writingNotes: 'Пишу заметки…',
    noNotes: 'Заметок пока нет.',
    notesFailed: (problem: string) => `Заметки не получились: ${problem}`,
    copyNotes: 'Скопировать',
    copied: 'Скопировано',
    transcript: 'Расшифровка',
    transcriptEmpty: 'Во встрече не было слов.',
    reveal: (mac: boolean): string => (mac ? 'Показать в Finder' : 'Показать в папке'),
    remove: 'Удалить встречу',
    removeTitle: 'Удалить встречу?',
    removeText: 'Звук, расшифровка и заметки удалятся с этого компьютера. Вернуть их будет нельзя.',
    removeYes: 'Удалить',
};
