// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const uk: PartialTranslation<typeof ru> = {
    modelsTitle: 'Моделі та агенти',
    modelsSub: 'ChatGPT, DeepSeek та інші…',
    serviceTitle: 'Хмарний сервіс',
    alice: 'Аліса',
    columnTitle: 'Колонка',
    columnSub: 'слухає і говорить',
    computerTitle: 'Комп’ютер',
    pcOffSub: 'можна вимкнути',
    pcHelpsSub: 'допомагає',
    homeSubPc: 'колонка і комп’ютер у вашій мережі',
    captionPc: 'Слух і голос працюють удома, на комп’ютері. Назовні йде лише текст запиту до моделі та хмарного сервісу.',
    homeSubStation: 'лише колонка, без комп’ютера',
    captionStation: 'Хаб працює на самій колонці. Слухає і говорить колонка або хмара, на ваш вибір, а думає хмарна модель.',
    homeSubTogether: 'колонка і комп’ютер разом',
    captionTogether: 'Поки комп’ютер увімкнений, він розпізнає мовлення і озвучує відповіді. Коли він вимкнений, це робить хмара або колонка, тож колонка ніколи не замовкає.',
    capEar: 'Слух',
    capVoice: 'Голос',
    capConn: "Зв'язки",
    silent: 'Голосу нікуди йти: хаб працює на комп’ютері, а комп’ютер спить.',
    mapLabel: (text: string) => `Схема: куди йде голос. ${text}`,
    zoneHome: 'Дім',
    zoneCloud: 'Хмара',
    zoneCloudSub: 'через інтернет',
    legendHome: 'залишається вдома',
    legendNet: 'через інтернет',
    legendGateway: 'хаб',
    legendSettings: 'налаштування',
    hears: 'Чує',
    thinks: 'Думає',
    speaks: 'Говорить',
};

export default uk;
