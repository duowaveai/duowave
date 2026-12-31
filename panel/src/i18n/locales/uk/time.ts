// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'День удома з тихими годинами',
    night: 'Тихо',
    day: 'DuoWave може заговорити першим',
    dayAll: 'Тихих годин немає',
    fromChip: 'З',
    toChip: 'До',
    fromLabel: 'Початок тихих годин',
    toLabel: 'Кінець тихих годин',
    now: (time: string) => `Зараз ${time}`,
    dnd: 'Не турбувати',
    dndOn: (at: string) => `Тиша до ${at}: DuoWave, агенти й застосунки лише відповідають. Новини зачекають.`,
    dndOff: 'Увімкніть, коли потрібна тиша просто зараз. Через 12 годин вимкнеться саме.',
    quiet: 'Тихі години',
    quietAbout: 'У цей час DuoWave, агенти та додатки самі не говорять, лише відповідають. Новини зачекають до ранку.',
    quietOff: 'Вимкнено: DuoWave, агенти та додатки можуть заговорити будь-коли.',
    when: 'Коли тихо',
    until: 'до',
    zone: 'Часовий пояс',
    zoneAbout: 'За ним ідуть тихі години, розклади, нічна робота та час у відповідях.',
    zoneOwn: 'Як на цьому комп’ютері',
    zoneOwn__mac: 'Як на цьому Mac',
    zoneOwnStation: 'Як на колонці',
    zoneNone: 'Не вибрано',
    zoneNoneAbout: 'Цей комп’ютер не повідомив свого поясу. Виберіть місто чи країну, де ваш дім.',
    zoneNoneAbout__mac: 'Цей Mac не повідомив свого поясу. Виберіть місто чи країну, де ваш дім.',
    zonePick: 'Вибрати часовий пояс',
    zoneSearch: 'Місто або країна',
    zoneNotFound: 'Нічого не знайдено. Спробуйте країну або більше місто.',
    zoneMore: (n: number) => `Показано перші ${n}. Уточніть пошук.`,
    nightWork: 'Нічна робота',
    nightAbout: 'ДіВі впорядковує пам’ять і уроки, поки ви спите.',
    schedule: 'Розклад',
    toTime: 'Тихі години та розклад',
    toTimeSub: 'Коли агент мовчить, його стеження, нагадування та завдання за часом',
};

export default words;
