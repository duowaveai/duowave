// «Возможности» (docs/plans/settings-simple.md): the page of the three features as cards, and the folds of their own pages
// (screens/set/features.tsx, screens/dictation.tsx, meetings.tsx, touch.tsx).

export default {
    // The cards
    dictation: 'Говорите, и текст встаёт туда, где курсор.',
    meetings: 'Записывает звонок и пишет, о чём договорились.',
    touch: 'Нажимает и печатает на экране по вашим словам.',
    recordings: (n: number): string => (n > 0 ? `Записей: ${n}` : 'Записей пока нет'),
    needsAccess: 'Нужно разрешение',
    unfit: 'Не для этого компьютера',
    apps: 'Приложения со своими настройками',

    // What a feature hears with
    auto: 'Автоматически',
    thisComputer: 'На этом компьютере',
    openPage: (page: string) => `Открыть «${page}»`,

    // «Диктовка»
    moreDictation: 'Язык, распознавание, микрофон, звуки, ввод текста',
    hearing: 'Слух',
    sound: 'Звук',
    input: 'Ввод',

    // «Заметки встреч»
    moreMeetings: 'Звук компьютера, язык, микрофон, вид заметок',
    recent: 'Последние',
    all: (n: number) => `Все ${n}`,
    fewer: 'Свернуть',
    transcriptAndNotes: 'Расшифровка и заметки',

    // ScreenWave
    moreTouch: 'Кто может вызывать, телефоны, заметки к приложениям',
    touchKey: 'Нажмите и скажите, что сделать.',
    change: 'Сменить',
    choose: 'Выбрать',
    works: 'Как работает',
    touchHearing: 'Слух',
    touchHearingSub: 'Команды слышит то же, что слышит вас в разговоре.',
    touchVoice: 'Голос ответа',
    touchVoiceSub: 'Тот же, которым отвечает ДиВи.',
};
