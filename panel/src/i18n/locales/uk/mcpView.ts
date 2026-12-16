// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const uk: PartialTranslation<typeof ru> = {
    closed: 'Вікно закрито',
    stopped: 'Вікно писало надто часто, тому його зупинили.',
    failed: (why: string) => `Вікно не відкрилося. ${why}`,
    fullscreen: 'На весь екран',
    inline: 'Згорнути',
    close: 'Закрити вікно',
    frameTitle: (tool: string, server: string) => `Вікно «${tool}», сервер «${server}»`,
    asked: (list: string) => `Вікну потрібні ще адреси: ${list}. Дозволити їх можна в «Зв’язках».`,
    callTitle: 'Вікно просить запустити інструмент',
    callOk: 'Запустити',
    messageTitle: 'Вікно хоче написати в розмову',
    messageOk: 'Надіслати',
    linkTitle: 'Відкрити посилання?',
    linkText: (server: string, url: string) => `Вікно «${server}» відкриває ${url}`,
    linkOk: 'Відкрити',
    declined: 'Людина не погодилася.',
    appFrameTitle: (title: string) => `Віконце «${title}»`,
    appFailed: (why: string) => `Віконце не відкрилося: ${why}`,
    appNoResources: 'Віконце додатка не читає ресурси. Беріть дані функцією додатка.',
    appFileTooBig: 'Картинка завелика для віконця.',
};

export default uk;
