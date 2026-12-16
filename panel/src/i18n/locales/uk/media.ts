// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const uk: PartialTranslation<typeof ru> = {
    viewerLabel: 'Перегляд',
    close: 'Закрити',
    previous: 'Назад',
    next: 'Далі',
    counter: (n: number, of: number) => `${n} з ${of}`,
    fullscreen: 'На весь екран',
    share: 'Поділитися',
    original: 'Завантажити оригінал',
    opening: 'Відкриваю…',
    notShown: 'Цей файл браузер не показує, але його можна завантажити.',
    notPlayed: 'Цей файл браузер не відтворює, але його можна завантажити.',
    failed: 'не вдалося відкрити',
    noViewer: 'переглядача панелі тут немає',
    nothing: 'показувати нічого',
    ownPath: 'потрібен шлях до файлу власної папки, наприклад episodes/01.mp4',
    draftNoFolder: 'у чернетки немає власної папки',
    model3d: '3D-модель',
    model3dHint: 'Обертайте пальцем або мишею, наближайте двома пальцями або коліщатком',
    model3dLoading: 'Завантажую модель…',
    model3dFailed: 'Модель не відкрилася',
    model3dTooBig: 'Модель більша за 20 МБ: тут її не обертати',
    model3dNoGl: 'Тут 3D не малюється',
    model3dFile: 'Це файл для друку або іншої 3D-програми: його можна завантажити.',
};

export default uk;
