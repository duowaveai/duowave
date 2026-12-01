// Новости: заголовки из RSS и Atom-лент. Перенос встроенного навыка шлюза (gateway/src/skills/lookups/news_skill.rs) в
// плагин, этап 10 плана. Ленты — выбранные в пульте («Настройки» → «Подключения» → «Новости», письмо system/home), а без
// выбора — каталог ниже; ходит только к хостам из своих прав net:. Встроенный навык остаётся запасным.

const TOPICS = [{"id": "main", "title": "Главное", "words": ["главное", "главные", "последние", "свежие", "россия", "страна"]}, {"id": "world", "title": "В мире", "words": ["мир", "мире", "мировые", "международные", "за рубежом", "зарубежные"]}, {"id": "economy", "title": "Экономика", "words": ["экономика", "экономические", "бизнес", "финансы", "деньги", "рынки"]}, {"id": "tech", "title": "Технологии", "words": ["технологии", "техника", "гаджеты", "айти", "it", "интернет", "софт"]}, {"id": "science", "title": "Наука", "words": ["наука", "научные", "учёные", "космос", "исследования"]}, {"id": "sport", "title": "Спорт", "words": ["спорт", "спортивные", "футбол", "хоккей", "теннис", "матчи"]}, {"id": "culture", "title": "Культура", "words": ["культура", "кино", "фильмы", "книги", "фантастика", "сериалы"]}, {"id": "games", "title": "Игры", "words": ["игры", "игровые", "видеоигры", "геймеры"]}];
const FEEDS = [{"url": "https://tass.ru/rss/v2.xml","title": "ТАСС","topic": "main"},{"url": "https://www.interfax.ru/rss.asp","title": "Интерфакс","topic": "main"},{"url": "https://ria.ru/export/rss2/archive/index.xml","title": "РИА Новости","topic": "main"},{"url": "https://rg.ru/xml/index.xml","title": "Российская газета","topic": "main"},{"url": "https://lenta.ru/rss","title": "Lenta.ru","topic": "main"},{"url": "https://www.kommersant.ru/RSS/main.xml","title": "Коммерсантъ: главное","topic": "main"},{"url": "https://www.gazeta.ru/export/rss/first.xml","title": "Газета.Ru: первая полоса","topic": "main"},{"url": "https://www.mk.ru/rss/index.xml","title": "Московский комсомолец","topic": "main"},{"url": "https://vz.ru/rss.xml","title": "Взгляд","topic": "main"},{"url": "https://feeds.bbci.co.uk/russian/rss.xml","title": "Би-би-си: Русская служба","topic": "world"},{"url": "https://rss.dw.com/rdf/rss-ru-all","title": "DW на русском","topic": "world"},{"url": "https://lenta.ru/rss/news/world","title": "Lenta.ru: мир","topic": "world"},{"url": "https://www.kommersant.ru/RSS/section-world.xml","title": "Коммерсантъ: мир","topic": "world"},{"url": "https://rssexport.rbc.ru/rbcnews/news/30/full.rss","title": "РБК","topic": "economy"},{"url": "https://www.vedomosti.ru/rss/news","title": "Ведомости","topic": "economy"},{"url": "https://lenta.ru/rss/news/economics","title": "Lenta.ru: экономика","topic": "economy"},{"url": "https://www.kommersant.ru/RSS/section-economics.xml","title": "Коммерсантъ: экономика","topic": "economy"},{"url": "https://habr.com/ru/rss/news/?fl=ru","title": "Хабр: новости","topic": "tech"},{"url": "https://3dnews.ru/news/rss/","title": "3DNews","topic": "tech"},{"url": "https://www.ixbt.com/export/news.rss","title": "iXBT.com","topic": "tech"},{"url": "https://www.cnews.ru/inc/rss/news.xml","title": "CNews","topic": "tech"},{"url": "https://hightech.plus/feed.rss","title": "Хайтек+","topic": "tech"},{"url": "https://nplus1.ru/rss","title": "N + 1","topic": "science"},{"url": "https://naked-science.ru/feed","title": "Naked Science","topic": "science"},{"url": "https://indicator.ru/exports/rss","title": "Индикатор","topic": "science"},{"url": "https://elementy.ru/rss/news","title": "Элементы","topic": "science"},{"url": "https://lenta.ru/rss/news/science","title": "Lenta.ru: наука и техника","topic": "science"},{"url": "https://www.sport-express.ru/services/materials/news/se/","title": "Спорт-Экспресс","topic": "sport"},{"url": "https://www.championat.com/rss/news/","title": "Чемпионат","topic": "sport"},{"url": "https://lenta.ru/rss/news/sport","title": "Lenta.ru: спорт","topic": "sport"},{"url": "https://lenta.ru/rss/news/culture","title": "Lenta.ru: культура","topic": "culture"},{"url": "https://www.kommersant.ru/RSS/section-culture.xml","title": "Коммерсантъ: культура","topic": "culture"},{"url": "https://www.mirf.ru/feed","title": "Мир фантастики","topic": "culture"},{"url": "https://rss.stopgame.ru/rss_news.xml","title": "StopGame","topic": "games"},{"url": "https://www.igromania.ru/rss/news.rss","title": "Игромания","topic": "games"},{"url": "https://dtf.ru/rss/all","title": "DTF","topic": "games"}];
// The same topics in English (the household speaks English): words to find the topic and its spoken title.
const EN_TOPICS = {
  main: { title: "Top stories", words: ["top", "main", "latest", "fresh", "headlines", "breaking"] },
  world: { title: "World", words: ["world", "international", "global", "foreign", "abroad"] },
  economy: { title: "Economy", words: ["economy", "economic", "business", "finance", "financial", "money", "markets"] },
  tech: { title: "Technology", words: ["technology", "tech", "gadgets", "it", "internet", "software", "computers"] },
  science: { title: "Science", words: ["science", "scientific", "scientists", "space", "research"] },
  sport: { title: "Sport", words: ["sport", "sports", "football", "soccer", "hockey", "tennis", "matches"] },
  culture: { title: "Culture", words: ["culture", "cinema", "movies", "films", "books", "fiction", "series", "shows"] },
  games: { title: "Games", words: ["games", "gaming", "video games", "gamers"] },
};
// The catalog of an English home: international feeds in English, by the same topics. Each answered with RSS or Atom
// on 01.12.2026, quickly and under ~230 KB (a feed is read whole, on the station too).
const FEEDS_EN = [
  { url: "https://feeds.bbci.co.uk/news/rss.xml", title: "BBC News", topic: "main" },
  { url: "https://feeds.npr.org/1001/rss.xml", title: "NPR News", topic: "main" },
  { url: "https://feeds.skynews.com/feeds/rss/home.xml", title: "Sky News", topic: "main" },
  { url: "https://www.cbsnews.com/latest/rss/main", title: "CBS News", topic: "main" },
  { url: "https://rss.nytimes.com/services/xml/rss/nyt/HomePage.xml", title: "The New York Times", topic: "main" },
  { url: "https://feeds.bbci.co.uk/news/world/rss.xml", title: "BBC News: World", topic: "world" },
  { url: "https://feeds.npr.org/1004/rss.xml", title: "NPR: World", topic: "world" },
  { url: "https://www.aljazeera.com/xml/rss/all.xml", title: "Al Jazeera", topic: "world" },
  { url: "https://www.theguardian.com/world/rss", title: "The Guardian: World", topic: "world" },
  { url: "https://rss.dw.com/rdf/rss-en-all", title: "DW", topic: "world" },
  { url: "https://rss.nytimes.com/services/xml/rss/nyt/World.xml", title: "The New York Times: World", topic: "world" },
  { url: "https://feeds.bbci.co.uk/news/business/rss.xml", title: "BBC News: Business", topic: "economy" },
  { url: "https://feeds.npr.org/1006/rss.xml", title: "NPR: Business", topic: "economy" },
  { url: "https://www.cnbc.com/id/100003114/device/rss/rss.html", title: "CNBC", topic: "economy" },
  { url: "https://www.theguardian.com/uk/business/rss", title: "The Guardian: Business", topic: "economy" },
  { url: "https://rss.nytimes.com/services/xml/rss/nyt/Business.xml", title: "The New York Times: Business", topic: "economy" },
  { url: "https://feeds.bbci.co.uk/news/technology/rss.xml", title: "BBC News: Technology", topic: "tech" },
  { url: "https://feeds.npr.org/1019/rss.xml", title: "NPR: Technology", topic: "tech" },
  { url: "https://feeds.arstechnica.com/arstechnica/index", title: "Ars Technica", topic: "tech" },
  { url: "https://techcrunch.com/feed/", title: "TechCrunch", topic: "tech" },
  { url: "https://www.theguardian.com/uk/technology/rss", title: "The Guardian: Technology", topic: "tech" },
  { url: "https://feeds.bbci.co.uk/news/science_and_environment/rss.xml", title: "BBC News: Science", topic: "science" },
  { url: "https://feeds.npr.org/1007/rss.xml", title: "NPR: Science", topic: "science" },
  { url: "https://www.theguardian.com/science/rss", title: "The Guardian: Science", topic: "science" },
  { url: "https://www.newscientist.com/feed/", title: "New Scientist", topic: "science" },
  { url: "https://www.nasa.gov/news-release/feed/", title: "NASA", topic: "science" },
  { url: "https://feeds.bbci.co.uk/sport/rss.xml", title: "BBC Sport", topic: "sport" },
  { url: "https://www.espn.com/espn/rss/news", title: "ESPN", topic: "sport" },
  { url: "https://www.skysports.com/rss/12040", title: "Sky Sports", topic: "sport" },
  { url: "https://www.theguardian.com/uk/sport/rss", title: "The Guardian: Sport", topic: "sport" },
  { url: "https://feeds.bbci.co.uk/news/entertainment_and_arts/rss.xml", title: "BBC News: Entertainment & Arts", topic: "culture" },
  { url: "https://feeds.npr.org/1008/rss.xml", title: "NPR: Arts", topic: "culture" },
  { url: "https://www.theguardian.com/books/rss", title: "The Guardian: Books", topic: "culture" },
  { url: "https://www.theguardian.com/uk/film/rss", title: "The Guardian: Film", topic: "culture" },
  { url: "https://www.theguardian.com/games/rss", title: "The Guardian: Games", topic: "games" },
  { url: "https://www.polygon.com/feed/", title: "Polygon", topic: "games" },
  { url: "https://www.eurogamer.net/feed", title: "Eurogamer", topic: "games" },
  { url: "https://www.gamespot.com/feeds/news/", title: "GameSpot", topic: "games" },
];
const EN_SKIP = ["about", "the", "a", "an", "in", "on", "of", "for", "from", "at", "to", "news", "what", "is", "me", "new"];

const T = {
  ru: { main: "Главное", none: "Новости сейчас не получить." },
  en: { main: "Top stories", none: "I can't get the news right now." },
};

const english = () => host.i18n.locale === "en";

// Голосовой вызов ограничен 2 с: одна лента, быстрая.
const TIMEOUT = 1500;
const SHOWN = 5;

function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{N}\s]+/gu, " ").replace(/\s+/g, " ").trim();
}

function topicOf(text) {
  const en = english();
  const words = normalize(text).split(" ").filter((word) => word.length > 1 && !["про", "о", "об", "по", "в", "на"].includes(word) && !(en && EN_SKIP.includes(word)));
  if (words.length === 0) return null;
  // In English the topic is found by its English words too.
  const known = (topic) => (en ? [...topic.words, ...EN_TOPICS[topic.id].words] : topic.words);
  return TOPICS.find((topic) => known(topic).some((word) => words.some((said) => said.startsWith(word.slice(0, 5)) || word.startsWith(said.slice(0, 5))))) ?? null;
}

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", laquo: "«", raquo: "»", mdash: "—", ndash: "–" };

function clean(text) {
  return String(text)
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/&#(\d+);/g, (_, code) => String.fromCharCode(Number(code)))
    .replace(/&(\w+);/g, (whole, name) => ENTITIES[name] ?? whole)
    .replace(/\s+/g, " ")
    .trim();
}

// Заголовки ленты: <item><title> у RSS, <entry><title> у Atom.
function titles(xml) {
  const found = [];
  for (const block of xml.match(/<(item|entry)[\s>][\s\S]*?<\/(item|entry)>/g) ?? []) {
    const title = block.match(/<title[^>]*>([\s\S]*?)<\/title>/);
    if (title) {
      const text = clean(title[1]);
      if (text && !found.includes(text)) found.push(text);
    }
  }
  return found;
}

async function feedsFor(topic) {
  const chosen = await host.bus.call("system/home", "news-feeds").catch(() => []);
  const own = (chosen ?? []).filter((feed) => /^https:\/\//.test(feed.url ?? ""));
  // The feeds the person chose, in any language; none — the catalog in the home's language.
  const pool = own.length > 0 ? own : english() ? FEEDS_EN : FEEDS;
  const wanted = topic ? pool.filter((feed) => feed.topic === topic.id) : pool.filter((feed) => !feed.topic || feed.topic === "main");
  return wanted.length > 0 ? wanted : pool;
}

async function read(topic, limit) {
  const feeds = await feedsFor(topic);
  // Лента наугад из подходящих: каждый раз немного другие заголовки, а запрос один.
  const start = Math.floor(Math.random() * feeds.length);
  for (let tried = 0; tried < Math.min(2, feeds.length); tried += 1) {
    const feed = feeds[(start + tried) % feeds.length];
    try {
      const answer = await host.http.fetch(feed.url, { timeoutMs: TIMEOUT, headers: { "User-Agent": "duowave-news/1.0" } });
      if (!answer.ok) continue;
      const found = titles(await answer.text()).slice(0, limit);
      if (found.length > 0) return { feed, titles: found };
    } catch (error) {
      console.warn(`${feed.url}: ${error.message}`);
    }
  }
  return null;
}

function spoken(result, topic) {
  const about = topic ? (english() ? EN_TOPICS[topic.id].title : topic.title) : host.i18n.t(T, "main");
  return `${about}: ${result.titles.map((title, index) => `${index + 1}) ${title}`).join(" ")}`;
}

// Фраза: «какие новости про науку».
export async function headlines({ topic: asked }) {
  const topic = topicOf(asked ?? "");
  const result = await read(topic, SHOWN);
  if (!result) return null;
  return spoken(result, topic);
}

// Инструмент news_headlines — «Мозгу» и утреннему шоу.
export async function newsHeadlines({ topic: asked, limit = SHOWN }) {
  const topic = topicOf(asked ?? "");
  const result = await read(topic, Math.min(Math.max(Number(limit) || SHOWN, 1), 10));
  return result ? spoken(result, topic) : host.i18n.t(T, "none");
}
