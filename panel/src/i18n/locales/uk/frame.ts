// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const words: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Вікно: додаток впав',
    appCrashed: 'Вікно додатка впало:',
    moduleNotHere: 'модуль не з цього хаба',
    noPlugin: 'модуль не віддає плагін: export default definePlugin({…})',
    noPart: (part: string) => `у додатка немає «${part}»`,
    failed: 'не вийшло',
    noTask: 'немає завдання',
    midiTooBig: 'Файл більший за 256 КБ — це не проста мелодія.',
    probeSilent: (id: string) => `вікно додатка ${id} не відповіло`,
    frameTitle: (id: string) => `Вікно додатка ${id}`,
    reloadedItself: 'вікно перезавантажилося само — закрито',
    notAFile: 'не файл',
    asks: (id: string, title: string) => `«${id}» питає: ${title}`,
    didNotOpen: 'Вікно не відкрилося:',
    tileFailed: 'Не відкрилося',
};

export default words;
