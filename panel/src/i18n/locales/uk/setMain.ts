// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const uk: PartialTranslation<typeof ru> = {
    attention: 'Варто глянути',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'не працює',
    notChosen: 'не вибрана',
    limit: 'ліміт',
    look: 'є зауваження',
    preparing: (percent: number | null) => (percent === null ? 'готується' : `готується, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Де розпізнається мовлення',
    whereVoice: 'Де звучить голос',
    whereModel: 'Де думає модель',
    whereAbout: 'Вибраний пристрій працює, доки він на зв\'язку. Коли його немає, дім бере наступний за порядком.',
    whereHome: 'Як вирішить дім',
    whereHomeSub: 'За порядком Turbo в «Пристроях»',
    whereNow: 'Працює зараз',
    whereAway: 'Не на зв\'язку',
    // Voice
    // Agent
    // Connections
    nobody: 'Ніхто',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'Моделі вибирає DuoWave',
    modelPair: (fast: string, smart: string) => `Швидка ${fast}, розумна ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Поки нічого не підключено',
    connectedMore: (names: string, more: number) => `${names} і ще ${more}`,
    // Devices
    // This computer
    launchAtLogin: 'Запускати під час входу',
    launchAtLoginSub: 'DuoWave стартує разом із комп\'ютером і працює у фоні.',
    launchAtLoginSub__mac: 'DuoWave стартує разом із Mac і працює у фоні.',
    keepAwake: 'Не давати комп\'ютеру засинати',
    keepAwake__mac: 'Не давати Mac засинати',
    keepAwakeSub: 'Агент завершує роботи, поки вас немає. Екран може гаснути.',
};

export default uk;
