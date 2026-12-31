// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const uk: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Звичайний',
        shorter: 'Коротше',
        longer: 'Детальніше',
        jokes: 'З жартами',
        stricter: 'Суворіший',
    },
    mannersNote: 'Кнопка задає одразу три налаштування нижче. Кожне з них можна змінити й окремо.',
    path: 'Шлях',
    allTitle: 'Усі персонажі',
    allLead: 'Хто може відповідати. Обраний відповідає з наступного питання.',
};

export default uk;
