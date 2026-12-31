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
    notifications: 'Сповіщення',
    notificationsWhy: 'Щоб сказати, коли завдання готове або ДіВі потрібна ваша відповідь.',
    accessibility: 'Універсальний доступ',
    accessibilityWhy: 'Щоб вставляти надиктований текст у будь-яку програму.',
    screenRecording: 'Запис екрана',
    screenRecordingWhy: 'Щоб керувати екраном голосом: DuoWave бачить, куди натиснути.',
    firewall: 'Брандмауер',
    firewallWhy: 'Брандмауер Windows не пускає до цього комп’ютера інші пристрої: колонку, телефон, другий комп’ютер.',
    firewallWhyLinux: 'Брандмауер (ufw або firewalld) не пускає колонку, телефон і хаб до цього комп’ютера й заважає їх знайти.',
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
    stepsFirewallLinux: 'Система попросить пароль. DuoWave відкриє свій порт і пошук пристроїв лише для домашніх мереж.',
    notHere: 'Кнопки працюють лише в додатку DuoWave на цьому комп’ютері.',
    notHere__mac: 'Кнопки працюють лише в додатку DuoWave на цьому Mac.',
    failed: 'Не вийшло. Спробуйте ще раз.',

    pictureCaption: 'Так виглядає вікно macOS. Натисніть у ньому «Дозволити».',
    promptLocalNetwork: 'Дозволити «DuoWave» знаходити пристрої в локальних мережах?',
    promptLocalNetworkBody: 'Шлюз знаходить колонку у вашій домашній мережі й спілкується з нею.',
    promptMicrophone: '«DuoWave» запитує доступ до мікрофона.',
    promptMicrophoneBody: 'DuoWave чує вас, коли ви натискаєте «Сказати» або клавішу розмови, і записує голос для власного голосу.',
    promptDeny: 'Не дозволяти',
    promptAllow: 'Дозволити',
    guideIn: 'У Системних налаштуваннях відкрийте',
    guideFind: 'Знайдіть DuoWave і увімкніть.',

    guideMicrophone: 'Мікрофон',
    guideLocalNetwork: 'Локальна мережа',
    guideNotifications: 'Сповіщення',
    guideAccessibility: 'Універсальний доступ',
    guideScreenRecording: 'Запис екрана та системного аудіо',
    guideDoneTitle: 'Готово',
    guideDone: 'Налаштування можна закрити.',
    guideClose: 'Закрити підказку',

    sectionTitle: 'Дозволи цього комп’ютера',
    sectionTitle__mac: 'Дозволи цього Mac',
    sectionAbout: 'Що система має дозволити DuoWave. Галочки оновлюються самі.',
    sectionEmpty: 'На цьому комп’ютері нічого дозволяти не треба.',

    micForComputer: 'Комп’ютер слухатиме вас сам. Дозвольте мікрофон.',
};

export default uk;
