// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const uk: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Маєте код запрошення?',
    dwInviteLabel: 'Код запрошення',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Застосувати',
    dwInviteWhy: 'Введіть його до входу: подарунок за запрошенням дають лише при самому першому вході на сайті.',
    dwNoCode: 'Під’єднати без коду',

    keyUnknown: 'Не впізнав сервіс за цим ключем. Додайте його в «Налаштування» → «Мислення»: там сервіс можна обрати самостійно.',
    keyUnknownNote: 'Не впізнав сервіс за ключем. Введіть його адресу — підійде будь-який, сумісний з OpenAI.',
    keyUrlLabel: 'Адреса сервісу',
    keyUrlPlaceholder: 'https://api.порада.com/v1',
    keyModelLabel: 'Модель',
    keyModelPlaceholder: 'Модель — якщо сервіс не називає свою',
    keyNeedsUrl: 'Введіть адресу сервісу: вона починається з https://.',

    localAgain: 'Перевірити знову',
    localFoundNote: (model: string) => `Відповідає ${model}, запитання не залишають дому. Ми обрали її для вас; змінити можна в «Налаштування» → «Мислення».`,
    localFoundBackup: (model: string, title: string) =>
        `Відповідає ${model}. Коли модель на цьому комп’ютері мовчить, запитання йде до запасної, «${title}», через інтернет. Змінити можна в «Налаштування» → «Мислення».`,
    localFoundSmart: (model: string, title: string) =>
        `Відповідає ${model}; складні запитання йдуть до «${title}» через інтернет. Змінити можна в «Налаштування» → «Мислення».`,
    noBackup: 'Без запасної',

    step: {
        waitTitle: (name: string) => `Чекаємо вас на сторінці ${name}`,
        waitNote: 'Ми відкрили її в браузері. Увійдіть і натисніть «Дозволити». Тут усе станеться само.',
        openAgain: 'Відкрити ще раз',
        manual: 'Не повернулося само?',
        inviteSet: 'Код запрошення введено. Подарунок прийде разом із входом.',
        thinks: (model: string) => `Думає ${model}`,
        connect: 'Під’єднати',
        hearingList: 'Чим слухати',
        hearCloud: 'Через інтернет',
        keyOfService: (names: string) => (names ? `Потрібен ключ сервісу: ${names}.` : 'Потрібен ключ сервісу.'),
        serviceKey: 'Ключ сервісу',
        keyUnknown: 'За цим ключем не видно, чий він. Підключіть сервіс у налаштуваннях, на сторінці «Розмова».',
        voiceList: 'Яким голосом відповідати',
        voiceDownload: 'викачається після вибору',
        voicesMore: 'Інші голоси і власний голос є в налаштуваннях.',
        voiceDuowaveHead: 'DuoWave за підпискою',
        voiceCloudHead: 'З інтернету',
        voiceBy: (service: string) => `${service}, через інтернет`,
        voiceCloud: 'Голос із інтернету',
    },
};

export default uk;
