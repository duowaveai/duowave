// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const uk: PartialTranslation<typeof ru> = {
    hearingTitle: 'Хмарний слух',
    voiceTitle: 'Хмарний голос',
    hearingWindow: 'Слух у хмарі',
    voiceWindow: 'Голос у хмарі',
    hearingAbout: 'Сервіс в інтернеті розпізнає мовлення, без моделей комп’ютера й без хмари колонки. Кожна фраза йде туди окремим запитом.',
    voiceAbout: 'Сервіс в інтернеті озвучує відповіді, без моделей комп’ютера й без хмари колонки.',
    service: 'Сервіс',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Своя адреса',
    off: 'Вимкнено',
    model: 'Модель',
    voice: 'Голос',
    url: 'Адреса сервісу',
    urlHint: 'https://… /v1, сумісний з OpenAI',
    keyOf: (service: string) => `Ключ ${service}`,
    keyShared: (service: string) => `Ключ ${service} уже є: той самий, що в моделі.`,
    keySharedNote: 'Цей ключ спільний із моделлю: новий замінить і його.',
    keyOwn: 'Ключ збережено.',
    keyOptional: 'Ключ, якщо сервіс його просить',
    newKey: 'Новий ключ',
    save: 'Зберегти',
    check: 'Перевірити',
    works: 'Працює.',
    ready: 'працює',
    notReady: 'не налаштовано',
    fromEnv: 'Задано в .env DuoWave. Збережіть тут, щоб налаштовувати з панелі.',
    keyKept: 'Ключ зберігається в сховищі DuoWave.',
    adminOnly: 'Налаштовувати може лише адміністратор.',
    whereKey: 'Де взяти ключ',
    saved: 'Збережено. Працює з наступної фрази.',
};

export default uk;
