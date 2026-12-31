// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const uk: PartialTranslation<typeof ru> = {
    title: 'Сказати',
    stationOnline: 'колонка у мережі',
    stationOffline: 'колонка не в мережі',
    placeholder: 'Що сказати?',
    inputLabel: 'Текст, який сказати',
    sendLabel: 'Сказати',
    said: 'Колонка сказала.',
    noAnswer: 'Колонка не відповіла. Можливо, вона зараз зайнята, спробуйте ще раз.',
    noSession: 'Немає активного сеансу з колонкою.',
    failed: 'Не вийшло. Спробуйте ще раз.',
    voiceLabel: 'Чиїм голосом',
    voiceOwn: 'Голос персонажа',
    voiceAlice: 'Колонкою',
    onStation: 'Пролунає на колонці.',
    onComputer: 'Пролунає на цьому комп’ютері.',
    onComputer__mac: 'Пролунає на цьому Mac.',
    saying: 'Кажу…',
    saidHere: 'Сказано.',
    noOwnVoiceHere: 'Власного голосу на цьому комп’ютері немає. Виберіть голос у «Налаштування» → «ДіВі».',
    noOwnVoiceHere__mac: 'Власного голосу на цьому Mac немає. Виберіть голос у «Налаштування» → «ДіВі».',
    rowTitle: 'Сказати текст',
    rowSub: 'DuoWave промовить те, що ви напишете',
};

export default uk;
