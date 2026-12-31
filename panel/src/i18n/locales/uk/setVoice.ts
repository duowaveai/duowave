// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const uk: PartialTranslation<typeof ru> = {
    hearing: 'Слух',
    duowaveHears: 'У хмарі слухає DuoWave за підпискою. Звук ваших фраз піде в хмару DuoWave.',
    bridge: 'Слухати через інтернет, поки завантажується',
    choose: 'Обрати',
    downloadModel: (title: string) => `Завантажити ${title}`,
    languageNeeds: (language: string) => `Для мови «${language}» потрібна інша модель`,
    languageNeedsSub: 'Вона завантажиться один раз і запуститься сама',
    change: 'Змінити',
    aliceVoice: 'Колонка',
    samplePhrase: 'Привіт! Так звучить голос, яким я відповідаю.',
};

export default uk;
