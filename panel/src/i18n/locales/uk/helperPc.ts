// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/helperPc.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/helperPc';

const uk: PartialTranslation<typeof ru> = {
    watchTitle: 'Слідкую за колонкою',
    reportTitle: 'Звіт для розробників',
    reportAbout: 'Щось не працює — зберіть звіт і надішліть нам. У ньому версія, система і кінець журналу; паролі, ключі, домашня тека, ваше ім’я та пошту вилучено.',
    reportCollect: 'Зібрати звіт',
    reportCopied: 'Звіт скопійовано — вставте його в лист або повідомлення.',
    reportSelect: 'Не вдалося скопіювати: виділіть текст нижче та скопіюйте його.',
    modelsLabel: 'Моделі на цьому комп’ютері',
    hearingTitle: 'Слух на цьому комп’ютері',
    hearingTitle__mac: 'Слух на цьому Mac',
    hearingAbout: 'моделі розпізнавання, які колонка бере у комп’ютера',
    hearingAbout__mac: 'моделі розпізнавання, які колонка бере у Mac',
    voicesTitle: 'Голоси на цьому комп’ютері',
    voicesTitle__mac: 'Голоси на цьому Mac',
    voicesAbout: 'готові та власні, якими колонка говорить через комп’ютер',
    sharesTitle: 'Що цей комп’ютер дає дому',
    sharesNothing: 'зараз нічого не підключено',
    sharesSensitive: 'Вимкнено за замовчуванням: дім отримує камеру, мікрофон і пристрої-«клавіатури», лише якщо ввімкнути їх тут.',
    sharesAdminOnly: 'Змінювати може лише власник.',
};

export default uk;
