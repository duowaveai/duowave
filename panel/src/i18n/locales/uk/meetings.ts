// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'шматок', few: 'шматки', many: 'шматків', other: 'шматки' });

const words: PartialTranslation<typeof ru> = {
    reading: 'Читаю зустрічі',
    notHere: 'Зустрічі записуються в додатку DuoWave на цьому комп’ютері.',

    recordSection: 'Запис',
    start: 'Почати запис',
    startSub: 'Записуються ваш мікрофон і звук комп’ютера, тобто співрозмовники в дзвінку. Розшифровка йде своєю чергою.',
    startSubMic: 'Записується ваш мікрофон. Розшифровка йде своєю чергою.',
    stop: 'Зупинити',
    recording: 'Йде запис',
    microphone: (name: string) => `Мікрофон: ${name}`,
    fellBack: 'Обраного мікрофона немає, слухає автоматичний.',
    withSystem: 'Звук комп’ютера теж записується.',
    withoutSystem: 'Звук комп’ютера не записується, лише мікрофон.',
    finishing: (left: number) => (left > 0 ? `Дописую розшифровку: залишилося ${left} ${pieces(left)}.` : 'Зберігаю зустріч.'),
    waitingWords: 'Слова з’являться тут, щойно їх розпізнають.',
    missed: (n: number) => `Не розпізнано ${n} ${pieces(n)}. Їхній звук є в записі.`,
    micStopped: (problem: string) => `Мікрофон перестав чути: ${problem}`,
    systemStopped: (problem: string) => `Звук комп’ютера перестав записуватися: ${problem}`,
    savingFailed: (problem: string) => `Запис не зберігається на диск: ${problem}`,
    you: 'Ви',
    others: 'Співрозмовники',

    settingsSection: 'Як записувати',
    systemSound: 'Звук комп’ютера',
    systemSoundSub: 'Голоси співрозмовників у Zoom, Meet, Telegram та інших дзвінках. Без нього запишеться лише ваш мікрофон.',
    systemSoundMac: 'Свій звук Mac записує починаючи з macOS 14.6. На цьому Mac запишеться лише мікрофон.',
    systemSoundLinux: 'На Linux звук комп’ютера поки не записується. Запишеться лише мікрофон.',
    systemSoundNo: 'Цей комп’ютер не може записати свій звук. Запишеться лише мікрофон.',
    systemSoundAsk: 'У перший раз macOS попросить дозвіл записувати звук комп’ютера.',
    languageTitle: 'Мова зустрічі',
    languageSub: 'Якою мовою говорять. Нею ж пишуться нотатки.',
    hearingTitle: 'Що розпізнає',
    hearingNote: 'Звук іде в хмару, лише якщо обрано хмару.',
    micTitle: 'Мікрофон',

    notesSection: 'Нотатки',
    templateTitle: 'Вид нотаток',
    templateSub: 'Як «Мислення» розкладе зустріч: про що говорили, що вирішили, хто що робить.',
    templates: {
        standard_meeting: 'Звичайна зустріч',
        daily_standup: 'Щоденна планерка',
        project_sync: 'Звіряння за проєктом',
        retrospective: 'Розбір минулого',
        client_call: 'Дзвінок клієнту',
    },
    notesAtEnd: 'Нотатки одразу після зустрічі',
    notesAtEndSub: 'Інакше їх роблять кнопкою «Зробити нотатки» біля зустрічі.',
    writer: (model: string) => `Нотатки пише «Мислення»: ${model}.`,
    writerAny: 'Нотатки пише «Мислення».',
    writerCloud: 'Це хмарна модель: для нотаток розшифровка йде до неї.',
    writerNone: 'Нотатки пише «Мислення», а воно поки не налаштоване.',
    openModel: 'Відкрити «Модель»',

    listSection: 'Записані зустрічі',
    listEmpty: 'Зустрічей поки немає. Почніть запис, коли почнеться дзвінок.',
    untitled: (when: string) => `Зустріч ${when}`,
    minutes: (n: number) => `${n} хв`,
    stateCut: 'Перервана',
    stateRecording: 'Пишеться',
    notesChip: 'Нотатки',
    writingChip: 'Пишуться нотатки',
    kept: 'Звук, розшифровка й нотатки зберігаються на цьому комп’ютері, в теці даних DuoWave.',

    back: 'Зустрічі',
    notFound: 'Такої зустрічі немає.',
    cut: 'Запис перервався: додаток закрився раніше. Збережено все до останньої точки збереження.',
    makeNotes: 'Зробити нотатки',
    remakeNotes: 'Зробити заново',
    writingNotes: 'Пишу нотатки…',
    noNotes: 'Нотаток поки немає.',
    notesFailed: (problem: string) => `Нотатки не вийшли: ${problem}`,
    copyNotes: 'Копіювати',
    copied: 'Скопійовано',
    transcript: 'Розшифровка',
    transcriptEmpty: 'У зустрічі не було слів.',
    reveal: (mac: boolean) => (mac ? 'Показати в Finder' : 'Показати в теці'),
    remove: 'Видалити зустріч',
    removeTitle: 'Видалити зустріч?',
    removeText: 'Звук, розшифровка й нотатки видаляться з цього комп’ютера. Повернути їх буде неможливо.',
    removeYes: 'Видалити',
};

export default words;
