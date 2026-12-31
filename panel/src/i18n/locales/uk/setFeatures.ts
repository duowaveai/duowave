// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Говоріть, і текст з’явиться там, де курсор.',
    meetings: 'Записує дзвінок і пише, про що домовилися.',
    touch: 'Натискає й друкує на екрані за вашими словами.',
    needsAccess: 'Потрібен дозвіл',
    unfit: 'Не для цього комп’ютера',
    unfit__mac: 'Не для цього Mac',
    recordings: (n: number): string => (n > 0 ? `Записів: ${n}` : 'Записів поки немає'),

    // What a feature hears with
    auto: 'Автоматично',
    thisComputer: 'На цьому комп’ютері',
    thisComputer__mac: 'На цьому Mac',
    openPage: (page: string) => `Відкрити «${page}»`,

    // Dictation
    moreDictation: 'Мова, розпізнавання, мікрофон, звуки, введення тексту',
    hearing: 'Слух',
    sound: 'Звук',
    input: 'Введення',

    // Meeting notes
    moreMeetings: 'Звук комп’ютера, мова, мікрофон, вид нотаток',
    moreMeetings__mac: 'Звук Mac, мова, мікрофон, вид нотаток',
    recent: 'Останні',
    all: (n: number) => `Усі ${n}`,
    fewer: 'Показати менше',
    transcriptAndNotes: 'Розшифровка й нотатки',

    // ScreenWave
    moreTouch: 'Хто може викликати, телефони, нотатки до додатків',
    touchKey: 'Натисніть і скажіть, що зробити.',
    change: 'Змінити',
    choose: 'Вибрати',
    works: 'Як це працює',
    touchHearing: 'Слух',
    touchHearingSub: 'Команди чує те саме, що чує вас у розмові.',
    touchVoice: 'Голос відповідей',
    touchVoiceSub: 'Той самий, яким відповідає ДіВі.',
};

export default words;
