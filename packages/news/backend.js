// Новости: заголовки из RSS и Atom-лент. Перенос встроенного навыка шлюза (gateway/src/skills/lookups/news_skill.rs) в
// плагин, этап 10 плана. Ленты — выбранные в пульте («Настройки» → «Подключения» → «Новости», письмо system/home), а без
// выбора — каталог ниже; ходит только к хостам из своих прав net:. Встроенный навык остаётся запасным для выбранных лент.

const TOPICS = [{"id": "main", "title": "Главное", "words": ["главное", "главные", "последние", "свежие", "россия", "страна"]}, {"id": "world", "title": "В мире", "words": ["мир", "мире", "мировые", "международные", "за рубежом", "зарубежные"]}, {"id": "economy", "title": "Экономика", "words": ["экономика", "экономические", "бизнес", "финансы", "деньги", "рынки"]}, {"id": "tech", "title": "Технологии", "words": ["технологии", "техника", "гаджеты", "айти", "it", "интернет", "софт"]}, {"id": "science", "title": "Наука", "words": ["наука", "научные", "учёные", "космос", "исследования"]}, {"id": "sport", "title": "Спорт", "words": ["спорт", "спортивные", "футбол", "хоккей", "теннис", "матчи"]}, {"id": "culture", "title": "Культура", "words": ["культура", "кино", "фильмы", "книги", "фантастика", "сериалы"]}, {"id": "games", "title": "Игры", "words": ["игры", "игровые", "видеоигры", "геймеры"]}];
const FEEDS = [{"url": "https://tass.ru/rss/v2.xml","title": "ТАСС","topic": "main"},{"url": "https://www.interfax.ru/rss.asp","title": "Интерфакс","topic": "main"},{"url": "https://ria.ru/export/rss2/archive/index.xml","title": "РИА Новости","topic": "main"},{"url": "https://rg.ru/xml/index.xml","title": "Российская газета","topic": "main"},{"url": "https://lenta.ru/rss","title": "Lenta.ru","topic": "main"},{"url": "https://www.kommersant.ru/RSS/main.xml","title": "Коммерсантъ: главное","topic": "main"},{"url": "https://www.mk.ru/rss/index.xml","title": "Московский комсомолец","topic": "main"},{"url": "https://feeds.bbci.co.uk/russian/rss.xml","title": "Би-би-си: Русская служба","topic": "world"},{"url": "https://rss.dw.com/rdf/rss-ru-all","title": "DW на русском","topic": "world"},{"url": "https://lenta.ru/rss/news/world","title": "Lenta.ru: мир","topic": "world"},{"url": "https://www.kommersant.ru/RSS/section-world.xml","title": "Коммерсантъ: мир","topic": "world"},{"url": "https://rssexport.rbc.ru/rbcnews/news/30/full.rss","title": "РБК","topic": "economy"},{"url": "https://www.vedomosti.ru/rss/news","title": "Ведомости","topic": "economy"},{"url": "https://lenta.ru/rss/news/economics","title": "Lenta.ru: экономика","topic": "economy"},{"url": "https://www.kommersant.ru/RSS/section-economics.xml","title": "Коммерсантъ: экономика","topic": "economy"},{"url": "https://habr.com/ru/rss/news/?fl=ru","title": "Хабр: новости","topic": "tech"},{"url": "https://3dnews.ru/news/rss/","title": "3DNews","topic": "tech"},{"url": "https://www.ixbt.com/export/news.rss","title": "iXBT.com","topic": "tech"},{"url": "https://www.cnews.ru/inc/rss/news.xml","title": "CNews","topic": "tech"},{"url": "https://hightech.plus/feed.rss","title": "Хайтек+","topic": "tech"},{"url": "https://nplus1.ru/rss","title": "N + 1","topic": "science"},{"url": "https://naked-science.ru/feed","title": "Naked Science","topic": "science"},{"url": "https://elementy.ru/rss/news","title": "Элементы","topic": "science"},{"url": "https://lenta.ru/rss/news/science","title": "Lenta.ru: наука и техника","topic": "science"},{"url": "https://www.sport-express.ru/services/materials/news/se/","title": "Спорт-Экспресс","topic": "sport"},{"url": "https://www.championat.com/rss/news/","title": "Чемпионат","topic": "sport"},{"url": "https://lenta.ru/rss/news/sport","title": "Lenta.ru: спорт","topic": "sport"},{"url": "https://lenta.ru/rss/news/culture","title": "Lenta.ru: культура","topic": "culture"},{"url": "https://www.kommersant.ru/RSS/section-culture.xml","title": "Коммерсантъ: культура","topic": "culture"},{"url": "https://www.mirf.ru/feed","title": "Мир фантастики","topic": "culture"},{"url": "https://rss.stopgame.ru/rss_news.xml","title": "StopGame","topic": "games"},{"url": "https://www.igromania.ru/rss/news.rss","title": "Игромания","topic": "games"},{"url": "https://dtf.ru/rss/all","title": "DTF","topic": "games"}];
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


// The catalogs of the other homes' languages (docs/plans/radio-and-package-languages.md, B3): public broadcasters and
// major papers in the language, by the same topics. A language spoken in two big countries has a list per country:
// es-ES (Spain) and es-419 (Mexico and Latin America), pt-BR and pt-PT. Each feed answered with UTF-8 RSS or Atom
// and fresh items on 12.12.2026 (scripts/packs/check-feeds.mjs; the gateway reads any answer as UTF-8 and cuts it at
// 1 MB, so other encodings and huge feeds stay out). Drafts: no native speaker has checked them yet.
const feed = (url, title, topic = "main") => ({ url, title, topic });
const FEEDS_BY = {
  de: [
    feed("https://www.tagesschau.de/index~rss2.xml", "tagesschau"),
    feed("https://rss.dw.com/rdf/rss-de-all", "DW"),
    feed("https://www.spiegel.de/schlagzeilen/index.rss", "Der Spiegel"),
    feed("https://newsfeed.zeit.de/index", "Zeit Online"),
    feed("https://www.deutschlandfunk.de/nachrichten-100.rss", "Deutschlandfunk"),
    feed("https://rss.sueddeutsche.de/rss/Topthemen", "Süddeutsche Zeitung"),
    feed("https://www.tagesschau.de/ausland/index~rss2.xml", "tagesschau: Ausland", "world"),
    feed("https://www.spiegel.de/ausland/index.rss", "Der Spiegel: Ausland", "world"),
    feed("https://newsfeed.zeit.de/politik/ausland/index", "Zeit Online: Ausland", "world"),
    feed("https://www.tagesschau.de/wirtschaft/index~rss2.xml", "tagesschau: Wirtschaft", "economy"),
    feed("https://www.spiegel.de/wirtschaft/index.rss", "Der Spiegel: Wirtschaft", "economy"),
    feed("https://newsfeed.zeit.de/wirtschaft/index", "Zeit Online: Wirtschaft", "economy"),
    feed("https://www.heise.de/rss/heise-atom.xml", "heise online", "tech"),
    feed("https://www.spiegel.de/netzwelt/index.rss", "Der Spiegel: Netzwelt", "tech"),
    feed("https://newsfeed.zeit.de/digital/index", "Zeit Online: Digital", "tech"),
    feed("https://www.tagesschau.de/wissen/index~rss2.xml", "tagesschau: Wissen", "science"),
    feed("https://www.spiegel.de/wissenschaft/index.rss", "Der Spiegel: Wissenschaft", "science"),
    feed("https://www.sportschau.de/index~rss2.xml", "Sportschau", "sport"),
    feed("https://www.spiegel.de/sport/index.rss", "Der Spiegel: Sport", "sport"),
    feed("https://newsfeed.kicker.de/news/aktuell", "kicker", "sport"),
    feed("https://www.spiegel.de/kultur/index.rss", "Der Spiegel: Kultur", "culture"),
    feed("https://www.spiegel.de/netzwelt/games/index.rss", "Der Spiegel: Games", "games"),
  ],
  "es-ES": [
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/espana/portada", "El País"),
    feed("https://e00-elmundo.uecdn.es/elmundo/rss/portada.xml", "El Mundo"),
    feed("https://www.abc.es/rss/2.0/portada/", "ABC"),
    feed("https://www.europapress.es/rss/rss.aspx", "Europa Press"),
    feed("https://feeds.bbci.co.uk/mundo/rss.xml", "BBC News Mundo", "world"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/internacional/portada", "El País: Internacional", "world"),
    feed("https://e00-elmundo.uecdn.es/elmundo/rss/internacional.xml", "El Mundo: Internacional", "world"),
    feed("https://www.lavanguardia.com/rss/internacional.xml", "La Vanguardia: Internacional", "world"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/economia/portada", "El País: Economía", "economy"),
    feed("https://e00-elmundo.uecdn.es/elmundo/rss/economia.xml", "El Mundo: Economía", "economy"),
    feed("https://www.lavanguardia.com/rss/economia.xml", "La Vanguardia: Economía", "economy"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/tecnologia/portada", "El País: Tecnología", "tech"),
    feed("https://www.genbeta.com/feedburner.xml", "Genbeta", "tech"),
    feed("https://www.lavanguardia.com/rss/tecnologia.xml", "La Vanguardia: Tecnología", "tech"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/ciencia/portada", "El País: Ciencia", "science"),
    feed("https://e00-elmundo.uecdn.es/elmundo/rss/ciencia.xml", "El Mundo: Ciencia", "science"),
    feed("https://www.lavanguardia.com/rss/ciencia.xml", "La Vanguardia: Ciencia", "science"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/deportes/portada", "El País: Deportes", "sport"),
    feed("https://www.lavanguardia.com/rss/deportes.xml", "La Vanguardia: Deportes", "sport"),
    feed("https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/section/cultura/portada", "El País: Cultura", "culture"),
    feed("https://e00-elmundo.uecdn.es/elmundo/rss/cultura.xml", "El Mundo: Cultura", "culture"),
    feed("https://www.lavanguardia.com/rss/cultura.xml", "La Vanguardia: Cultura", "culture"),
    feed("https://www.3djuegos.com/feedburner.xml", "3DJuegos", "games"),
    feed("https://www.vidaextra.com/feedburner.xml", "Vida Extra", "games"),
  ],
  "es-419": [
    feed("https://feeds.bbci.co.uk/mundo/rss.xml", "BBC News Mundo"),
    feed("https://www.jornada.com.mx/rss/edicion.xml", "La Jornada"),
    feed("https://www.eltiempo.com/rss/colombia.xml", "El Tiempo"),
    feed("https://www.clarin.com/rss/lo-ultimo/", "Clarín"),
    feed("https://rss.dw.com/rdf/rss-sp-all", "DW Español", "world"),
    feed("https://www.france24.com/es/rss", "France 24 Español", "world"),
    feed("https://www.jornada.com.mx/rss/mundo.xml", "La Jornada: Mundo", "world"),
    feed("https://www.elfinanciero.com.mx/arc/outboundfeeds/rss/category/economia/?outputType=xml", "El Financiero: Economía", "economy"),
    feed("https://www.jornada.com.mx/rss/economia.xml", "La Jornada: Economía", "economy"),
    feed("https://www.xataka.com.mx/feedburner.xml", "Xataka México", "tech"),
    feed("https://hipertextual.com/feed/", "Hipertextual", "tech"),
    feed("https://www.jornada.com.mx/rss/ciencias.xml", "La Jornada: Ciencias", "science"),
    feed("https://www.espn.com.mx/espn/rss/news", "ESPN", "sport"),
    feed("https://www.ole.com.ar/rss/ultimas-noticias/", "Olé", "sport"),
    feed("https://www.jornada.com.mx/rss/deportes.xml", "La Jornada: Deportes", "sport"),
    feed("https://www.jornada.com.mx/rss/cultura.xml", "La Jornada: Cultura", "culture"),
  ],
  fr: [
    feed("https://www.franceinfo.fr/titres.rss", "franceinfo"),
    feed("https://www.lemonde.fr/rss/une.xml", "Le Monde"),
    feed("https://www.rfi.fr/fr/rss", "RFI"),
    feed("https://www.france24.com/fr/rss", "France 24"),
    feed("https://www.lefigaro.fr/rss/figaro_actualites.xml", "Le Figaro"),
    feed("https://www.liberation.fr/arc/outboundfeeds/rss-all/?outputType=xml", "Libération"),
    feed("https://www.franceinfo.fr/monde.rss", "franceinfo : Monde", "world"),
    feed("https://www.lemonde.fr/international/rss_full.xml", "Le Monde : International", "world"),
    feed("https://www.rfi.fr/fr/monde/rss", "RFI : Monde", "world"),
    feed("https://www.franceinfo.fr/economie.rss", "franceinfo : Économie", "economy"),
    feed("https://www.lemonde.fr/economie/rss_full.xml", "Le Monde : Économie", "economy"),
    feed("https://www.lemonde.fr/pixels/rss_full.xml", "Le Monde : Pixels", "tech"),
    feed("https://www.numerama.com/feed/", "Numerama", "tech"),
    feed("https://www.franceinfo.fr/internet.rss", "franceinfo : Internet", "tech"),
    feed("https://www.lemonde.fr/sciences/rss_full.xml", "Le Monde : Sciences", "science"),
    feed("https://www.franceinfo.fr/sciences.rss", "franceinfo : Sciences", "science"),
    feed("https://www.franceinfo.fr/sports.rss", "franceinfo : Sports", "sport"),
    feed("https://www.lemonde.fr/sport/rss_full.xml", "Le Monde : Sport", "sport"),
    feed("https://dwh.lequipe.fr/api/edito/rss?path=/", "L'Équipe", "sport"),
    feed("https://www.franceinfo.fr/culture.rss", "franceinfo : Culture", "culture"),
    feed("https://www.lemonde.fr/culture/rss_full.xml", "Le Monde : Culture", "culture"),
    feed("https://www.jeuxvideo.com/rss/rss.xml", "jeuxvideo.com", "games"),
    feed("https://www.gamekult.com/feed.xml", "Gamekult", "games"),
  ],
  "pt-BR": [
    feed("https://g1.globo.com/rss/g1/", "g1"),
    feed("https://feeds.bbci.co.uk/portuguese/rss.xml", "BBC News Brasil"),
    feed("https://agenciabrasil.ebc.com.br/rss/ultimasnoticias/feed.xml", "Agência Brasil"),
    feed("https://www.poder360.com.br/feed/", "Poder360"),
    feed("https://rss.dw.com/rdf/rss-br-all", "DW Brasil", "world"),
    feed("https://agenciabrasil.ebc.com.br/rss/internacional/feed.xml", "Agência Brasil: Internacional", "world"),
    feed("https://agenciabrasil.ebc.com.br/rss/economia/feed.xml", "Agência Brasil: Economia", "economy"),
    feed("https://olhardigital.com.br/feed/", "Olhar Digital", "tech"),
    feed("https://revistapesquisa.fapesp.br/feed/", "Pesquisa FAPESP", "science"),
    feed("https://ge.globo.com/rss/ge/", "ge", "sport"),
    feed("https://agenciabrasil.ebc.com.br/rss/esportes/feed.xml", "Agência Brasil: Esportes", "sport"),
    feed("https://g1.globo.com/rss/g1/pop-arte/", "g1: Pop & Arte", "culture"),
    feed("https://agenciabrasil.ebc.com.br/rss/cultura/feed.xml", "Agência Brasil: Cultura", "culture"),
  ],
  "pt-PT": [
    feed("https://www.rtp.pt/noticias/rss", "RTP Notícias"),
    feed("https://feeds.feedburner.com/PublicoRSS", "Público"),
    feed("https://observador.pt/feed/", "Observador"),
    feed("https://cnnportugal.iol.pt/rss", "CNN Portugal"),
    feed("https://www.rtp.pt/noticias/rss/mundo", "RTP Notícias: Mundo", "world"),
    feed("https://feeds.feedburner.com/PublicoMundo", "Público: Mundo", "world"),
    feed("https://www.rtp.pt/noticias/rss/economia", "RTP Notícias: Economia", "economy"),
    feed("https://eco.sapo.pt/feed/", "ECO", "economy"),
    feed("https://feeds.feedburner.com/PublicoEconomia", "Público: Economia", "economy"),
    feed("https://feeds.feedburner.com/PublicoTecnologia", "Público: Tecnologia", "tech"),
    feed("https://tek.sapo.pt/feed/", "SAPO Tek", "tech"),
    feed("https://www.rtp.pt/noticias/rss/desporto", "RTP Notícias: Desporto", "sport"),
    feed("https://feeds.feedburner.com/PublicoDesporto", "Público: Desporto", "sport"),
    feed("https://www.rtp.pt/noticias/rss/cultura", "RTP Notícias: Cultura", "culture"),
    feed("https://feeds.feedburner.com/PublicoCultura", "Público: Cultura", "culture"),
  ],
  uk: [
    feed("https://www.pravda.com.ua/rss/", "Українська правда"),
    feed("https://www.ukrinform.ua/rss/block-lastnews", "Укрінформ"),
    feed("https://www.radiosvoboda.org/api/zrqiteuuir", "Радіо Свобода"),
    feed("https://nv.ua/ukr/rss/all.xml", "НВ"),
    feed("https://zn.ua/ukr/rss/full.rss", "Дзеркало тижня"),
    feed("https://feeds.bbci.co.uk/ukrainian/rss.xml", "BBC News Україна", "world"),
    feed("https://rss.dw.com/rdf/rss-ukr-all", "DW Українська", "world"),
    feed("https://www.ukrinform.ua/rss/rubric-world", "Укрінформ: світ", "world"),
    feed("https://news.liga.net/ua/all/rss.xml", "LIGA.net", "economy"),
    feed("https://www.ukrinform.ua/rss/rubric-economy", "Укрінформ: економіка", "economy"),
    feed("https://feeds.feedburner.com/itcua", "ITC.ua", "tech"),
    feed("https://dev.ua/rss", "dev.ua", "tech"),
    feed("https://www.ukrinform.ua/rss/rubric-technology", "Укрінформ: технології", "tech"),
    feed("https://www.ukrinform.ua/rss/rubric-sports", "Укрінформ: спорт", "sport"),
    feed("https://www.ukrinform.ua/rss/rubric-culture", "Укрінформ: культура", "culture"),
    feed("https://www.istpravda.com.ua/rss/", "Історична правда", "culture"),
  ],
  tr: [
    feed("https://www.trthaber.com/sondakika.rss", "TRT Haber"),
    feed("https://feeds.bbci.co.uk/turkce/rss.xml", "BBC News Türkçe"),
    feed("https://www.hurriyet.com.tr/rss/anasayfa", "Hürriyet"),
    feed("https://www.cumhuriyet.com.tr/rss", "Cumhuriyet"),
    feed("https://www.sozcu.com.tr/feeds-rss-category-sozcu", "Sözcü"),
    feed("https://www.haberturk.com/rss", "Habertürk"),
    feed("https://rss.dw.com/rdf/rss-tur-all", "DW Türkçe", "world"),
    feed("https://www.trthaber.com/dunya_articles.rss", "TRT Haber: Dünya", "world"),
    feed("https://www.trthaber.com/ekonomi_articles.rss", "TRT Haber: Ekonomi", "economy"),
    feed("https://www.webtekno.com/rss.xml", "Webtekno", "tech"),
    feed("https://www.trthaber.com/bilim_teknoloji_articles.rss", "TRT Haber: Bilim ve teknoloji", "science"),
    feed("https://www.trthaber.com/spor_articles.rss", "TRT Haber: Spor", "sport"),
    feed("https://www.trthaber.com/kultur_sanat_articles.rss", "TRT Haber: Kültür sanat", "culture"),
  ],
  bn: [
    feed("https://feeds.bbci.co.uk/bengali/rss.xml", "BBC News বাংলা"),
    feed("https://www.prothomalo.com/stories.rss", "প্রথম আলো"),
    feed("https://www.bd-pratidin.com/rss.xml", "বাংলাদেশ প্রতিদিন"),
    feed("https://www.dhakapost.com/rss/rss.xml", "ঢাকা পোস্ট"),
    feed("https://www.jagonews24.com/rss/rss.xml", "জাগো নিউজ ২৪"),
    feed("https://rss.dw.com/rdf/rss-ben-all", "DW বাংলা", "world"),
  ],
  hi: [
    feed("https://feeds.bbci.co.uk/hindi/rss.xml", "BBC News हिंदी"),
    feed("https://www.amarujala.com/rss/breaking-news.xml", "अमर उजाला"),
    feed("https://feeds.feedburner.com/ndtvkhabar-latest", "NDTV इंडिया"),
    feed("https://www.aajtak.in/rssfeeds/?id=home", "आज तक"),
    feed("https://www.bhaskar.com/rss-v1--category-1061.xml", "दैनिक भास्कर"),
    feed("https://www.amarujala.com/rss/world.xml", "अमर उजाला: दुनिया", "world"),
    feed("https://www.amarujala.com/rss/business.xml", "अमर उजाला: कारोबार", "economy"),
    feed("https://www.amarujala.com/rss/technology.xml", "अमर उजाला: टेक्नोलॉजी", "tech"),
    feed("https://www.amarujala.com/rss/sports.xml", "अमर उजाला: खेल", "sport"),
    feed("https://feeds.feedburner.com/ndtvkhabar-sports", "NDTV इंडिया: खेल", "sport"),
    feed("https://www.amarujala.com/rss/entertainment.xml", "अमर उजाला: मनोरंजन", "culture"),
  ],
  id: [
    feed("https://www.antaranews.com/rss/terkini.xml", "ANTARA"),
    feed("https://feeds.bbci.co.uk/indonesia/rss.xml", "BBC News Indonesia"),
    feed("https://www.cnnindonesia.com/nasional/rss", "CNN Indonesia"),
    feed("https://news.detik.com/rss", "detikNews"),
    feed("https://rss.tempo.co/nasional", "Tempo"),
    feed("https://www.republika.co.id/rss", "Republika"),
    feed("https://www.cnnindonesia.com/internasional/rss", "CNN Indonesia: Internasional", "world"),
    feed("https://www.cnnindonesia.com/ekonomi/rss", "CNN Indonesia: Ekonomi", "economy"),
    feed("https://www.cnbcindonesia.com/news/rss", "CNBC Indonesia", "economy"),
    feed("https://finance.detik.com/rss", "detikFinance", "economy"),
    feed("https://www.antaranews.com/rss/ekonomi.xml", "ANTARA: Ekonomi", "economy"),
    feed("https://www.cnnindonesia.com/teknologi/rss", "CNN Indonesia: Teknologi", "tech"),
    feed("https://inet.detik.com/rss", "detikInet", "tech"),
    feed("https://www.antaranews.com/rss/tekno.xml", "ANTARA: Tekno", "tech"),
    feed("https://www.cnnindonesia.com/olahraga/rss", "CNN Indonesia: Olahraga", "sport"),
    feed("https://sport.detik.com/rss", "detikSport", "sport"),
    feed("https://www.cnnindonesia.com/hiburan/rss", "CNN Indonesia: Hiburan", "culture"),
    feed("https://www.antaranews.com/rss/hiburan.xml", "ANTARA: Hiburan", "culture"),
  ],
  // Filipino-language papers for the top stories; the topics only exist in English (GMA, Inquirer).
  tl: [
    feed("https://www.philstar.com/rss/pilipino-star-ngayon/bansa", "Pilipino Star Ngayon"),
    feed("https://www.bomboradyo.com/feed", "Bombo Radyo"),
    feed("https://remate.ph/feed/", "Remate"),
    feed("https://bandera.inquirer.net/feed", "Bandera"),
    feed("https://www.philstar.com/rss/pang-masa", "Pang-Masa"),
    feed("https://data.gmanetwork.com/gno/rss/pinoyabroad/feed.xml", "GMA News: Pinoy Abroad", "world"),
    feed("https://globalnation.inquirer.net/feed", "Inquirer: Global Nation", "world"),
    feed("https://data.gmanetwork.com/gno/rss/money/feed.xml", "GMA News: Money", "economy"),
    feed("https://business.inquirer.net/feed", "Inquirer: Business", "economy"),
    feed("https://data.gmanetwork.com/gno/rss/scitech/feed.xml", "GMA News: SciTech", "tech"),
    feed("https://technology.inquirer.net/feed", "Inquirer: Technology", "tech"),
    feed("https://data.gmanetwork.com/gno/rss/sports/feed.xml", "GMA News: Sports", "sport"),
    feed("https://sports.inquirer.net/feed", "Inquirer: Sports", "sport"),
    feed("https://data.gmanetwork.com/gno/rss/showbiz/feed.xml", "GMA News: Showbiz", "culture"),
    feed("https://entertainment.inquirer.net/feed", "Inquirer: Entertainment", "culture"),
  ],
  ur: [
    feed("https://feeds.bbci.co.uk/urdu/rss.xml", "BBC News اردو"),
    feed("https://www.express.pk/feed/", "ایکسپریس نیوز"),
    feed("https://www.independenturdu.com/rss.xml", "انڈپینڈنٹ اردو"),
    feed("https://jang.com.pk/rss/1/1", "جنگ"),
    feed("https://rss.dw.com/rdf/rss-urd-all", "DW اردو", "world"),
    feed("https://www.express.pk/feed/world", "ایکسپریس: دنیا", "world"),
    feed("https://www.express.pk/feed/business/", "ایکسپریس: کاروبار", "economy"),
    feed("https://www.express.pk/feed/science", "ایکسپریس: سائنس و ٹیکنالوجی", "tech"),
    feed("https://www.express.pk/feed/sports", "ایکسپریس: کھیل", "sport"),
    feed("https://www.express.pk/feed/showbiz", "ایکسپریس: شوبز", "culture"),
  ],
  vi: [
    feed("https://vnexpress.net/rss/tin-moi-nhat.rss", "VnExpress"),
    feed("https://tuoitre.vn/home.rss", "Tuổi Trẻ"),
    feed("https://feeds.bbci.co.uk/vietnamese/rss.xml", "BBC News Tiếng Việt"),
    feed("https://thanhnien.vn/rss/home.rss", "Thanh Niên"),
    feed("https://dantri.com.vn/rss/home.rss", "Dân trí"),
    feed("https://vnexpress.net/rss/the-gioi.rss", "VnExpress: Thế giới", "world"),
    feed("https://tuoitre.vn/rss/the-gioi.rss", "Tuổi Trẻ: Thế giới", "world"),
    feed("https://thanhnien.vn/rss/the-gioi.rss", "Thanh Niên: Thế giới", "world"),
    feed("https://dantri.com.vn/rss/the-gioi.rss", "Dân trí: Thế giới", "world"),
    feed("https://vnexpress.net/rss/kinh-doanh.rss", "VnExpress: Kinh doanh", "economy"),
    feed("https://tuoitre.vn/rss/kinh-doanh.rss", "Tuổi Trẻ: Kinh doanh", "economy"),
    feed("https://thanhnien.vn/rss/kinh-te.rss", "Thanh Niên: Kinh tế", "economy"),
    feed("https://vnexpress.net/rss/khoa-hoc-cong-nghe.rss", "VnExpress: Khoa học công nghệ", "tech"),
    feed("https://tuoitre.vn/rss/cong-nghe.rss", "Tuổi Trẻ: Công nghệ", "tech"),
    feed("https://thanhnien.vn/rss/cong-nghe.rss", "Thanh Niên: Công nghệ", "tech"),
    feed("https://tuoitre.vn/rss/khoa-hoc.rss", "Tuổi Trẻ: Khoa học", "science"),
    feed("https://vnexpress.net/rss/the-thao.rss", "VnExpress: Thể thao", "sport"),
    feed("https://tuoitre.vn/rss/the-thao.rss", "Tuổi Trẻ: Thể thao", "sport"),
    feed("https://thanhnien.vn/rss/the-thao.rss", "Thanh Niên: Thể thao", "sport"),
    feed("https://vnexpress.net/rss/giai-tri.rss", "VnExpress: Giải trí", "culture"),
    feed("https://tuoitre.vn/rss/van-hoa.rss", "Tuổi Trẻ: Văn hóa", "culture"),
    feed("https://thanhnien.vn/rss/van-hoa.rss", "Thanh Niên: Văn hóa", "culture"),
  ],
};

// Countries whose homes take the European lists; any other (or none known) takes the Latin American and Brazilian
// ones, the languages' biggest audiences.
const SPAIN = ["ES", "AD"];
const PORTUGAL = ["PT", "AO", "MZ", "CV", "GW", "ST", "TL"];

// The topics in the other languages: words to find the topic and its spoken title. Words with a space are matched
// as a phrase of the request; `skip` are the words around a topic in a request («über», «sobre»…).
const TOPICS_BY = {
  en: { ...EN_TOPICS, skip: EN_SKIP },
  de: {
    main: { title: "Das Wichtigste", words: ["wichtigste", "wichtigsten", "neueste", "neuesten", "aktuelle", "aktuell", "schlagzeilen"] },
    world: { title: "Ausland", words: ["welt", "ausland", "international", "internationale", "weltweit"] },
    economy: { title: "Wirtschaft", words: ["wirtschaft", "finanzen", "börse", "geld", "märkte", "unternehmen"] },
    tech: { title: "Technik", words: ["technik", "technologie", "digital", "digitales", "internet", "computer", "software"] },
    science: { title: "Wissenschaft", words: ["wissenschaft", "forschung", "raumfahrt", "weltraum", "weltall", "wissen"] },
    sport: { title: "Sport", words: ["sport", "fußball", "fussball", "bundesliga", "tennis", "eishockey"] },
    culture: { title: "Kultur", words: ["kultur", "kino", "filme", "bücher", "literatur", "musik", "serien"] },
    games: { title: "Spiele", words: ["spiele", "videospiele", "computerspiele", "gaming"] },
    skip: ["über", "zu", "zum", "zur", "aus", "der", "die", "das", "dem", "den", "im", "vom", "von", "nachrichten", "was", "gibt", "es", "neues", "mir", "sag"],
  },
  es: {
    main: { title: "Titulares", words: ["principales", "importantes", "últimas", "ultimas", "titulares", "destacadas", "portada"] },
    world: { title: "Internacional", words: ["mundo", "internacional", "internacionales", "exterior", "extranjero"] },
    economy: { title: "Economía", words: ["economía", "economia", "económicas", "negocios", "finanzas", "dinero", "mercados", "bolsa"] },
    tech: { title: "Tecnología", words: ["tecnología", "tecnologia", "informática", "internet", "software", "gadgets"] },
    science: { title: "Ciencia", words: ["ciencia", "científicas", "espacio", "investigación", "astronomía"] },
    sport: { title: "Deportes", words: ["deportes", "deporte", "deportivas", "fútbol", "futbol", "tenis", "baloncesto"] },
    culture: { title: "Cultura", words: ["cultura", "cine", "películas", "libros", "series", "música", "arte"] },
    games: { title: "Videojuegos", words: ["videojuegos", "juegos", "consolas"] },
    skip: ["de", "del", "sobre", "la", "el", "los", "las", "en", "noticias", "qué", "que", "hay", "me", "dime", "cuéntame", "un", "una"],
  },
  fr: {
    main: { title: "À la une", words: ["principales", "importantes", "dernières", "dernieres", "titres", "essentiel"] },
    world: { title: "International", words: ["monde", "international", "internationales", "étranger", "mondiales"] },
    economy: { title: "Économie", words: ["économie", "economie", "économiques", "finance", "finances", "argent", "bourse", "marchés"] },
    tech: { title: "Technologie", words: ["technologie", "technologies", "high tech", "numérique", "internet", "informatique"] },
    science: { title: "Sciences", words: ["science", "sciences", "scientifiques", "espace", "recherche"] },
    sport: { title: "Sport", words: ["sport", "sports", "football", "foot", "rugby", "tennis"] },
    culture: { title: "Culture", words: ["culture", "cinéma", "films", "livres", "musique", "séries"] },
    games: { title: "Jeux vidéo", words: ["jeux vidéo", "jeux", "jeu vidéo"] },
    skip: ["de", "du", "des", "sur", "la", "le", "les", "en", "actualité", "actualités", "actus", "infos", "info", "nouvelles", "quoi", "quelles", "me", "dis"],
  },
  pt: {
    main: { title: "Destaques", words: ["principais", "destaques", "últimas", "ultimas", "importantes", "manchetes"] },
    world: { title: "Mundo", words: ["mundo", "internacional", "internacionais", "exterior", "estrangeiro"] },
    economy: { title: "Economia", words: ["economia", "econômicas", "económicas", "negócios", "finanças", "dinheiro", "mercado", "bolsa"] },
    tech: { title: "Tecnologia", words: ["tecnologia", "informática", "internet", "software", "gadgets"] },
    science: { title: "Ciência", words: ["ciência", "ciencia", "científicas", "espaço", "pesquisa", "investigação"] },
    sport: { title: "Esportes", words: ["esporte", "esportes", "desporto", "futebol", "tênis", "ténis", "basquete"] },
    culture: { title: "Cultura", words: ["cultura", "cinema", "filmes", "livros", "séries", "música"] },
    games: { title: "Games", words: ["jogos", "games", "videogames", "videojogos"] },
    skip: ["de", "do", "da", "dos", "das", "sobre", "os", "as", "em", "no", "na", "notícias", "noticias", "quais", "me", "diz", "conta"],
  },
  uk: {
    main: { title: "Головне", words: ["головне", "головні", "останні", "свіжі", "важливе", "україна"] },
    world: { title: "У світі", words: ["світ", "світі", "світові", "міжнародні", "закордон", "закордонні"] },
    economy: { title: "Економіка", words: ["економіка", "економічні", "бізнес", "фінанси", "гроші", "ринки"] },
    tech: { title: "Технології", words: ["технології", "техніка", "гаджети", "айті", "інтернет"] },
    science: { title: "Наука", words: ["наука", "наукові", "науковці", "космос", "дослідження"] },
    sport: { title: "Спорт", words: ["спорт", "спортивні", "футбол", "хокей", "теніс"] },
    culture: { title: "Культура", words: ["культура", "кіно", "фільми", "книжки", "книги", "серіали"] },
    games: { title: "Ігри", words: ["ігри", "ігрові", "відеоігри"] },
    skip: ["про", "по", "в", "у", "на", "з", "новини", "новин", "які", "що"],
  },
  tr: {
    main: { title: "Gündem", words: ["gündem", "son", "önemli", "manşet", "manşetler", "başlıklar"] },
    world: { title: "Dünya", words: ["dünya", "uluslararası", "dış", "yabancı"] },
    economy: { title: "Ekonomi", words: ["ekonomi", "ekonomik", "finans", "para", "piyasalar", "borsa"] },
    tech: { title: "Teknoloji", words: ["teknoloji", "bilişim", "internet", "yazılım", "bilgisayar"] },
    science: { title: "Bilim", words: ["bilim", "bilimsel", "uzay", "araştırma"] },
    sport: { title: "Spor", words: ["spor", "futbol", "basketbol", "tenis", "maç", "maçlar"] },
    culture: { title: "Kültür sanat", words: ["kültür", "sanat", "sinema", "film", "filmler", "kitap", "kitaplar", "dizi", "diziler"] },
    games: { title: "Oyun", words: ["oyun", "oyunlar", "video oyunları"] },
    skip: ["hakkında", "ile", "ilgili", "haberleri", "haberler", "haber", "ne", "var", "neler", "dakika"],
  },
  bn: {
    main: { title: "প্রধান খবর", words: ["প্রধান", "গুরুত্বপূর্ণ", "সর্বশেষ", "শিরোনাম", "তাজা"] },
    world: { title: "বিশ্ব", words: ["বিশ্ব", "আন্তর্জাতিক", "বিদেশ", "বিদেশের"] },
    economy: { title: "অর্থনীতি", words: ["অর্থনীতি", "ব্যবসা", "বাণিজ্য", "বাজার", "শেয়ার"] },
    tech: { title: "প্রযুক্তি", words: ["প্রযুক্তি", "ইন্টারনেট", "গ্যাজেট", "সফটওয়্যার"] },
    science: { title: "বিজ্ঞান", words: ["বিজ্ঞান", "মহাকাশ", "গবেষণা"] },
    sport: { title: "খেলা", words: ["খেলা", "খেলাধুলা", "ক্রিকেট", "ফুটবল"] },
    culture: { title: "বিনোদন", words: ["বিনোদন", "সংস্কৃতি", "সিনেমা", "চলচ্চিত্র", "বই", "গান"] },
    games: { title: "গেম", words: ["গেম", "গেমস", "ভিডিও গেম"] },
    skip: ["নিয়ে", "সম্পর্কে", "খবর", "সংবাদ", "কী", "কি", "এর"],
  },
  hi: {
    main: { title: "मुख्य समाचार", words: ["मुख्य", "ताज़ा", "ताजा", "बड़ी", "सुर्खियां", "सुर्ख़ियाँ", "ज़रूरी", "महत्वपूर्ण"] },
    world: { title: "दुनिया", words: ["दुनिया", "विदेश", "अंतरराष्ट्रीय", "अंतर्राष्ट्रीय", "विश्व"] },
    economy: { title: "कारोबार", words: ["कारोबार", "व्यापार", "बिज़नेस", "बिजनेस", "अर्थव्यवस्था", "पैसा", "बाज़ार", "बाजार", "शेयर"] },
    tech: { title: "टेक्नोलॉजी", words: ["टेक्नोलॉजी", "तकनीक", "टेक", "इंटरनेट", "गैजेट", "मोबाइल"] },
    science: { title: "विज्ञान", words: ["विज्ञान", "अंतरिक्ष", "शोध", "वैज्ञानिक"] },
    sport: { title: "खेल", words: ["खेल", "क्रिकेट", "फुटबॉल", "हॉकी"] },
    culture: { title: "मनोरंजन", words: ["मनोरंजन", "संस्कृति", "फिल्म", "फ़िल्म", "सिनेमा", "किताबें", "संगीत"] },
    games: { title: "गेम्स", words: ["गेम", "गेम्स", "वीडियो गेम"] },
    skip: ["के", "की", "का", "बारे", "में", "पर", "से", "ख़बरें", "खबरें", "ख़बर", "खबर", "समाचार", "न्यूज़", "क्या", "है", "हैं"],
  },
  id: {
    main: { title: "Berita utama", words: ["utama", "terkini", "terbaru", "penting", "headline"] },
    world: { title: "Dunia", words: ["dunia", "internasional", "luar negeri", "mancanegara", "global"] },
    economy: { title: "Ekonomi", words: ["ekonomi", "bisnis", "keuangan", "uang", "pasar", "saham"] },
    tech: { title: "Teknologi", words: ["teknologi", "tekno", "gadget", "internet", "digital"] },
    science: { title: "Sains", words: ["sains", "ilmu", "ilmiah", "antariksa", "penelitian"] },
    sport: { title: "Olahraga", words: ["olahraga", "sepak bola", "bola", "bulu tangkis", "badminton"] },
    culture: { title: "Hiburan", words: ["hiburan", "budaya", "film", "musik", "buku"] },
    games: { title: "Game", words: ["game", "gim", "games"] },
    skip: ["tentang", "soal", "berita", "di", "dari", "apa", "yang", "kabar"],
  },
  tl: {
    main: { title: "Pangunahing balita", words: ["pangunahing", "pinakabago", "mahalaga", "headlines", "bansa"] },
    world: { title: "Mundo", words: ["mundo", "daigdig", "pandaigdig", "ibang bansa", "abroad", "world"] },
    economy: { title: "Negosyo", words: ["negosyo", "ekonomiya", "pera", "merkado", "business"] },
    tech: { title: "Teknolohiya", words: ["teknolohiya", "tech", "gadget", "internet"] },
    science: { title: "Agham", words: ["agham", "siyensya", "kalawakan", "science"] },
    sport: { title: "Palakasan", words: ["palakasan", "isports", "sports", "basketbol", "boksing", "pba"] },
    culture: { title: "Showbiz", words: ["showbiz", "libangan", "kultura", "pelikula", "musika", "artista", "entertainment"] },
    games: { title: "Laro", words: ["laro", "video games"] },
    skip: ["tungkol", "sa", "ng", "mga", "balita", "ano", "ang", "nang"],
  },
  ur: {
    main: { title: "اہم خبریں", words: ["اہم", "تازہ", "بڑی", "سرخیاں", "شہ سرخیاں"] },
    world: { title: "دنیا", words: ["دنیا", "عالمی", "بین الاقوامی", "غیر ملکی"] },
    economy: { title: "کاروبار", words: ["کاروبار", "معیشت", "معاشی", "پیسہ", "مارکیٹ", "بازار", "تجارت"] },
    tech: { title: "ٹیکنالوجی", words: ["ٹیکنالوجی", "ٹیک", "انٹرنیٹ", "موبائل", "گیجٹ"] },
    science: { title: "سائنس", words: ["سائنس", "خلا", "تحقیق"] },
    sport: { title: "کھیل", words: ["کھیل", "کرکٹ", "فٹبال", "ہاکی"] },
    culture: { title: "شوبز", words: ["شوبز", "ثقافت", "فلم", "فلمیں", "موسیقی", "کتابیں", "ڈرامے"] },
    games: { title: "گیمز", words: ["گیم", "گیمز", "ویڈیو گیم"] },
    skip: ["کے", "کی", "کا", "بارے", "میں", "پر", "سے", "خبریں", "خبر", "کیا", "ہے", "ہیں"],
  },
  vi: {
    main: { title: "Tin chính", words: ["chính", "nổi bật", "mới nhất", "quan trọng", "tiêu điểm", "nóng"] },
    world: { title: "Thế giới", words: ["thế giới", "quốc tế", "nước ngoài"] },
    economy: { title: "Kinh doanh", words: ["kinh tế", "kinh doanh", "tài chính", "chứng khoán", "thị trường", "tiền"] },
    tech: { title: "Công nghệ", words: ["công nghệ", "số hóa", "internet", "điện thoại"] },
    science: { title: "Khoa học", words: ["khoa học", "vũ trụ", "nghiên cứu"] },
    sport: { title: "Thể thao", words: ["thể thao", "bóng đá", "quần vợt", "tennis"] },
    culture: { title: "Văn hóa", words: ["văn hóa", "giải trí", "phim", "điện ảnh", "âm nhạc", "sách"] },
    games: { title: "Game", words: ["game", "trò chơi"] },
    skip: ["về", "tin", "tức", "mới", "gì", "có", "của", "những", "các"],
  },
};
// The spoken titles that differ in Portugal.
const PT_PT = { sport: "Desporto", games: "Jogos" };

const T = {
  ru: { main: "Главное", none: "Новости сейчас не получить.", kept: "Новостные сайты сейчас не отвечают, это последнее, что загрузилось." },
  en: { main: "Top stories", none: "I can't get the news right now.", kept: "The news sites aren't answering right now, so this is the last I loaded." },
  de: { main: "Das Wichtigste", none: "Ich kann die Nachrichten gerade nicht abrufen.", kept: "Die Nachrichtenseiten antworten gerade nicht, das ist der letzte geladene Stand." },
  es: { main: "Titulares", none: "Ahora mismo no puedo conseguir las noticias.", kept: "Los sitios de noticias no responden ahora; esto es lo último que se cargó." },
  fr: { main: "À la une", none: "Je n'arrive pas à obtenir les infos pour le moment.", kept: "Les sites d'info ne répondent pas pour le moment, voici les derniers titres chargés." },
  pt: { main: "Destaques", none: "Não consigo obter as notícias agora.", kept: "Os sites de notícias não respondem agora; isto é o último que foi carregado." },
  uk: { main: "Головне", none: "Новини зараз не отримати.", kept: "Сайти новин зараз не відповідають, це останнє, що завантажилося." },
  tr: { main: "Gündem", none: "Şu anda haberlere ulaşamıyorum.", kept: "Haber siteleri şu anda yanıt vermiyor, bunlar en son yüklenen başlıklar." },
  bn: { main: "প্রধান খবর", none: "এখন খবর আনতে পারছি না।", kept: "খবরের সাইটগুলো এখন সাড়া দিচ্ছে না, এগুলো শেষবার লোড হওয়া শিরোনাম।" },
  hi: { main: "मुख्य समाचार", none: "अभी ख़बरें नहीं मिल पा रहीं।", kept: "समाचार साइटें अभी जवाब नहीं दे रहीं, ये पिछली बार लोड हुई सुर्खियाँ हैं।" },
  id: { main: "Berita utama", none: "Saya tidak bisa mengambil berita sekarang.", kept: "Situs berita sedang tidak merespons, ini judul terakhir yang sempat dimuat." },
  tl: { main: "Pangunahing balita", none: "Hindi ko makuha ang balita ngayon.", kept: "Hindi sumasagot ang mga site ng balita ngayon, ito ang huling na-load." },
  ur: { main: "اہم خبریں", none: "ابھی خبریں نہیں مل رہیں۔", kept: "خبروں کی سائٹیں ابھی جواب نہیں دے رہیں، یہ آخری بار لوڈ ہونے والی سرخیاں ہیں۔" },
  vi: { main: "Tin chính", none: "Hiện tôi không lấy được tin tức.", kept: "Các trang tin hiện không phản hồi, đây là những tin tải được gần nhất." },
};

const language = () => String(host.i18n.locale ?? "ru").toLowerCase().split(/[-_]/)[0];

// A voice call has 2 s in all, and a feed often takes more than one of them (23.12.2026: five of the seven main Russian
// feeds took 1.6 to 2.6 s from one home). So several feeds are asked at once, and what came in time is read.
const TIMEOUT = 1400;
const AT_ONCE = 4;
// Ahead of a question the feeds are asked one by one, till one answers: a background call has 30 s, the country's 5 of
// them, and a speaker has little memory.
const SLOW_TIMEOUT = 6000;
const AHEAD_MS = 24000;
const SHOWN = 5;
// The last headlines of a topic, kept for the time when no feed answers. The schedule `headlines` loads them every two
// hours; older than FRESH_MS (it could not) they are read with a word about it.
const KEPT = 10;
const DAY = 24 * 60 * 60 * 1000;
const KEEP_MS = DAY;
const FRESH_MS = 3 * 60 * 60 * 1000;
const REFILL_AFTER_MS = 30 * 60 * 1000;
// A topic asked about within a week is loaded ahead too.
const ASKED_MS = 7 * DAY;

function normalize(text) {
  const plain = String(text ?? "");
  const composed = typeof plain.normalize === "function" ? plain.normalize("NFC") : plain;
  // Marks stay: Hindi, Bengali and Urdu write vowels with them.
  return composed.toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{M}\p{N}\s]+/gu, " ").replace(/\s+/g, " ").trim();
}

// The topic the request names, or null (the top news). Russian words serve every home; a home in another language
// adds its own. A phrase of several words is found in the request first, then a word said exactly, then a word
// sharing its first five letters with a known one (cases and endings).
function topicOf(text) {
  const lang = language();
  const own = lang === "ru" ? null : TOPICS_BY[lang] ?? TOPICS_BY.en;
  const skip = ["про", "о", "об", "по", "в", "на", ...(own?.skip ?? [])];
  const said = normalize(text);
  const words = said.split(" ").filter((word) => word.length > 1 && !skip.includes(word));
  if (words.length === 0) return null;
  const known = (topic) => (own ? [...topic.words, ...own[topic.id].words] : topic.words);
  const phrase = TOPICS.find((topic) => known(topic).some((word) => word.includes(" ") && ` ${said} `.includes(` ${word} `)));
  if (phrase) return phrase;
  const exact = TOPICS.find((topic) => known(topic).some((word) => words.includes(word)));
  if (exact) return exact;
  return TOPICS.find((topic) => known(topic).some((word) => words.some((token) => token.startsWith(word.slice(0, 5)) || word.startsWith(token.slice(0, 5))))) ?? null;
}

function topicTitle(topic, list) {
  const lang = language();
  if (lang === "ru") return topic.title;
  if (list === "pt-PT" && PT_PT[topic.id]) return PT_PT[topic.id];
  return (TOPICS_BY[lang] ?? TOPICS_BY.en)[topic.id].title;
}

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", laquo: "«", raquo: "»", mdash: "—", ndash: "–" };

function character(code) {
  return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : "";
}

function clean(text) {
  return String(text)
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/<[^>]+>/g, "")
    .replace(/&#(\d+);/g, (_, code) => character(Number(code)))
    .replace(/&#x([0-9a-f]+);/gi, (_, code) => character(parseInt(code, 16)))
    .replace(/&(\w+);/g, (whole, name) => ENTITIES[name] ?? whole)
    .replace(/\s+/g, " ")
    .trim();
}

// Заголовки ленты: <item><title> у RSS, <entry><title> у Atom. The first `limit` of them: a feed holds a hundred and more,
// and reading them all takes a speaker's processor a good part of a voice call.
function titles(xml, limit) {
  const found = [];
  for (const [block] of xml.matchAll(/<(item|entry)[\s>][\s\S]*?<\/(item|entry)>/g)) {
    if (found.length === limit) break;
    const title = block.match(/<title[^>]*>([\s\S]*?)<\/title>/);
    if (title) {
      const text = clean(title[1]);
      if (text && !found.includes(text)) found.push(text);
    }
  }
  return found;
}

// The home's country: the `country` setting, else the one `refreshCountry` found for the weather city.
function country() {
  const set = String(host.settings.get("country") ?? "").trim().toUpperCase();
  if (/^[A-Z]{2}$/.test(set)) return set;
  return host.kv.get("country")?.code ?? null;
}

// Which catalog list the home takes: by its language, and by its country where the language has two.
function listName() {
  const lang = language();
  if (lang === "ru" || lang === "en") return lang;
  if (lang === "es") return SPAIN.includes(country()) ? "es-ES" : "es-419";
  if (lang === "pt") return PORTUGAL.includes(country()) ? "pt-PT" : "pt-BR";
  return FEEDS_BY[lang] ? lang : "en";
}

function catalog(list) {
  if (list === "ru") return FEEDS;
  if (list === "en") return FEEDS_EN;
  return FEEDS_BY[list];
}

// The feeds for the topic: those the person chose, in any language (`own`); none — the catalog in the home's language.
async function feedsFor(topic, list) {
  const chosen = await host.bus.call("system/home", "news-feeds").catch(() => []);
  const own = (chosen ?? []).filter((feed) => /^https:\/\//.test(feed.url ?? ""));
  const pool = own.length > 0 ? own : catalog(list);
  const wanted = topic ? pool.filter((feed) => feed.topic === topic.id) : pool.filter((feed) => !feed.topic || feed.topic === "main");
  return { feeds: wanted.length > 0 ? wanted : pool, own: own.length > 0 };
}

const keyOf = (topic) => `last:${topic?.id ?? "main"}`;

// A different few of the feeds every time.
function some(feeds) {
  const start = Math.floor(Math.random() * feeds.length);
  return [...feeds.slice(start), ...feeds.slice(0, start)].slice(0, AT_ONCE);
}

// One feed's headlines; null: it did not answer in time or has none, and why goes to `failed`.
async function ask(url, timeoutMs, failed) {
  try {
    const answer = await host.http.fetch(url, { timeoutMs, headers: { "User-Agent": "duowave-news/1.0" } });
    const found = answer.ok ? titles(await answer.text(), KEPT) : [];
    if (found.length > 0) return { url, titles: found };
    failed.push(`${url}: ${answer.ok ? "no headlines" : answer.status}`);
  } catch (error) {
    failed.push(`${url}: ${error.message}`);
  }
  return null;
}

const keep = (topic, found) => host.kv.set(keyOf(topic), { ...found, at: Date.now() });

// For a question: several feeds at once, one of those in time; kept for later. Null: none was.
async function load(feeds, topic) {
  const failed = [];
  const found = (await Promise.all(some(feeds).map(({ url }) => ask(url, TIMEOUT, failed)))).filter(Boolean);
  if (found.length === 0) {
    console.warn(failed.join("; "));
    return null;
  }
  const picked = found[Math.floor(Math.random() * found.length)];
  keep(topic, picked);
  return picked;
}

// Ahead of a question: the first feed that answers, kept.
async function loadAhead(feeds, topic, until) {
  const failed = [];
  for (const { url } of some(feeds)) {
    const left = until - Date.now();
    if (left < TIMEOUT) break;
    const found = await ask(url, Math.min(SLOW_TIMEOUT, left), failed);
    if (found) return keep(topic, found);
  }
  if (failed.length > 0) console.warn(failed.join("; "));
}

// The headlines for an answer: fresh ones, else the kept ones of a feed still in use, else none. `old`: the kept ones
// are not fresh any more. When the feeds were too slow for the voice, a task a minute later loads them without hurry
// for the next question.
async function read(topic, limit, list) {
  const { feeds, own } = await feedsFor(topic, list);
  if (topic) remember(topic);
  const fresh = await load(feeds, topic);
  if (fresh) return { titles: fresh.titles.slice(0, limit), own };
  // Of another language or a feed taken off the list: not for this answer.
  const last = host.kv.get(keyOf(topic));
  const age = last && feeds.some((feed) => feed.url === last.url) ? Date.now() - last.at : Infinity;
  if (!(age < REFILL_AFTER_MS)) {
    const task = { id: `refill-${topic?.id ?? "main"}`, after: 60, handler: "refill", data: { topic: topic?.id ?? null }, title: titleOf(topic, list) };
    await host.bus.call("system/schedule", "set", task).catch((error) => console.warn(`no refill: ${error.message}`));
  }
  if (age < KEEP_MS) return { titles: last.titles.slice(0, limit), own, old: age >= FRESH_MS };
  return { titles: [], own };
}

// When a topic was last asked about, to the day.
function remember(topic) {
  const asked = host.kv.get("asked") ?? {};
  if (!(Date.now() - asked[topic.id] < DAY)) host.kv.set("asked", { ...asked, [topic.id]: Date.now() });
}

// The task `read` sets: a topic's headlines, kept for the next question.
export async function refill({ data } = {}) {
  const topic = TOPICS.find(({ id }) => id === data?.topic) ?? null;
  const { feeds } = await feedsFor(topic, listName());
  await loadAhead(feeds, topic, Date.now() + AHEAD_MS);
  return null;
}

// Schedule `headlines`, every two hours, and at once when the app comes into force or the home's language changes: the
// main headlines and those of the topics this home asks about, only from the feeds an answer would take (the person's
// own, else the catalog of the home's language). So the first question has them even where every feed is slow.
export async function refresh() {
  const until = Date.now() + AHEAD_MS;
  await refreshCountry();
  const list = listName();
  const asked = host.kv.get("asked") ?? {};
  const topics = [null, ...TOPICS.filter(({ id }) => id !== "main" && Date.now() - asked[id] < ASKED_MS)];
  // The longest waiting first: slow feeds may leave no time for the last ones.
  const loaded = (topic) => host.kv.get(keyOf(topic))?.at ?? 0;
  for (const topic of topics.sort((a, b) => loaded(a) - loaded(b))) {
    const { feeds } = await feedsFor(topic, list);
    await loadAhead(feeds, topic, until);
  }
  return null;
}

const titleOf = (topic, list) => (topic ? topicTitle(topic, list) : host.i18n.t(T, "main"));

function spoken(result, topic, list) {
  const said = `${titleOf(topic, list)}: ${result.titles.map((title, index) => `${index + 1}) ${title}`).join(" ")}`;
  return result.old ? `${said}${/[.!?…。।۔]$/.test(said) ? "" : "."} ${host.i18n.t(T, "kept")}` : said;
}

// Фраза: «какие новости про науку».
export async function headlines({ topic: asked }) {
  const topic = topicOf(asked ?? "");
  const list = listName();
  const result = await read(topic, SHOWN, list);
  if (result.titles.length > 0) return spoken(result, topic, list);
  // The built-in news reads the feeds the person chose, and with more time; without chosen feeds it has none to read.
  return result.own ? null : host.i18n.t(T, "none");
}

// Инструмент news_headlines — «Мозгу» и утреннему шоу.
export async function newsHeadlines({ topic: asked, limit = SHOWN }) {
  const topic = topicOf(asked ?? "");
  const list = listName();
  const result = await read(topic, Math.min(Math.max(Number(limit) || SHOWN, 1), KEPT), list);
  // A failure is an object, not only a sentence: the morning show tells it in any language by its shape.
  return result.titles.length > 0 ? spoken(result, topic, list) : { ok: false, error: "none", text: host.i18n.t(T, "none") };
}

const GEOCODE = "https://geocoding-api.open-meteo.com/v1/search";

// The weather city's country, once a day, for the languages whose list depends on it (es, pt). Kept in kv so a voice
// call never waits for the geocoder. The `country` setting, when set, wins over it.
async function refreshCountry() {
  const lang = language();
  if (lang !== "es" && lang !== "pt") return null;
  const place = await host.bus.call("system/home", "weather-place").catch(() => null);
  const name = String(place ?? "").split(",")[0].trim();
  if (!name) {
    host.kv.delete("country");
    return null;
  }
  const known = host.kv.get("country");
  if (known?.place === place && Date.now() - (known.at ?? 0) < DAY) return null;
  try {
    const answer = await host.http.fetch(`${GEOCODE}?name=${encodeURIComponent(name)}&count=1&language=${lang}&format=json`, { timeoutMs: 5000 });
    if (!answer.ok) return null;
    const code = String((await answer.json())?.results?.[0]?.country_code ?? "").toUpperCase();
    if (/^[A-Z]{2}$/.test(code)) host.kv.set("country", { place, code, at: Date.now() });
  } catch (error) {
    console.warn(`geocoder: ${error.message}`);
  }
  return null;
}
