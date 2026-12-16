// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const uk: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Дозвольте DuoWave дві речі',
    stepAboutMac:
        'macOS питає дозвіл, перш ніж програма зможе вас чути або знаходити пристрої у домашній мережі. Натисніть «Дозволити» тут, а потім у вікні macOS.',
    stepTitleWindows: 'Windows щось блокує',
    stepAboutWindows: 'Без цього DuoWave не знайде колонку або не почує вас. Кожен рядок можна виправити кнопкою.',
    later: 'Пізніше',
    allDone: 'Усе дозволено. Рухаємось далі.',

    localNetwork: 'Локальна мережа',
    localNetworkWhy: 'Щоб знаходити колонку та інші комп’ютери вдома.',
    microphone: 'Мікрофон',
    microphoneWhy: 'Щоб чути вас, коли ви натискаєте «Сказати» або клавішу розмови.',
    microphoneWhyWindows: 'Windows вимкнув мікрофон для програм, і DuoWave вас не чує.',
    firewall: 'Брандмауер',
    firewallWhy: 'Брандмауер Windows не пускає колонку до цього комп’ютера.',
    networkProfile: 'Публічна мережа',
    networkProfileWhy: (names: string) =>
        `Мережу «${names}» в Windows позначено як публічну. У такій мережі Windows нікого не пускає до комп’ютера.`,

    granted: 'Дозволено',
    waiting: 'Чекаємо на вашу відповідь',
    ask: 'Дозволити',
    open: 'Відкрити налаштування',
    allowFirewall: 'Дозволити в брандмауері',

    noWindowMac: 'Вікна macOS не було або натиснули «Не дозволяти»? Відкрийте налаштування й увімкніть DuoWave.',
    stepsMicrophoneWindows: 'У «Параметрах» увімкніть «Доступ до мікрофона» та «Дозволити класичним програмам доступ до мікрофона».',
    stepsNetworkWindows: 'Відкрийте мережу, до якої під’єднано комп’ютер, і виберіть «Приватна мережа».',
    stepsFirewall: 'Windows попросить дозвіл адміністратора.',
    notHere: 'Кнопки працюють лише в додатку DuoWave на цьому комп’ютері.',
    failed: 'Не вийшло. Спробуйте ще раз.',

    pictureCaption: 'Так виглядає вікно macOS. Натисніть у ньому «Дозволити».',
    promptLocalNetwork: 'Дозволити «DuoWave» знаходити пристрої в локальних мережах?',
    promptLocalNetworkBody: 'Шлюз знаходить колонку у вашій домашній мережі й спілкується з нею.',
    promptMicrophone: '«DuoWave» запитує доступ до мікрофона.',
    promptMicrophoneBody: 'DuoWave чує вас, коли ви натискаєте «Сказати» або клавішу розмови, і записує голос для власного голосу.',
    promptDeny: 'Не дозволяти',
    promptAllow: 'Дозволити',

    guide: (section: string) => `Відкрийте «${section}», знайдіть DuoWave і увімкніть перемикач.`,
    guideMicrophone: 'Мікрофон',
    guideLocalNetwork: 'Локальна мережа',
    guideDone: 'Готово. Налаштування можна закрити.',
    guideClose: 'Закрити підказку',

    sectionTitle: 'Дозволи цього комп’ютера',
    sectionAbout: 'Що система має дозволити DuoWave. Галочки оновлюються самі.',
    sectionEmpty: 'На цьому комп’ютері нічого дозволяти не треба.',

    micForComputer: 'Комп’ютер слухатиме вас сам. Дозвольте мікрофон.',
};

export default uk;
