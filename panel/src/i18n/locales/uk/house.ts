// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const words: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `Заблокувати «${name}»?`,
    blockText: 'Вона перестане відповідати, доки ви знову її не дозволите.',
    blockOk: 'Заблокувати',
    addressUnknown: 'адреса невідома',
    lastSeen: (address, ago) => `${address} · була ${ago}`,
    feedNoAnswer: (error) => `Стрічка не відповіла: ${error}`,
    latestInstalled: 'Установлена остання версія.',
    installTitle: (version) => `Установити версію ${version}?`,
    installTextStation: 'DuoWave перезапуститься, і колонка сама підключиться знову.',
    installTextDevice: 'DuoWave перезапуститься, і панель сама його зачекає.',
    installTextFromComputer: 'Комп’ютер, який веде колонку, установить її: зробить копію налаштувань, спробує нову версію з ОЗП і перезапустить DuoWave. Колонка сама підключиться знову.',
    fromComputerStarted: 'Комп’ютер установлює нову версію на колонку — близько хвилини.',
    installOk: 'Установити',
    updates: 'Оновлення',
    version: (version) => `версія ${version}`,
    urgent: 'Термінове оновлення',
    urgentText: 'Воно виправляє щось важливе в цій версії.',
    urgentAuto: 'DuoWave сам установить його протягом години; можна й зараз.',
    urgentManual: 'Установіть його якнайшвидше.',
    availableVersion: 'Доступна версія ',
    noFeed: 'Стрічку випусків не задано: DuoWave не перевіряє оновлення.',
    checking: 'Перевіряю, чи немає нової версії…',
    noNewVersions: (ago: string) => `Нових версій немає, перевірено ${ago}`,
    notChecked: 'Ще не перевіряв.',
    installing: 'Установлюється. DuoWave перезапуститься й повернеться за кілька секунд.',
    trialTrying: (version, until) =>
        `Версія ${version} пробується з пам’яті колонки до ${until}. Якщо впаде, колонка сама повернеться до попередньої.`,
    trialWaiting: (version) =>
        `Версія ${version} пройшла пробу і посіла місце попередньої: DuoWave перезапуститься на кілька секунд, щойно колонка затихне.`,
    trialStuck: (version, why) => `Версія ${version} працює з пам’яті, але на диск ще не записалася: ${why}`,
    trialAppsPaused: 'Додатки колонки вимкнені на час проби й самі ввімкнуться знову.',
    check: 'Перевірити',
    installingShort: 'Установлюється…',
    updateWindowTitle: (version: string) => `Оновлення до ${version}`,
    updateWindowStarting: 'Починаю завантаження…',
    updateWindowDownloaded: (done: string, total: string) => `Завантажено ${done} з ${total} МБ`,
    updateWindowDownloadedSoFar: (done: string) => `Завантажено ${done} МБ`,
    updateWindowInstalling: 'Установлюється нова версія…',
    updateWindowRestarting: 'DuoWave перезапускається. Панель повернеться сама.',
    updateWindowKeepOn: 'Не вимикайте комп’ютер і не закривайте DuoWave. Щойно все буде готово, додаток перезапуститься сам.',
    updateWindowHide: 'Сховати',
    updateWindowFailed: 'Оновлення не установилося',
    updateWindowRetry: 'Спробувати ще раз',
    updateWindowDone: (version: string) => `Готово: установлена версія ${version}`,
    update: 'Оновити',
    updateBoth: (version) => `Оновити комп’ютер і колонку до ${version}`,
    installTextComputerFirst:
        'Колонці комп’ютер установлює лише свою версію, а вона старіша за цю. Спочатку оновиться DuoWave на цьому комп’ютері — він перезапуститься, і вікно відкриється знову. Потім комп’ютер сам установить нову версію на колонку: зробить копію налаштувань, спробує її з ОЗП і перезапустить DuoWave. Більше нічого натискати не треба.',
    computerFirstStarted: (version) => `DuoWave на цьому комп’ютері оновлюється. Щойно він запустить ${version}, колонка оновиться слідом сама.`,
    followsComputer: (version) => `Колонка оновиться до ${version} слідом за комп’ютером — сама, щойно той запустить нову версію.`,
    stationAhead: (station, computer) =>
        `На колонці DuoWave ${station} — новіша, ніж на цьому комп’ютері (${computer}). Оновіть DuoWave на комп’ютері.`,
    computerFailed: (error) => `Комп’ютер не оновив колонку: ${error}`,
    installTextOwn: 'DuoWave на цьому комп’ютері перезапуститься, і вікно відкриється знову.',
    urgentByComputer: 'Комп’ютер, який веде колонку, сам установить його, коли буде на зв’язку; можна й зараз.',
    installAlone: 'Установити без комп’ютера',
    installAloneTitle: (version) => `Установити ${version} без комп’ютера?`,
    installAloneText:
        'Зазвичай колонку оновлює комп’ютер, який її веде: він робить копію налаштувань і установлює свою версію. Без нього колонка сама завантажить нову версію зі стрічки випусків, перевірить підпис і спробує її з ОЗП — якщо не вийде, колонка повернеться до попередньої. Коли комп’ютер повернеться, оновіть DuoWave і на ньому.',
};

export default words;
