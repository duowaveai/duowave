// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const uk: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'зв’язки додатка дозволяє адміністратор',
    cannotAsk: 'панель не може спитати',
    badSender: 'from: person або app/<id>',
    cannotShare: 'панель не може показати «Поділитися»',
    fileNotHouse: 'файл має бути адресою в папках дому: files/…',
    nothingToSend: 'нема що надсилати: потрібен address або text',
    cannotRecord: 'панель не може записувати',
    folderNotHouse: 'папка має бути адресою в папках дому: files/…',
    recordCancelled: 'запис скасовано',
    recordBusy: 'запис уже йде',
    draftNoShare: 'чернетка не надсилає',
    draftNoFolder: 'у чернетки немає своєї папки',
    draftSettings: 'налаштування чернетки змінюються в майстерні',
    settingsAdminOnly: 'налаштування додатка змінює адміністратор',
    title: 'Поділитися',
    textOnly: 'текст',
    fileNotReady: (why: string) => `Файл не готовий: ${why}`,
    menuFailed: (why: string) => `Меню не відкрилося: ${why}`,
    savedToVideos: (name: string) => `Збережено в «Відео»: ${name}`,
    downloaded: 'Завантажено',
    textCopied: 'Текст скопійовано',
    copyRefused: 'Браузер не дав скопіювати. Виділіть текст і скопіюйте самі.',
    pageOpened: (title: string, fromApp: boolean) =>
        `Сторінку «${title}» відкрито в новій вкладці: виберіть там файл ${fromApp ? 'з «Відео» чи завантажень' : 'із своєї папки'}.`,
    sent: (title: string) => `Надіслано: ${title}`,
    done: 'Готово',
    sendMenu: 'Надіслати…',
    saveToVideos: 'Зберегти в «Відео»',
    download: 'Завантажити',
    copyText: 'Скопіювати текст',
    sending: 'Надсилаю…',
    gatewaySendsTitle: 'Надішле DuoWave',
    pagesTitle: 'Майданчики, файл завантажте самі',
    send: 'Надіслати',
    openPage: 'Відкрити',
    recordTitle: 'Запис своїм голосом',
    upTo: (seconds: number) => `до ${seconds} с`,
    saving: 'Зберігаю…',
    record: 'Записати',
    stop: (seconds: number) => `Стоп · ${seconds} с`,
    cancel: 'Скасувати',
    micToApp: 'Мікрофон відкриває панель, вікно додатка його не отримує. Запис потрапить у папку додатка.',
    intoFolder: (name: string) => `Запис потрапить у «${name}».`,
    asks: (title: string) => `«${title}» просить`,
    once: 'Відповідь один раз, далі без запитань. Змінити можна в «Зв’язках» додатка.',
    allowAll: 'Дозволити все',
    notNow: 'Не зараз',
    leavesHouseShort: 'виходить із дому',
};

export default uk;
