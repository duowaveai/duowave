// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const uk: PartialTranslation<typeof ru> = {
    hearing: 'Слух',
    voice: 'Голос',
    whereHear: 'Де розпізнавати',
    whereHearLabel: 'Де розпізнавати мовлення',
    whereSpeak: 'Де озвучувати',
    whereSpeakLabel: 'Де озвучувати відповіді',
    sideHere: 'На комп’ютері',
    sideCloud: 'У хмарі',
    bridge: 'Слухати через інтернет, поки завантажується',
    cloudService: 'Сервіс у хмарі',
    modelServing: 'Слухає зараз',
    modelBetter: 'Точніша для вашої мови',
    modelFirst: 'Перша для вашої мови',
    modelSub: (note: string, mb: number) => `${note}, ${mb} МБ`,
    modelReady: 'завантажена',
    choose: 'Обрати',
    download: 'Завантажити',
    chooseModel: (title: string) => `Обрати ${title}`,
    downloadModel: (title: string) => `Завантажити ${title}`,
    languageNeeds: (language: string) => `Для мови «${language}» потрібна інша модель`,
    languageNeedsSub: 'Вона завантажиться один раз і запуститься сама',
    allHearing: 'Усі моделі слуху',
    hearingModels: 'Моделі слуху',
    where: 'Де працює',
    whereCloud: 'У хмарі',
    whereYandex: 'Хмара колонки',
    whereNone: 'Поки ніде',
    answerVoice: 'Голос відповіді',
    change: 'Змінити',
    noVoice: 'Голосу немає',
    aliceVoice: 'Колонка',
    cloudVoice: 'Хмарний голос',
    computerVoice: 'Голос комп’ютера',
    reading: 'Читаю, що зараз чує й говорить',
    samplePhrase: 'Привіт! Так звучить голос, яким я відповідаю.',
};

export default uk;
