// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const words: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Новини колонки',
    opmlTitleOwn: 'Новини DuoWave',
    noNewFeeds: 'У файлі немає нових стрічок.',
    title: 'Новини',
    checkBusy: 'Відкриваємо стрічки…',
    check: 'Перевірити стрічки',
    aboutSpeaker:
        'Скажіть «Що нового?», і колонка прочитає заголовки цих стрічок, а модель їх перекаже. «Спортивні новини» та інші теми каталогу беруть стрічки своєї теми. Без стрічок новини розповідає колонка.',
    aboutOwn:
        'Скажіть «Що нового?», і DuoWave прочитає заголовки цих стрічок, а модель їх перекаже. «Спортивні новини» та інші теми каталогу беруть стрічки своєї теми. Без стрічок новин немає.',
    yourFeeds: 'Ваші стрічки',
    yourFeedsAside: (on: number, all: number) => `${on} з ${all} увімкнено`,
    noFeeds: 'Поки жодної: додайте з каталогу нижче або свою за адресою.',
    feedLabel: (name: string) => `Стрічка ${name}`,
    remove: 'Прибрати',
    catalog: 'Каталог',
    topics: 'Теми каталогу',
    readingCatalog: 'Читаємо каталог…',
    added: 'Додано',
    add: 'Додати',
    catalogNote: 'Каталог зібрано з відкритих списків (awesome-rss-feeds, Wikidata) і стрічок самих видань. Кожну стрічку перевірено з дому.',
    ownFeed: 'Власна стрічка',
    addressLabel: 'Адреса стрічки RSS або Atom',
    addressPlaceholder: 'Адреса RSS або Atom: https://…',
    look: 'Переглянути',
    headlines: (count: number, first: string) => `Зараз у ній заголовків: ${count}. Перші: ${first}`,
    topicLabel: 'Тема стрічки',
    noTopic: 'Без теми',
    alreadyHave: 'Вже додано',
    opmlTitle: 'З іншої читалки',
    opmlNote: 'Перенесіть стрічки з іншої читалки файлом OPML або збережіть свої для неї.',
    opmlReading: 'Читаємо…',
    opmlImport: 'Відкрити файл OPML',
    opmlExport: 'Зберегти файл OPML',
};

export default words;
