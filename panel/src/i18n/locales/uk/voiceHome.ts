// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const uk: PartialTranslation<typeof ru> = {
    pageVoice: 'Голос',
    pageVoiceSub: 'Хто говорить, модель, свій голос',
    pageHearing: 'Слух',
    pageHearingSub: 'Чим слухає, модель, слово',

    waitTitle: 'Голос чекає',
    waitPill: (name: string) => `${name} чекає вашого рішення`,
    waitPillFailed: (name: string) => `${name}: голос не запустився`,
    waitPillModel: (name: string, model: string) => `${name}: встановлюю ${model}`,
    waitPillAnyModel: (name: string) => `${name}: встановлюю модель голосу`,
    waitPillBackup: (name: string) => `${name}: встановлюю запасний голос`,
    backupCant: (name: string) => `Голос ${name} на цьому комп'ютері не запуститься.`,
    backupCant__mac: (name: string) => `Голос ${name} на цьому Mac не запуститься.`,
    backupInstall: (name: string, voice: string) => `Встановлюю запасний голос ${voice}. Тут ${name} говоритиме ним.`,
    backupChip: (name: string) => `${name} · запасний голос`,
    waitPillFile: (name: string) => `${name}: завантажую голос`,
    waitPillImprint: (name: string) => `${name}: знімаю голос`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Голос чекає вашого рішення',
    waitOn: (computer: string) => `на «${computer}»`,
    waitMeanwhile: 'Поки ви не відповісте, говорить попередній голос.',
    waitLater: 'Вирішити пізніше',
    waitAdminOnly: 'Відповісти може власник.',

    modelTitle: (name: string) => `Модель голосу «${name}»`,
    modelSub: (computer: string) => `Звучить на «${computer}»`,
    modelNow: (engine: string, state: string) => `Зараз ${engine}, ${state}`,
    modelApply: (engine: string) => `Перемкнути на ${engine}`,
    modelApplied: 'Вибір збережено: модель установиться на комп’ютері, а голос перемкнеться сам.',
    modelAway: 'Комп’ютер з голосом не на зв’язку. Модель можна вибрати, коли він повернеться.',
    modelNone: 'На комп’ютері немає моделі, на якій цей голос може звучати, тому говорить запасний.',
    modelNoRoom: (list: string, free: string) => `На диск не вміщуються: ${list}. Вільно ${free} ГБ.`,
    ownHereOnly: 'Свій голос записують на комп’ютері Turbo. Відкрийте DuoWave на ньому: «Налаштування» → «ДіВі».',

    ownRowSub: 'Голос із вашого запису',
    ownCount: (n: number) => `Знято голосів: ${n}`,
    ownCreate: 'Створити свій голос',

    computerVoices: 'Голоси комп’ютера',
    computerHearing: 'Слух комп’ютера',

    wordTitle: 'Слово пробудження',
    wordsTitle: 'Слова',
    wordIs: (word: string) => `Відгукується на «${word}».`,
    wordDefault: (word: string) => `Відгукується на «${word}», як із коробки.`,
    wordAbout: 'Своє слово приходить разом із персонажем. Слів поки немає, їх можна знайти в каталозі.',
    wordAboutMany: 'Слухає одне слово: увімкніть інше, і попереднє вимкнеться. Вимкнене слово не займає пам’ять колонки.',
    wordAliceOnly: (word: string) => `Лише «${word}»`,
    wordListening: 'Слухає',
    wordOff: 'Вимкнено',
    wordTurnOn: 'Увімкнути',
    wordTurnOff: 'Вимкнути',
    wordFind: 'Знайти слово',
    wordRemoveAll: 'Прибрати всі слова',
    wordRemoveAllTitle: 'Прибрати всі слова?',
    wordRemoveAllText: 'Слова зітруться з колонки, і звільниться її пам’ять. Колонка відгукуватиметься на своє слово. Слова можна повернути з каталогу.',
    wordOpen: 'Вибрати персонажа',

    briefTitle: 'Голос і слух',
    briefVoice: 'Голос',
    briefHearing: 'Слух',
    briefVoiceAbout: 'Хто говорить, модель, свій голос',
    briefHearingAbout: 'Модель розпізнавання',

    onbOwnTitle: 'Або ваш голос',
    onbOwnAbout: 'Колонка може відповідати вашим голосом: прочитайте вголос хвилину тексту, і голос буде готовий за хвилину.',
    onbOwnCreate: 'Створити свій голос',
    onbOwnOn: 'Готово: колонка говорить вашим голосом.',
    onbOwnStationMissed: (problem: string) => `Голос готовий, але колонка не перемкнулася: ${problem}. Перемкніть її в «Налаштування» → «ДіВі».`,
};

export default uk;
