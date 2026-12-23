// Радио: свой список популярных станций и открытый каталог Radio Browser (https://www.radio-browser.info).
//
// Шлюз зовёт эти функции:
// - playStation — на фразу «включи радио …» (contributes.intents): находит станцию и отдаёт очередь плееру шлюза;
//   без названия играет последняя станция, потом станция по умолчанию, потом популярное на языке дома; ничего не
//   нашла — возвращает null, и тогда фразу обслуживает встроенное радио шлюза;
// - radioSearch — инструмент «Мозга» radio_search: список станций по названию, жанру или настроению;
// - radioPlay — инструмент radio_play: находит и сразу включает (ответ того же вида, что на фразу, — `{say, play}`);
// - stations — источник радио для встроенного навыка (contributes.media);
// - onPlayer — что колонка сказала о станции (player.started, player.stopped, player.silent, player.failed): что
//   играет — виджету; молчит — станция запоминается как нерабочая и уходит в конец выдачи, а вместо неё играет
//   следующая;
// - onStation — колонка подключилась или отключилась (station.connected, station.disconnected): не вернулась вовремя
//   (минута после обрыва, 3 — после смены режима) — у неё ничего не играет;
// - refreshPopular — ритм раз в сутки (contributes.schedules) и разовая задача после смены языка дома: популярные
//   станции на языке дома из каталога, в kv `popular:<код>`; голос читает только kv и каталог не ждёт;
// - radioCard — карточка «Радио» на столе пульта; radioWindow, setDefault, toggleStation, moveStation, clearBroken —
//   окно приложения (panel.js).
//
// What the person chooses lives in kv: `default` (a station or "popular"), `off:<id>` (a switched-off station: never
// played, not by name, not by a step), `order` (ids: the order of the own and the popular list).
//
// Звук идёт через плеер шлюза (audio_play), поэтому «пауза», «дальше», «громче» — встроенные навыки.

// Свои станции — все по https: поток из интернета по http колонка не играет и молчит (на колонке 07.11.2026: «Хит FM»
// по https играет, «Радио Джаз» по http — нет). Проверенно играет MP3 и HLS; «Рекорд» пока в AAC — проба, играет ли
// колонка AAC. Теги — для поиска по жанру и настроению.
const OWN = [
  { id: "studio21", title: "Студия 21", aliases: ["studio 21", "студио 21"], tags: ["хип хоп", "рэп"], url: "https://hls.studio21.ru/studio21/playlist.m3u8" },
  { id: "europa", title: "Европа Плюс", aliases: ["europa plus", "европа"], tags: ["поп", "хиты", "танцевальная"], url: "https://ep256.hostingradio.ru:8052/europaplus256.mp3" },
  { id: "russkoe", title: "Русское радио", aliases: ["русское"], tags: ["поп", "русская музыка"], url: "https://rusradio.hostingradio.ru/rusradio128.mp3" },
  { id: "record", title: "Радио Рекорд", aliases: ["рекорд", "record"], tags: ["танцевальная", "электроника", "дэнс"], url: "https://radiorecord.hostingradio.ru/rr_main96.aacp" },
  { id: "nashe", title: "Наше радио", aliases: ["наше"], tags: ["рок", "русский рок"], url: "https://nashe.streamr.ru/nashe-128.mp3" },
  { id: "jazz", title: "Радио Джаз", aliases: ["джаз фм", "radio jazz"], tags: ["джаз", "блюз"], url: "https://main.hostingradio.ru/jazz-128.mp3" },
  { id: "relax", title: "Relax FM", aliases: ["релакс", "релакс фм"], tags: ["спокойное", "спокойная", "расслабиться", "чилаут", "лаунж"], url: "https://pub0201.101.ru/stream/trust/mp3/128/24" },
  { id: "mayak", title: "Маяк", aliases: ["радио маяк"], tags: ["разговорное", "новости"], url: "https://icecast-vgtrk.cdnvideo.ru/mayakfm_mp3_192kbps" },
  { id: "chanson", title: "Радио Шансон", aliases: ["шансон"], tags: ["шансон"], url: "https://chanson.hostingradio.ru:8041/chanson256.mp3" },
  { id: "retro", title: "Ретро FM", aliases: ["ретро фм", "ретро"], tags: ["ретро", "старые песни", "диско"], url: "https://retroserver.streamr.ru:8043/retro256.mp3" },
  { id: "dfm", title: "DFM", aliases: ["дфм", "ди фм"], tags: ["танцевальная", "дэнс", "электроника"], url: "https://dfm.hostingradio.ru/dfm128.mp3" },
  { id: "hitfm", title: "Хит FM", aliases: ["хит фм", "hit fm"], tags: ["хиты", "поп"], url: "https://hitfm.hostingradio.ru/hitfm128.mp3" },
  { id: "montecarlo", title: "Монте-Карло", aliases: ["монте карло", "monte carlo"], tags: ["лаунж", "спокойное"], url: "https://montecarlo.hostingradio.ru/montecarlo128.mp3" },
  { id: "orpheus", title: "Радио Орфей", aliases: ["орфей"], tags: ["классика", "классическая музыка"], url: "https://orfeyfm.hostingradio.ru:8034/orfeyfm192.mp3" },
  { id: "kultura", title: "Радио Культура", aliases: ["культура", "радио россии культура"], tags: ["классика", "разговорное"], url: "https://icecast-vgtrk.cdnvideo.ru/kulturafm_mp3_192kbps" },
  { id: "vesti", title: "Вести FM", aliases: ["вести фм", "вести"], tags: ["новости", "разговорное"], url: "https://icecast-vgtrk.cdnvideo.ru/vestifm" },
  { id: "maximum", title: "Радио Максимум", aliases: ["максимум"], tags: ["рок", "поп"], url: "https://maximum.hostingradio.ru/maximum128.mp3" },
  { id: "dorozhnoe", title: "Дорожное радио", aliases: ["дорожное"], tags: ["ретро", "русская музыка"], url: "https://dorognoe.hostingradio.ru:8000/radio" },
];

// The own list of an English home: international stations, all MP3 over https, each answered with audio/mpeg on
// 01.12.2026. Tags are English genre words, the ones EN_GENRES knows, so a genre finds them.
const OWN_EN = [
  { id: "en-bbcws", title: "BBC World Service", aliases: ["world service", "bbc", "bbc radio"], tags: ["news", "talk"], url: "https://stream.live.vc.bbcmedia.co.uk/bbc_world_service" },
  { id: "en-npr", title: "NPR News", aliases: ["npr", "national public radio"], tags: ["news", "talk"], url: "https://npr-ice.streamguys1.com/live.mp3" },
  { id: "en-wnyc", title: "WNYC", aliases: ["wnyc fm", "new york public radio"], tags: ["news", "talk"], url: "https://fm939.wnyc.org/wnycfm" },
  { id: "en-kexp", title: "KEXP", aliases: ["kexp seattle"], tags: ["indie", "rock", "alternative"], url: "https://kexp-mp3-128.streamguys1.com/kexp128.mp3" },
  { id: "en-kcrw", title: "KCRW Eclectic 24", aliases: ["kcrw", "eclectic 24"], tags: ["indie", "eclectic"], url: "https://streams.kcrw.com/e24_mp3" },
  { id: "en-paradise", title: "Radio Paradise", aliases: ["paradise"], tags: ["rock", "eclectic", "pop"], url: "https://stream.radioparadise.com/mp3-192" },
  { id: "en-paradise-mellow", title: "Radio Paradise Mellow", aliases: ["paradise mellow", "mellow"], tags: ["chillout", "relax", "calm"], url: "https://stream.radioparadise.com/mellow-192" },
  { id: "en-paradise-rock", title: "Radio Paradise Rock", aliases: ["paradise rock"], tags: ["rock"], url: "https://stream.radioparadise.com/rock-192" },
  { id: "en-jazz24", title: "Jazz24", aliases: ["jazz 24"], tags: ["jazz"], url: "https://knkx-live-a.edge.audiocdn.com/6285_128k" },
  { id: "en-wbgo", title: "WBGO Jazz 88.3", aliases: ["wbgo"], tags: ["jazz", "blues"], url: "https://ais-sa8.cdnstream1.com/3629_128.mp3" },
  { id: "en-wqxr", title: "WQXR", aliases: ["wqxr new york"], tags: ["classical"], url: "https://stream.wqxr.org/wqxr" },
  { id: "en-classicfm", title: "Classic FM", aliases: ["classic fm uk"], tags: ["classical"], url: "https://media-ice.musicradio.com/ClassicFMMP3" },
  { id: "en-heart", title: "Heart London", aliases: ["heart", "heart fm"], tags: ["pop", "hits"], url: "https://media-ssl.musicradio.com/HeartLondonMP3" },
  { id: "en-groovesalad", title: "SomaFM Groove Salad", aliases: ["groove salad", "somafm"], tags: ["chillout", "ambient", "downtempo", "relax"], url: "https://ice1.somafm.com/groovesalad-128-mp3" },
  { id: "en-dronezone", title: "SomaFM Drone Zone", aliases: ["drone zone"], tags: ["ambient", "calm", "sleep"], url: "https://ice1.somafm.com/dronezone-128-mp3" },
  { id: "en-secretagent", title: "SomaFM Secret Agent", aliases: ["secret agent"], tags: ["lounge"], url: "https://ice1.somafm.com/secretagent-128-mp3" },
  { id: "en-beatblender", title: "SomaFM Beat Blender", aliases: ["beat blender"], tags: ["electronic", "dance", "house"], url: "https://ice1.somafm.com/beatblender-128-mp3" },
  { id: "en-thetrip", title: "SomaFM The Trip", aliases: ["the trip"], tags: ["electronic", "dance", "trance"], url: "https://ice1.somafm.com/thetrip-128-mp3" },
  { id: "en-fluid", title: "SomaFM Fluid", aliases: ["fluid"], tags: ["hip hop", "instrumental"], url: "https://ice1.somafm.com/fluid-128-mp3" },
  { id: "en-sonicuniverse", title: "SomaFM Sonic Universe", aliases: ["sonic universe"], tags: ["jazz"], url: "https://ice1.somafm.com/sonicuniverse-128-mp3" },
  { id: "en-indiepop", title: "SomaFM Indie Pop Rocks", aliases: ["indie pop rocks"], tags: ["indie", "pop"], url: "https://ice1.somafm.com/indiepop-128-mp3" },
  { id: "en-u80s", title: "SomaFM Underground 80s", aliases: ["underground 80s", "80s"], tags: ["oldies", "retro", "80s"], url: "https://ice1.somafm.com/u80s-128-mp3" },
  { id: "en-seventies", title: "SomaFM Left Coast 70s", aliases: ["left coast 70s", "70s"], tags: ["oldies", "retro", "70s"], url: "https://ice1.somafm.com/seventies-128-mp3" },
  { id: "en-bootliquor", title: "SomaFM Boot Liquor", aliases: ["boot liquor"], tags: ["country", "americana"], url: "https://ice1.somafm.com/bootliquor-128-mp3" },
  { id: "en-folkfwd", title: "SomaFM Folk Forward", aliases: ["folk forward"], tags: ["folk"], url: "https://ice1.somafm.com/folkfwd-128-mp3" },
  { id: "en-7soul", title: "SomaFM Seven Inch Soul", aliases: ["seven inch soul"], tags: ["soul", "funk"], url: "https://ice1.somafm.com/7soul-128-mp3" },
  { id: "en-reggae", title: "SomaFM Heavyweight Reggae", aliases: ["heavyweight reggae"], tags: ["reggae"], url: "https://ice1.somafm.com/reggae-128-mp3" },
  { id: "en-metal", title: "SomaFM Metal Detector", aliases: ["metal detector"], tags: ["metal"], url: "https://ice1.somafm.com/metal-128-mp3" },
];

// Жанры по-русски — теги каталога, он помечает станции по-английски.
const GENRES = {
  "джаз": "jazz", "рок": "rock", "поп": "pop", "классика": "classical", "классическая": "classical",
  "электроника": "electronic", "танцевальная": "dance", "дэнс": "dance", "шансон": "chanson", "новости": "news",
  "хип хоп": "hip hop", "рэп": "rap", "блюз": "blues", "металл": "metal", "кантри": "country", "регги": "reggae",
  "ретро": "oldies", "спокойное": "chillout", "спокойная": "chillout", "релакс": "chillout", "лаунж": "lounge",
  "детское": "kids", "детская": "kids", "фолк": "folk", "соул": "soul", "диско": "disco", "техно": "techno",
  "лоу фай": "lofi", "лофай": "lofi", "лоуфай": "lofi", "lo fi": "lofi", "lofi": "lofi", "чилаут": "chillout",
};

// The same genres in English (the household speaks English): catalog tags, and words for the own list's Russian tags.
const EN_GENRES = {
  "jazz": "jazz", "rock": "rock", "pop": "pop", "classical": "classical", "classic": "classical",
  "electronic": "electronic", "dance": "dance", "chanson": "chanson", "news": "news", "talk": "talk",
  "hip hop": "hip hop", "rap": "rap", "blues": "blues", "metal": "metal", "country": "country", "reggae": "reggae",
  "oldies": "oldies", "retro": "oldies", "chillout": "chillout", "chill": "chillout", "relax": "chillout",
  "relaxing": "chillout", "calm": "chillout", "lounge": "lounge", "kids": "kids", "children": "kids", "folk": "folk",
  "soul": "soul", "disco": "disco", "techno": "techno", "lofi": "lofi", "lo fi": "lofi",
};
const EN_WORDS = {
  jazz: "джаз", rock: "рок", pop: "поп", classical: "классика", classic: "классика", electronic: "электроника",
  dance: "танцевальная", chanson: "шансон", news: "новости", talk: "разговорное", hip: "хип", hop: "хоп", rap: "рэп",
  blues: "блюз", retro: "ретро", oldies: "ретро", disco: "диско", chillout: "чилаут", chill: "спокойное",
  relax: "спокойное", relaxing: "спокойное", calm: "спокойное", lounge: "лаунж", hits: "хиты", hit: "хиты",
};
// Words around the name in English phrases: «play some jazz radio station».
const EN_SKIP = new Set(["radio", "station", "stations", "channel", "music", "the", "a", "some", "something", "me", "please", "play"]);

// Genre words of the other languages: the word as said (normalized) to the catalog's tag. Words the same in English
// («jazz», «rock») come from EN_GENRES, which every home but a Russian one also reads.
const WORLD_GENRES = {
  de: {
    "klassik": "classical", "klassische": "classical", "nachrichten": "news", "wortprogramm": "talk",
    "tanzmusik": "dance", "elektro": "electronic", "elektronisch": "electronic", "elektronische": "electronic",
    "entspannung": "chillout", "entspannend": "chillout", "entspannte": "chillout", "ruhig": "chillout", "ruhige": "chillout",
    "kinder": "kids", "kindermusik": "kids", "schlager": "schlager", "volksmusik": "volksmusik", "achtziger": "80s",
  },
  es: {
    "clásica": "classical", "clasica": "classical", "noticias": "news", "tertulia": "talk", "hablada": "talk",
    "baile": "dance", "bailable": "dance", "electrónica": "electronic", "electronica": "electronic",
    "relajante": "chillout", "tranquila": "chillout", "infantil": "kids", "niños": "kids", "clásicos": "oldies",
    "salsa": "salsa", "flamenco": "flamenco", "reggaeton": "reggaeton", "reguetón": "reggaeton", "folclórica": "folk",
  },
  fr: {
    "classique": "classical", "infos": "news", "info": "news", "actualités": "news", "actualites": "news",
    "informations": "news", "débat": "talk", "danse": "dance", "électro": "electronic", "électronique": "electronic",
    "electronique": "electronic", "détente": "chillout", "detente": "chillout", "calme": "chillout",
    "relaxante": "chillout", "enfants": "kids", "enfant": "kids", "rétro": "oldies", "métal": "metal",
    "variété": "pop", "variete": "pop",
  },
  pt: {
    "clássica": "classical", "classica": "classical", "notícias": "news", "noticias": "news", "jornalismo": "news",
    "dança": "dance", "eletrônica": "electronic", "eletrónica": "electronic", "eletronica": "electronic",
    "relaxante": "chillout", "calma": "chillout", "tranquila": "chillout", "infantil": "kids", "crianças": "kids",
    "antigas": "oldies", "retrô": "oldies", "sertanejo": "sertanejo", "samba": "samba", "mpb": "mpb", "fado": "fado",
    "forró": "forro", "gospel": "gospel",
  },
  uk: {
    "джаз": "jazz", "рок": "rock", "поп": "pop", "класика": "classical", "класична": "classical", "новини": "news",
    "розмовне": "talk", "танцювальна": "dance", "денс": "dance", "електроніка": "electronic", "електронна": "electronic",
    "спокійна": "chillout", "спокійне": "chillout", "релакс": "chillout", "чилаут": "chillout", "дитяче": "kids",
    "дитяча": "kids", "ретро": "oldies", "хіп хоп": "hip hop", "реп": "rap", "блюз": "blues", "метал": "metal",
    "кантрі": "country", "регі": "reggae", "реггі": "reggae", "лаунж": "lounge", "фолк": "folk", "соул": "soul",
    "диско": "disco", "техно": "techno", "лоуфай": "lofi", "шансон": "chanson",
  },
  tr: {
    "caz": "jazz", "klasik": "classical", "haber": "news", "haberler": "news", "sohbet": "talk", "dans": "dance",
    "elektronik": "electronic", "sakin": "chillout", "rahatlatıcı": "chillout", "çocuk": "kids", "nostalji": "oldies",
    "eski": "oldies", "halk": "folk", "türkü": "folk", "arabesk": "arabesk", "disko": "disco", "tekno": "techno",
  },
  bn: {
    "জ্যাজ": "jazz", "রক": "rock", "পপ": "pop", "ক্লাসিক্যাল": "classical", "শাস্ত্রীয়": "classical", "খবর": "news",
    "সংবাদ": "news", "টক": "talk", "নাচের": "dance", "ডান্স": "dance", "ইলেকট্রনিক": "electronic", "শান্ত": "chillout",
    "রিল্যাক্স": "chillout", "শিশুদের": "kids", "বাচ্চাদের": "kids", "পুরনো": "oldies", "পুরোনো": "oldies",
    "রেট্রো": "oldies", "হিপ হপ": "hip hop", "র্যাপ": "rap", "ব্লুজ": "blues", "মেটাল": "metal", "কান্ট্রি": "country",
    "রেগে": "reggae", "লাউঞ্জ": "lounge", "লোকগীতি": "folk", "বাউল": "folk", "সোল": "soul", "ডিস্কো": "disco",
    "টেকনো": "techno", "লোফাই": "lofi",
  },
  hi: {
    "जैज़": "jazz", "जैज": "jazz", "रॉक": "rock", "पॉप": "pop", "शास्त्रीय": "classical", "क्लासिकल": "classical",
    "समाचार": "news", "न्यूज़": "news", "न्यूज": "news", "टॉक": "talk", "डांस": "dance", "इलेक्ट्रॉनिक": "electronic",
    "शांत": "chillout", "आरामदायक": "chillout", "रिलैक्स": "chillout", "बच्चों": "kids", "पुराने": "oldies",
    "रेट्रो": "oldies", "हिप हॉप": "hip hop", "रैप": "rap", "ब्लूज़": "blues", "मेटल": "metal", "कंट्री": "country",
    "रेगे": "reggae", "लाउंज": "lounge", "लोक": "folk", "सोल": "soul", "डिस्को": "disco", "टेक्नो": "techno",
    "लोफ़ाई": "lofi", "लोफाई": "lofi", "भजन": "devotional", "बॉलीवुड": "bollywood", "ग़ज़ल": "ghazal", "गजल": "ghazal",
  },
  id: {
    "klasik": "classical", "berita": "news", "bincang": "talk", "obrolan": "talk", "dansa": "dance",
    "elektronik": "electronic", "santai": "chillout", "tenang": "chillout", "anak": "kids", "anak anak": "kids",
    "lawas": "oldies", "kenangan": "oldies", "nostalgia": "oldies", "disko": "disco", "dangdut": "dangdut",
    "keroncong": "keroncong",
  },
  tl: {
    "klasikal": "classical", "balita": "news", "usapan": "talk", "sayaw": "dance", "elektroniko": "electronic",
    "relaks": "chillout", "kalmado": "chillout", "pambata": "kids", "bata": "kids", "luma": "oldies",
    "lumang": "oldies", "opm": "opm",
  },
  ur: {
    "جاز": "jazz", "راک": "rock", "پاپ": "pop", "کلاسیکل": "classical", "کلاسیکی": "classical", "خبریں": "news",
    "نیوز": "news", "ٹاک": "talk", "ڈانس": "dance", "الیکٹرانک": "electronic", "پرسکون": "chillout",
    "ریلیکس": "chillout", "بچوں": "kids", "پرانے": "oldies", "ریٹرو": "oldies", "ہپ ہاپ": "hip hop", "ریپ": "rap",
    "بلوز": "blues", "میٹل": "metal", "کنٹری": "country", "ریگے": "reggae", "لاؤنج": "lounge", "لوک": "folk",
    "سول": "soul", "ڈسکو": "disco", "ٹیکنو": "techno", "لوفائی": "lofi", "غزل": "ghazal", "قوالی": "qawwali",
  },
  vi: {
    "cổ điển": "classical", "tin tức": "news", "thời sự": "news", "trò chuyện": "talk", "nhảy": "dance",
    "điện tử": "electronic", "edm": "electronic", "thư giãn": "chillout", "nhẹ nhàng": "chillout",
    "thiếu nhi": "kids", "trẻ em": "kids", "xưa": "oldies", "bolero": "bolero", "trữ tình": "bolero",
    "dân ca": "folk",
  },
};

// Filler words around the name, per language: «spiel mal etwas jazz radio» is «jazz».
const WORLD_SKIP = {
  de: ["radio", "radiosender", "sender", "station", "musik", "der", "die", "das", "den", "ein", "eine", "einen", "etwas", "mal", "bitte", "mir", "spiel", "spiele"],
  es: ["radio", "emisora", "estación", "estacion", "música", "musica", "la", "el", "los", "las", "un", "una", "algo", "de", "por", "favor", "me", "pon"],
  fr: ["radio", "station", "musique", "la", "le", "les", "de", "du", "des", "une", "un", "quelque", "chose", "moi", "s", "il", "vous", "plaît", "plait", "mets"],
  pt: ["rádio", "radio", "estação", "estacao", "música", "musica", "a", "o", "as", "os", "uma", "um", "algo", "de", "da", "do", "me", "por", "favor", "toca"],
  uk: ["радіо", "радіостанцію", "станцію", "музика", "музику", "музики", "щось", "мені", "на", "по", "в", "і", "будь", "ласка"],
  tr: ["radyo", "radyosu", "radyoyu", "istasyon", "istasyonu", "müzik", "muzik", "müziği", "bir", "şey", "bana", "lütfen", "çal", "aç", "şarkılar"],
  bn: ["রেডিও", "স্টেশন", "গান", "মিউজিক", "সংগীত", "একটা", "কিছু", "আমাকে", "চালাও", "বাজাও"],
  hi: ["रेडियो", "स्टेशन", "संगीत", "गाने", "गाना", "कुछ", "मुझे", "पर", "का", "की", "के", "बजाओ", "लगाओ", "चलाओ"],
  id: ["radio", "stasiun", "musik", "lagu", "yang", "sesuatu", "saya", "tolong", "putar", "nyalakan"],
  tl: ["radyo", "radio", "istasyon", "station", "musika", "kanta", "ang", "ng", "mga", "isang", "sa", "naman", "po", "i", "play", "patugtugin"],
  ur: ["ریڈیو", "اسٹیشن", "موسیقی", "گانے", "کچھ", "مجھے", "پر", "کا", "کی", "کے", "چلاؤ", "لگاؤ"],
  vi: ["đài", "radio", "kênh", "nhạc", "bài", "hát", "cho", "tôi", "một", "gì", "đó", "mở", "phát", "bật", "nghe"],
};

// Radio Browser names languages in English words. Two names where the catalog keeps both (bengali and bangla,
// filipino and tagalog); every name checked live on 12.12.2026 to return working stations.
const CATALOG_LANGUAGES = {
  ru: ["russian"], en: ["english"], de: ["german"], es: ["spanish"], fr: ["french"], pt: ["portuguese"],
  uk: ["ukrainian"], tr: ["turkish"], bn: ["bengali", "bangla"], hi: ["hindi"], id: ["indonesian"],
  tl: ["filipino", "tagalog"], ur: ["urdu"], vi: ["vietnamese"],
};

// The home's language now: a code of two letters («pt» for «pt-BR»).
const lang = () => String(host.i18n.locale ?? "ru").toLowerCase().split(/[-_]/)[0] || "ru";
const english = () => lang() === "en";
const russian = () => lang() === "ru";

// The own list in the home's language: a Russian home has the Russian one, every other home the international one.
const own = () => (russian() ? OWN : OWN_EN);

// Filler words of the home's language (none for Russian: its query stays as it is, as before).
function skipWords() {
  const code = lang();
  if (code === "ru") return null;
  if (code === "en") return EN_SKIP;
  return new Set([...(WORLD_SKIP[code] ?? []), ...EN_SKIP]);
}

// The catalog's tag for a genre word in the home's language.
function genreTag(key) {
  const code = lang();
  return WORLD_GENRES[code]?.[key] ?? GENRES[key] ?? (code !== "ru" ? EN_GENRES[key] : undefined);
}

// The name or genre without the filler words; in Russian the query stays as it is.
function asked(query) {
  const skip = skipWords();
  if (!skip) return query;
  const words = normalize(query).split(" ").filter((word) => word && !skip.has(word));
  return words.length > 0 ? words.join(" ") : String(query ?? "");
}

const SERVERS = ["de1.api.radio-browser.info", "de2.api.radio-browser.info", "fi1.api.radio-browser.info"];
// Голосовой вызов ограничен 2 с: каталог должен ответить раньше.
const BUDGET_MS = 1600;
// A background call (a schedule) has 30 s.
const BACKGROUND_MS = 20_000;
// Из каталога — только то, что колонка проверенно играет: MP3 и HLS по https. AAC — когда пройдёт проба на «Рекорде».
const CODECS = ["MP3"];

// Marks (\p{M}) stay: the vowel signs of Hindi, Bengali and Urdu words are part of them.
function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{M}\p{N}]+/gu, " ").trim();
}

// Слово находится по основе: «джазовое» находит «джаз», «спокойную» — «спокойная».
function stem(word) {
  return word.length > 4 ? word.slice(0, -2) : word.length === 4 ? word.slice(0, 3) : word;
}

const SKIP = new Set(["радио", "радиостанцию", "станцию", "музыка", "музыку", "музыки", "песни", "что", "нибудь", "какое", "какую", "мне", "по", "на", "в", "и"]);

// A station of any list in one shape: the own lists' entries and the catalog's ones kept in kv.
function asStation(one) {
  return { aliases: [], tags: [], ...one };
}

function score(query, station) {
  const code = lang();
  const en = code === "en";
  const skip = skipWords();
  const words = normalize(query).split(" ").filter((word) => word.length > 1 && !SKIP.has(word) && !(skip && skip.has(word)));
  if (words.length === 0) return 0;
  const haystack = normalize([station.title, ...station.aliases, ...station.tags].join(" "));
  // In English a genre word also finds the station's Russian tag: «jazz» — «джаз». In the other languages a genre
  // word finds the catalog's English tag: «klassik» — «classical».
  const tagOf = (word) => (code !== "ru" && !en ? genreTag(word) : undefined);
  const found = (word) => haystack.includes(stem(word))
    || (en && EN_WORDS[word] && haystack.includes(stem(EN_WORDS[word])))
    || (tagOf(word) && haystack.includes(stem(tagOf(word))));
  return words.filter(found).length / words.length;
}

function item(station) {
  return {
    id: station.id,
    title: station.title,
    url: station.url,
    format: station.format ?? (station.url.includes(".m3u8") ? "HLS" : "MP3"),
    subtitle: station.subtitle ?? station.tags.join(", "),
    ...(station.imageUrl ? { imageUrl: station.imageUrl } : {}),
  };
}

// ── What the person chooses: switched off, order, default ──

const isOff = (id) => host.kv.get(`off:${id}`.slice(0, 200)) === true;
const notOff = (one) => !isOff(one.id);

// The person's order: ids in `order` first, in its order; the rest after them, as they were.
function ordered(list) {
  const order = host.kv.get("order");
  if (!Array.isArray(order) || order.length === 0) return list;
  const at = new Map(order.map((id, index) => [id, index]));
  const rank = (one, index) => (at.has(one.id) ? at.get(one.id) : order.length + index);
  return list.map((one, index) => [rank(one, index), one]).sort((a, b) => a[0] - b[0]).map(([, one]) => one);
}

// The popular stations of the home's language: the own Russian list, the international one for English, the catalog's
// most played in that language (kv, fetched in the background). Before the first fetch, the international list.
function popularRaw(code = lang()) {
  if (code === "ru") return OWN;
  if (code === "en") return OWN_EN;
  const kept = host.kv.get(`popular:${code}`);
  return kept && Array.isArray(kept.items) && kept.items.length > 0 ? kept.items.map(asStation) : OWN_EN;
}

const popularList = () => ordered(popularRaw());
const ownList = () => ordered(own());

// Every station the home knows without the catalog: the popular list, then the own one (the same in ru and en homes).
function knownList() {
  const seen = new Set();
  return [...popularList(), ...ownList()].filter((one) => !seen.has(one.id) && seen.add(one.id));
}

// The popular list of a language that needs the catalog is fetched by a schedule; a home whose language changed gets
// a one-off task a minute later (voice calls never wait for the catalog). Asked at most every 10 minutes.
const POPULAR_FRESH_MS = 3 * 24 * 3600 * 1000;
const ASK_AGAIN_MS = 10 * 60 * 1000;

async function ensurePopular() {
  const code = lang();
  if (code === "ru" || code === "en" || !CATALOG_LANGUAGES[code]) return;
  if (host.settings.get("catalog") === false) return;
  const kept = host.kv.get(`popular:${code}`);
  if (kept?.at && Date.now() - kept.at < POPULAR_FRESH_MS) return;
  const asking = host.kv.get("popular:asked");
  if (asking?.code === code && Date.now() - asking.at < ASK_AGAIN_MS) return;
  host.kv.set("popular:asked", { code, at: Date.now() });
  try {
    await host.bus.call("system/schedule", "set", { id: "popular-now", after: 60, handler: "refreshPopular", title: host.i18n.t(T, "popularTask") });
  } catch (error) {
    console.warn(`popular list: no task (${error.message})`);
  }
}

// A switched-off station asked for by its name (its title or one of its names, whole): it is not played.
function offNamed(query) {
  const said = normalize(asked(query));
  if (!said) return null;
  const names = (one) => [one.title, ...(one.aliases ?? [])].map(normalize).filter((name) => name.length > 1);
  const all = [...knownList()];
  for (const extra of [lastStation(), defaultStation()]) if (extra && !all.some((one) => one.id === extra.id)) all.push(asStation(extra));
  const off = all.filter((one) => isOff(one.id)).find((one) => names(one).some((name) => said === name || (` ${said} `).includes(` ${name} `)));
  if (!off) return null;
  // A station that is on and has the same name is played instead.
  const on = all.filter(notOff).some((one) => names(one).some((name) => said === name));
  return on ? null : off;
}

function ownFind(query, limit) {
  const list = knownList().filter(notOff);
  if (!normalize(query)) return list.slice(0, limit).map(item);
  return list.map((station) => [score(query, station), station])
    .filter(([found]) => found >= 0.5)
    .sort((a, b) => b[0] - a[0])
    .slice(0, limit)
    .map(([, station]) => item(station));
}

// Неудачный запрос к каталогу не повторяется полминуты: встроенное радио, которому плагин отдал фразу, спросит
// этот же источник ещё раз.
const misses = new Map();

async function browse(path, until) {
  let failure;
  for (const server of SERVERS) {
    const left = until - Date.now();
    if (left < 150) break;
    try {
      const answer = await host.http.fetch(`https://${server}${path}`, {
        timeoutMs: Math.min(left - 50, 10_000),
        headers: { "User-Agent": "duowave-radio/1.0" },
      });
      if (answer.ok) return await answer.json();
      failure = new Error(`${server}: ${answer.status}`);
    } catch (error) {
      failure = error;
    }
  }
  throw failure ?? new Error("каталог не ответил вовремя");
}

function fromCatalog(station) {
  const tags = String(station.tags ?? "").split(",").map((tag) => tag.trim()).filter(Boolean).slice(0, 3);
  return {
    id: `rb-${station.stationuuid}`,
    title: String(station.name).trim(),
    url: station.url_resolved,
    format: station.hls || String(station.url_resolved).includes(".m3u8") ? "HLS" : "MP3",
    subtitle: tags.length ? tags.join(", ") : station.country,
    imageUrl: String(station.favicon ?? "").startsWith("https://") ? station.favicon : undefined,
  };
}

// What the speaker plays: https, checked by the catalog, MP3 or HLS. The computer's player (request.device
// "computer") also plays AAC.
const HERE_CODECS = ["AAC", "AAC+"];
const playable = (station, here = false) => station.lastcheckok === 1 && /^https:\/\//.test(station.url_resolved ?? "")
  && (CODECS.includes(String(station.codec).toUpperCase()) || station.hls
    || (here && HERE_CODECS.includes(String(station.codec).toUpperCase())));

// The country the person prefers (the setting); none set — no country, the home's language decides.
function countryOf() {
  return String(host.settings.get("country") ?? "").trim().toUpperCase();
}

// The home's language in the catalog's words.
const catalogNames = () => CATALOG_LANGUAGES[lang()] ?? [];

// The country's stations first when one is set, else the stations in the home's language; then the rest of the world.
function preferred(stations) {
  const country = countryOf();
  const names = catalogNames();
  const speaks = (station) => String(station.language ?? "").toLowerCase().split(",").some((one) => names.includes(one.trim()));
  const rank = (station) => (country ? (station.countrycode === country ? 0 : 1) : 0) * 2 + (speaks(station) ? 0 : 1);
  return stations.map((station, index) => [rank(station), index, station])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1])
    .map(([, , station]) => station);
}

async function catalogFind(query, limit, until, here = false) {
  const key = normalize(query);
  if (!key || host.settings.get("catalog") === false) return [];
  const missed = misses.get(key);
  if (missed && Date.now() - missed < 30_000) return [];
  const country = countryOf();
  const common = `hidebroken=true&is_https=true&order=clickcount&reverse=true&limit=${limit}`;
  const tag = genreTag(key);
  const base = tag ? `/json/stations/search?tag=${encodeURIComponent(tag)}` : `/json/stations/search?name=${encodeURIComponent(query)}`;
  // A genre: the most played of the country (or the home's language) and of the whole world, asked at once. A name is
  // one question: the name already says which station.
  const near = country ? `&countrycode=${country}` : catalogNames()[0] ? `&language=${encodeURIComponent(catalogNames()[0])}` : "";
  const paths = tag && near ? [`${base}${near}&${common}`, `${base}&${common}`] : [`${base}&${common}`];
  const answers = await Promise.allSettled(paths.map((path) => browse(path, until)));
  if (answers.every((answer) => answer.status === "rejected")) throw answers[0].reason;
  const seen = new Set();
  const found = preferred(answers.flatMap((answer) => (answer.status === "fulfilled" && Array.isArray(answer.value) ? answer.value : []))
    .filter((station) => !seen.has(station.stationuuid) && seen.add(station.stationuuid))
    .filter((station) => playable(station, here)))
    .map(fromCatalog)
    .filter(notOff);
  if (found.length === 0) misses.set(key, Date.now());
  return found;
}

// Станции, на которых колонка молчала или не смогла играть (этап 5а): помнятся сутки и уходят в конец выдачи — если
// назвать такую станцию, она всё равно попробует включиться. A day since 2.3.1, a week before: like a cache, a station
// down for an hour is tried again the next day. Since 2.2.0 kept as {at, title} (the window names it);
// before, as a number.
const BROKEN_MS = 24 * 3600 * 1000;

function brokenAt(id) {
  const kept = host.kv.get(`broken:${id}`);
  const at = typeof kept === "number" ? kept : kept && typeof kept.at === "number" ? kept.at : null;
  return at !== null && Date.now() - at < BROKEN_MS ? at : null;
}

function workingFirst(items) {
  return [...items.filter((one) => !brokenAt(one.id)), ...items.filter((one) => brokenAt(one.id))];
}

// Что играет — у каждой колонки своё: ставит player.started, снимает player.stopped того же элемента, а его шлюз шлёт и
// тогда, когда поверх радио включили другое (свою музыку, сказку). «Играет» старше 12 часов всё равно не показывается —
// на случай, когда о конце так и не узнали.
const NOW_MS = 12 * 60 * 60 * 1000;
const nowKey = (device) => `now:${device}`.slice(0, 100);
// Колонка отключилась: вернулась вовремя — поток играет дальше, «играет» остаётся; не вернулась — у неё ничего не
// играет. Соединение оборвалось (1006: сброс, тишина) — ждём минуту. Закрыто рукопожатием (смена режима) — 3 минуты:
// следующее колонка открывает сама, от секунды до 2,5 минуты, и присутствие шлюза ждёт её столько же.
const AWAY_MS = 60 * 1000;
const SWITCH_MS = 3 * 60 * 1000;
// Последнее соединение колонки: прежнее закрылось, когда новое уже открыто, — колонка на связи.
const linkKey = (device) => `link:${device}`.slice(0, 100);

// Когда «играет» гаснет, если колонка не вернётся.
const goneAt = (now) => now.away + (now.wait ?? AWAY_MS);

// «Играет» на виду: не старше 12 часов, и колонка не пропала дольше, чем её ждут.
function playing(now, at) {
  return Boolean(now) && at - now.since < NOW_MS && !(now.away && at > goneAt(now));
}

// Свой список, потом каталог; каталог не ответил — что нашлось у себя.
async function find(said, limit, device = "") {
  const query = asked(said);
  const own = ownFind(query, limit);
  if (own.length > 0 || !normalize(query)) return own;
  try {
    return await catalogFind(query, limit, Date.now() + BUDGET_MS, device === "computer");
  } catch (error) {
    console.warn(`каталог: ${error.message}`);
    return [];
  }
}

// Станция для памяти и очереди: только то, что нужно плееру и виджету.
const brief = (one) => ({
  id: one.id,
  title: one.title,
  url: one.url,
  format: one.format ?? (String(one.url).includes(".m3u8") ? "HLS" : "MP3"),
});

// Последняя станция — объектом. Раньше хранилось только название, и при включении её искали заново: каталог
// выключен или не ответил — находилась не она (или ничего), хотя станция известна.
function lastStation() {
  const last = host.kv.get("last");
  return last && typeof last === "object" && last.url && last.title ? brief(last) : null;
}

// The default station: a station object, or "popular" (the popular list of the home's language), or nothing.
function defaultStation() {
  const chosen = host.kv.get("default");
  return chosen && typeof chosen === "object" && chosen.url && chosen.title ? brief(chosen) : null;
}

// Своя очередь: до 60 станций, по одной на колонку. Позицию в ней берём из «что играет сейчас» (now:<устройство>,
// его пишет onPlayer), а не из своего индекса, — иначе «дальше» встроенного плеера и «переключи станцию» разойдутся.
const QUEUE_MAX = 60;
const queueKey = (device) => `queue:${device}`.slice(0, 100);

function rememberQueue(device, items) {
  const seen = new Set();
  const queue = items
    .filter((one) => one?.url && !isOff(one.id) && !seen.has(one.url) && seen.add(one.url))
    .slice(0, QUEUE_MAX)
    .map(brief);
  host.kv.set(queueKey(device), queue);
  return queue;
}

function savedQueue(device) {
  const queue = host.kv.get(queueKey(device));
  return Array.isArray(queue) ? queue.filter((one) => one?.url) : [];
}

// Очередь колонки, а когда в ней нет того, что играет, — общая: «Мозг» включает станцию инструментом, без
// устройства, и после «включи радио джаз» голосом и рока от модели шаг идёт от рока, а не с начала джаза.
function queueOf(device, playingId) {
  const mine = savedQueue(device);
  const shared = device ? savedQueue("") : [];
  const has = (queue) => queue.some((one) => one.id === playingId);
  if (playingId && !has(mine) && has(shared)) return shared;
  return mine.length > 0 ? mine : shared;
}

function stepStation(device, delta) {
  const now = host.kv.get(nowKey(device));
  const queue = queueOf(device, now?.id);
  if (queue.length === 0) return { say: host.i18n.t(T, "sayIdle") };
  const current = now?.id ? queue.findIndex((one) => one.id === now.id) : -1;
  let at = current < 0 ? (delta > 0 ? -1 : 0) : current;
  const skipped = (one) => brokenAt(one.id) || isOff(one.id);
  for (let step = 0; step < queue.length; step += 1) {
    at += delta;
    if (at < 0) return { say: host.i18n.t(T, "first") };
    if (at >= queue.length) return { say: host.i18n.t(T, "last") };
    const one = queue[at];
    if (skipped(one)) continue;
    host.kv.set("last", one);
    // Отдаём хвост очереди, а не одну станцию: тогда и «дальше» встроенного плеера идёт по тому же списку.
    return { play: queue.slice(at).filter((next) => !skipped(next)), say: host.i18n.t(T, "nowOn", { title: one.title }) };
  }
  return { say: host.i18n.t(T, delta > 0 ? "last" : "first") };
}

// What plays in place of a silent station: one alike (a common tag) first, then the rest; silent ones not at all.
function insteadOf(id) {
  const list = knownList();
  const silent = list.find((station) => station.id === id);
  const near = (station) => (silent ? station.tags.filter((tag) => silent.tags.includes(tag)).length : 0);
  return list.filter((station) => station.id !== id && !brokenAt(station.id) && !isOff(station.id))
    .map((station, index) => [near(station), index, station])
    .sort((a, b) => b[0] - a[0] || a[1] - b[1])
    .map(([, , station]) => item(station));
}

// «Включи радио» with no name: the station known to begin with (the last one, the default one) and the rest after it.
// Silent within the day — not tried again before its time: what plays in its place begins (23.12: the speaker waited
// 10 s for the same dead station every time). The station itself stays the last or the default one.
function beginWith(station) {
  const instead = brokenAt(station.id) ? insteadOf(station.id) : [];
  return instead.length > 0 ? [...instead, station] : [station, ...restOf(new Set([station.url]))];
}

// The popular list as the rest of a queue: switched-off ones out, silent ones at the end, in the person's order.
const restOf = (skipUrls) => workingFirst(popularList().filter(notOff).map(item).filter((one) => !skipUrls.has(one.url)));

// «Включи радио джаз». Без названия — последняя станция, которую включали, без повторного поиска; её нет (или она
// выключена) — станция по умолчанию; нет и её — популярное на языке дома.
export async function playStation({ station, request } = {}) {
  const device = String(request?.device ?? "");
  await ensurePopular();
  let asked = String(station ?? "").trim();
  if (!asked) {
    const last = lastStation();
    if (last && !isOff(last.id)) return { play: rememberQueue(device, beginWith(last)) };
    // До 2.1.5 последняя станция хранилась названием: её ищут по нему один раз, дальше она хранится объектом.
    const named = host.kv.get("last");
    asked = typeof named === "string" ? named.trim() : "";
    if (!asked) {
      const chosen = defaultStation();
      if (chosen && !isOff(chosen.id)) return { play: rememberQueue(device, beginWith(chosen)) };
      const queue = rememberQueue(device, restOf(new Set()));
      return queue.length > 0 ? { play: queue } : null;
    }
  }
  const off = offNamed(asked);
  if (off) return { say: host.i18n.t(T, "off", { title: off.title }) };
  const found = workingFirst((await find(asked, 20, device)).filter(notOff));
  if (found.length === 0) return null;
  // «Дальше» переключает на следующую: остальное найденное, потом популярное; нерабочие — в конце.
  const queue = rememberQueue(device, [...found, ...restOf(new Set(found.map((one) => one.url)))]);
  if (queue.length === 0) return null;
  host.kv.set("last", queue[0]);
  return { play: queue };
}

// «Переключи станцию», «дальше по радио»: шаг по своей очереди от того, что играет сейчас.
export function nextStation({ request } = {}) {
  return stepStation(String(request?.device ?? ""), 1);
}

// «Переключи на предыдущую», «назад по радио». «Верни/включи предыдущую» сюда не попадают: их забирает
// встроенное правило «назад», управление колонкой пакет не переопределяет.
export function previousStation({ request } = {}) {
  return stepStation(String(request?.device ?? ""), -1);
}

// Инструмент radio_play: «Мозг» нашёл станцию — и сразу включает её. Ответ того же вида, что на фразу: шлюз включает
// `play` в ответе колонки, а «Мозг» читает, что включено.
export async function radioPlay({ station, request }) {
  // The gateway fills request.device for a tool too: "computer" when it plays here.
  const answer = await playStation({ station: String(station ?? ""), request });
  if (!answer) return { found: false, note: host.i18n.t(T, "noStation") };
  if (!answer.play) return { found: false, note: answer.say };
  return { ...answer, say: host.i18n.t(T, "nowOn", { title: answer.play[0].title }) };
}

// Что колонка сказала о станции. Молчит и шлюз пробует свой путь — ждём; молчит и через шлюз или не смогла —
// станция нерабочая, а вместо неё играет похожая (общий тег), потом остальные.
export async function onPlayer({ name, payload }) {
  const id = payload?.item?.id;
  if (!id) return null;
  const device = String(payload.device ?? "");
  if (name === "player.started") {
    if (brokenAt(id)) host.kv.delete(`broken:${id}`);
    // Виджету на столе: что играет на этой колонке и с какого времени («играет 44 минуты»).
    host.kv.set(nowKey(device), { id, title: payload.item.title ?? id, device, since: Date.now() });
    return null;
  }
  if (name === "player.stopped") {
    if (host.kv.get(nowKey(device))?.id === id) host.kv.delete(nowKey(device));
    return null;
  }
  if (name === "player.silent" && payload.retrying) {
    console.log(`колонка молчит на «${payload.item.title}» — шлюз пробует свой путь`);
    return null;
  }
  if (name !== "player.silent" && name !== "player.failed") return null;
  host.kv.set(`broken:${id}`, { at: Date.now(), title: String(payload.item.title ?? id).slice(0, 120) });
  const next = insteadOf(id);
  console.warn(`«${payload.item.title}» не играет на колонке${payload.viaGateway ? " и через шлюз" : ""} — дальше ${next[0]?.title ?? "нечего"}`);
  return next.length > 0 ? { play: next } : null;
}

// Колонка подключилась или отключилась. Отключилась — «играет» не снимается сразу, а помечается: смена режима или
// короткий обрыв поток не останавливают. Вернулась вовремя — пометка уходит; позже — у неё ничего не играет.
export function onStation({ name, payload }) {
  const device = String(payload?.deviceTag ?? "");
  if (!device) return null;
  const session = String(payload?.sessionId ?? "");
  const now = host.kv.get(nowKey(device));
  if (name === "station.connected") {
    if (session) host.kv.set(linkKey(device), session);
    if (!now?.away) return null;
    if (Date.now() > goneAt(now)) host.kv.delete(nowKey(device));
    else host.kv.set(nowKey(device), { ...now, away: null, wait: null });
    return null;
  }
  if (name !== "station.disconnected" || !now || now.away) return null;
  // Закрылось прежнее соединение, а новое уже открыто: колонка на связи.
  const live = host.kv.get(linkKey(device));
  if (live && session && live !== session) return null;
  const handshake = typeof payload.code === "number" && payload.code !== 1006;
  host.kv.set(nowKey(device), { ...now, away: Date.now(), wait: handshake ? SWITCH_MS : AWAY_MS });
  return null;
}

// Виджету «Радио» на столе пульта: что играет сейчас на колонке пульта и с какого времени, станции, какие молчали,
// что включали последним. Без колонки — последнее начатое на любой. Колонка пропала, но её ещё ждут, — until: после
// него виджет уберёт «играет» сам, не дожидаясь, пока его перечитают.
export function panelStations({ device } = {}) {
  // Прежняя версия держала одно «что играет» на все колонки.
  if (host.kv.get("now") !== null) host.kv.delete("now");
  let now = null;
  for (const key of device ? [nowKey(String(device))] : host.kv.keys("now:")) {
    const one = host.kv.get(key);
    if (playing(one, Date.now()) && (!now || one.since > now.since)) now = one;
  }
  return {
    now: now?.away ? { ...now, until: goneAt(now) } : now,
    last: lastStation()?.title ?? (typeof host.kv.get("last") === "string" ? host.kv.get("last") : null),
    stations: popularList().filter(notOff).map((station) => ({ id: station.id, title: station.title, tags: station.tags, broken: brokenAt(station.id) !== null })),
  };
}

// Инструмент radio_search.
export async function radioSearch({ query, limit = 8 }) {
  const count = Math.min(Math.max(Number(limit) || 8, 1), 20);
  const found = await find(String(query ?? ""), count);
  if (found.length === 0) return { query, stations: [], note: host.i18n.t(T, "nothing") };
  return {
    query,
    stations: workingFirst(found).map((one) => ({ title: one.title, about: one.subtitle ?? "", works: !brokenAt(one.id) })),
    next: host.i18n.t(T, "next"),
  };
}

// Источник радио для встроенного навыка: по названию, без названия — популярное на языке дома. Выключенных нет.
export async function stations({ query, limit }) {
  await ensurePopular();
  return (await find(String(query ?? ""), Math.min(Number(limit) || 20, 50))).filter(notOff);
}

// ── The popular list from the catalog (a schedule, in the background) ──

const POPULAR_MAX = 40;

// The most played working stations in the home's language. A language with its own list (ru, en) needs nothing.
export async function refreshPopular() {
  const code = lang();
  const names = CATALOG_LANGUAGES[code];
  if (code === "ru" || code === "en" || !names || host.settings.get("catalog") === false) return null;
  const until = Date.now() + BACKGROUND_MS;
  const seen = new Set();
  let stationsFound = [];
  let failure = null;
  // limit=100, not 40: the filters below drop more than half (Indonesian: 26 of 100 play on the speaker).
  for (const name of names) {
    try {
      const path = `/json/stations/bylanguageexact/${encodeURIComponent(name)}?order=clickcount&reverse=true&hidebroken=true&is_https=true&limit=100`;
      const answer = await browse(path, until);
      for (const station of Array.isArray(answer) ? answer : []) {
        const url = String(station.url_resolved ?? "");
        const title = String(station.name ?? "").trim();
        if (!playable(station) || url.length > 400 || !title || seen.has(url) || seen.has(normalize(title))) continue;
        seen.add(url);
        seen.add(normalize(title));
        stationsFound.push(station);
      }
    } catch (error) {
      failure = error;
    }
  }
  if (stationsFound.length === 0) {
    console.warn(`popular ${code}: nothing (${failure?.message ?? "no stations"})`);
    return null;
  }
  // Two names of one language are two lists sorted by plays: one list again, then the preferred country first.
  stationsFound.sort((a, b) => (Number(b.clickcount) || 0) - (Number(a.clickcount) || 0));
  const country = countryOf();
  if (country) stationsFound = stationsFound.map((station, index) => [station.countrycode === country ? 0 : 1, index, station])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , station]) => station);
  const items = stationsFound.slice(0, POPULAR_MAX).map((station) => {
    const one = fromCatalog(station);
    return {
      id: one.id,
      title: one.title.slice(0, 80),
      url: one.url,
      format: one.format,
      tags: String(station.tags ?? "").split(",").map((tag) => tag.trim().toLowerCase()).filter(Boolean).slice(0, 4),
      ...(one.imageUrl && one.imageUrl.length <= 300 ? { imageUrl: one.imageUrl } : {}),
    };
  });
  host.kv.set(`popular:${code}`, { at: Date.now(), items });
  console.log(`popular ${code}: ${items.length} stations`);
  return null;
}

// ── The app's window (panel.js) ──

function windowRow(station) {
  return {
    id: station.id,
    title: station.title,
    about: (station.tags ?? []).slice(0, 3).join(", "),
    off: isOff(station.id),
    broken: brokenAt(station.id) !== null,
  };
}

// Silent stations: the ones the speaker could not play in the last day, with their names.
function silentStations() {
  const known = knownList();
  return host.kv.keys("broken:").map((key) => {
    const id = key.slice("broken:".length);
    const at = brokenAt(id);
    if (at === null) return null;
    const kept = host.kv.get(key);
    const title = (kept && typeof kept === "object" && kept.title) || known.find((one) => one.id === id)?.title || id;
    return { id, title, at };
  }).filter(Boolean).sort((a, b) => b.at - a.at);
}

// Everything the window shows. Reading only (besides asking for the popular list once in 10 minutes).
export async function radioWindow() {
  await ensurePopular();
  const code = lang();
  const single = code === "ru" || code === "en";
  const kept = host.kv.get(`popular:${code}`);
  const chosen = host.kv.get("default");
  const station = defaultStation();
  const last = lastStation();
  // The default can be any station the home knows, the last one played, or the one chosen before.
  const choices = knownList().filter(notOff).map((one) => ({ id: one.id, title: one.title }));
  for (const extra of [station, last]) if (extra && !isOff(extra.id) && !choices.some((one) => one.id === extra.id)) choices.unshift({ id: extra.id, title: extra.title });
  return {
    language: code,
    default: station ? station.id : "popular",
    defaultSet: chosen !== null && chosen !== undefined,
    choices,
    popular: { items: popularList().map(windowRow), ready: single || Boolean(kept?.items?.length), at: kept?.at ?? null },
    own: single ? null : { items: ownList().map(windowRow) },
    silent: silentStations(),
    catalog: host.settings.get("catalog") !== false,
  };
}

// The default station: "popular" or a station's id.
export async function setDefault({ id } = {}) {
  const wanted = String(id ?? "");
  if (wanted === "popular" || !wanted) {
    host.kv.set("default", "popular");
    return await radioWindow();
  }
  const pool = [...knownList(), ...[defaultStation(), lastStation()].filter(Boolean)];
  const found = pool.find((one) => one.id === wanted);
  if (found) host.kv.set("default", brief(found));
  return await radioWindow();
}

// A station on or off: an off one is never played.
export async function toggleStation({ id, on } = {}) {
  const key = `off:${String(id ?? "")}`.slice(0, 200);
  if (id) {
    if (on) host.kv.delete(key);
    else host.kv.set(key, true);
  }
  return await radioWindow();
}

// One step up (-1) or down (+1) in the own or the popular list. The whole list's order is kept, the other list's ids
// after it.
export async function moveStation({ id, list, delta } = {}) {
  const items = list === "own" ? ownList() : popularList();
  const from = items.findIndex((one) => one.id === id);
  const to = from + (Number(delta) < 0 ? -1 : 1);
  if (from >= 0 && to >= 0 && to < items.length) {
    const ids = items.map((one) => one.id);
    [ids[from], ids[to]] = [ids[to], ids[from]];
    const before = host.kv.get("order");
    const rest = Array.isArray(before) ? before.filter((one) => !ids.includes(one)) : [];
    host.kv.set("order", [...ids, ...rest].slice(0, 300));
  }
  return await radioWindow();
}

// «Попробовать снова»: the station is no longer marked silent.
export async function clearBroken({ id } = {}) {
  if (id) host.kv.delete(`broken:${String(id)}`);
  return await radioWindow();
}

// Texts for people, in the home's language. noStation, nothing and next are notes for the model: English does for
// every language but Russian.
const T = {
  ru: {
    justNow: "только что",
    min: "{n} мин",
    playing: "Играет",
    idleLast: "Сейчас не играет. Последнее: {last}.",
    hint: "Скажите: «Алиса, включи радио» — и название станции или жанр.",
    nowOn: "Включаю {title}",
    noStation: "Такой станции не нашлось — предложи другое название или жанр",
    nothing: "Ничего не нашлось",
    next: "Чтобы включить, вызови radio_play с названием станции",
    sayPlaying: "Играет {title}.",
    sayIdle: "Радио сейчас не играет.",
    first: "Это первая станция.",
    last: "Это была последняя станция.",
    off: "Станция «{title}» выключена, включить её можно в окне «Радио».",
    popularTask: "Популярные станции",
  },
  en: {
    justNow: "just now",
    min: "{n} min",
    playing: "Playing",
    idleLast: "Not playing now. Last one: {last}.",
    hint: "Say «Алиса, включи радио» and a station name or genre.",
    nowOn: "Playing {title}",
    noStation: "No such station found — suggest another name or genre",
    nothing: "Nothing found",
    next: "To play one, call radio_play with the station's name",
    sayPlaying: "Playing {title}.",
    sayIdle: "The radio is not playing now.",
    first: "This is the first station.",
    last: "That was the last station.",
    off: "The station “{title}” is switched off. You can switch it on in the Radio window.",
    popularTask: "Popular stations",
  },
  de: {
    justNow: "gerade eben",
    min: "{n} Min.",
    playing: "Läuft",
    idleLast: "Gerade läuft nichts. Zuletzt: {last}.",
    hint: "Sag „spiel Radio“ und einen Sender oder ein Genre.",
    nowOn: "Ich spiele {title}",
    sayPlaying: "Es läuft {title}.",
    sayIdle: "Das Radio läuft gerade nicht.",
    first: "Das ist der erste Sender.",
    last: "Das war der letzte Sender.",
    off: "Der Sender „{title}“ ist ausgeschaltet. Einschalten kannst du ihn im Fenster „Radio“.",
    popularTask: "Beliebte Sender",
  },
  es: {
    justNow: "ahora mismo",
    min: "{n} min",
    playing: "Suena",
    idleLast: "Ahora no suena nada. La última: {last}.",
    hint: "Di «pon la radio» y el nombre de una emisora o un género.",
    nowOn: "Pongo {title}",
    sayPlaying: "Suena {title}.",
    sayIdle: "La radio no está sonando.",
    first: "Esta es la primera emisora.",
    last: "Esa era la última emisora.",
    off: "La emisora «{title}» está desactivada. Puedes activarla en la ventana «Radio».",
    popularTask: "Emisoras populares",
  },
  fr: {
    justNow: "à l’instant",
    min: "{n} min",
    playing: "En cours",
    idleLast: "Rien ne joue. Dernière : {last}.",
    hint: "Dites « mets la radio » et le nom d’une station ou un genre.",
    nowOn: "Je mets {title}",
    sayPlaying: "C’est {title}.",
    sayIdle: "La radio ne joue pas en ce moment.",
    first: "C’est la première station.",
    last: "C’était la dernière station.",
    off: "La station « {title} » est désactivée. Vous pouvez la réactiver dans la fenêtre « Radio ».",
    popularTask: "Stations populaires",
  },
  pt: {
    justNow: "agora mesmo",
    min: "{n} min",
    playing: "Tocando",
    idleLast: "Nada tocando agora. A última: {last}.",
    hint: "Diga “liga o rádio” e o nome de uma estação ou um gênero.",
    nowOn: "Tocando {title}",
    sayPlaying: "Está tocando {title}.",
    sayIdle: "O rádio não está tocando agora.",
    first: "Esta é a primeira estação.",
    last: "Essa era a última estação.",
    off: "A estação “{title}” está desligada. Você pode ligá-la na janela “Rádio”.",
    popularTask: "Estações populares",
  },
  uk: {
    justNow: "щойно",
    min: "{n} хв",
    playing: "Грає",
    idleLast: "Зараз нічого не грає. Остання: {last}.",
    hint: "Скажіть «увімкни радіо» і назву станції або жанр.",
    nowOn: "Вмикаю {title}",
    sayPlaying: "Грає {title}.",
    sayIdle: "Радіо зараз не грає.",
    first: "Це перша станція.",
    last: "Це була остання станція.",
    off: "Станцію «{title}» вимкнено, увімкнути її можна у вікні «Радіо».",
    popularTask: "Популярні станції",
  },
  tr: {
    justNow: "az önce",
    min: "{n} dk",
    playing: "Çalıyor",
    idleLast: "Şu an bir şey çalmıyor. Son çalan: {last}.",
    hint: "“Radyo aç” deyin ve bir istasyon adı ya da tür söyleyin.",
    nowOn: "{title} açılıyor",
    sayPlaying: "{title} çalıyor.",
    sayIdle: "Radyo şu an çalmıyor.",
    first: "Bu ilk istasyon.",
    last: "Bu son istasyondu.",
    off: "“{title}” istasyonu kapalı. Onu “Radyo” penceresinden açabilirsiniz.",
    popularTask: "Popüler istasyonlar",
  },
  bn: {
    justNow: "এইমাত্র",
    min: "{n} মিনিট",
    playing: "চলছে",
    idleLast: "এখন কিছু চলছে না। শেষে চলেছিল: {last}।",
    hint: "বলুন “রেডিও চালাও”, সঙ্গে স্টেশনের নাম বা গানের ধরন।",
    nowOn: "{title} চালাচ্ছি",
    sayPlaying: "{title} চলছে।",
    sayIdle: "রেডিও এখন চলছে না।",
    first: "এটাই প্রথম স্টেশন।",
    last: "ওটাই ছিল শেষ স্টেশন।",
    off: "“{title}” স্টেশনটি বন্ধ করা আছে। “রেডিও” উইন্ডো থেকে এটি চালু করা যায়।",
    popularTask: "জনপ্রিয় স্টেশন",
  },
  hi: {
    justNow: "अभी-अभी",
    min: "{n} मिनट",
    playing: "चल रहा है",
    idleLast: "अभी कुछ नहीं चल रहा। आख़िरी: {last}।",
    hint: "कहिए “रेडियो चलाओ” और स्टेशन का नाम या संगीत का प्रकार।",
    nowOn: "{title} चला रहा हूँ",
    sayPlaying: "{title} चल रहा है।",
    sayIdle: "रेडियो अभी नहीं चल रहा।",
    first: "यह पहला स्टेशन है।",
    last: "वह आख़िरी स्टेशन था।",
    off: "स्टेशन “{title}” बंद है। इसे “रेडियो” विंडो में चालू किया जा सकता है।",
    popularTask: "लोकप्रिय स्टेशन",
  },
  id: {
    justNow: "baru saja",
    min: "{n} mnt",
    playing: "Diputar",
    idleLast: "Tidak ada yang diputar. Terakhir: {last}.",
    hint: "Ucapkan “putar radio” lalu nama stasiun atau genre.",
    nowOn: "Memutar {title}",
    sayPlaying: "Sedang diputar {title}.",
    sayIdle: "Radio sedang tidak diputar.",
    first: "Ini stasiun pertama.",
    last: "Itu stasiun terakhir.",
    off: "Stasiun “{title}” dimatikan. Kamu bisa menyalakannya di jendela “Radio”.",
    popularTask: "Stasiun populer",
  },
  tl: {
    justNow: "ngayon lang",
    min: "{n} min",
    playing: "Tumutugtog",
    idleLast: "Walang tumutugtog ngayon. Huli: {last}.",
    hint: "Sabihin ang “buksan ang radyo” at ang pangalan ng istasyon o genre.",
    nowOn: "Pinapatugtog ang {title}",
    sayPlaying: "Tumutugtog ang {title}.",
    sayIdle: "Hindi tumutugtog ang radyo ngayon.",
    first: "Ito ang unang istasyon.",
    last: "Iyon na ang huling istasyon.",
    off: "Naka-off ang istasyong “{title}”. Maaari mo itong i-on sa window na “Radyo”.",
    popularTask: "Mga sikat na istasyon",
  },
  ur: {
    justNow: "ابھی ابھی",
    min: "{n} منٹ",
    playing: "چل رہا ہے",
    idleLast: "ابھی کچھ نہیں چل رہا۔ آخری: {last}۔",
    hint: "کہیں “ریڈیو چلاؤ” اور اسٹیشن کا نام یا موسیقی کی قسم۔",
    nowOn: "{title} چلا رہا ہوں",
    sayPlaying: "{title} چل رہا ہے۔",
    sayIdle: "ریڈیو ابھی نہیں چل رہا۔",
    first: "یہ پہلا اسٹیشن ہے۔",
    last: "وہ آخری اسٹیشن تھا۔",
    off: "اسٹیشن “{title}” بند ہے۔ اسے “ریڈیو” ونڈو میں آن کیا جا سکتا ہے۔",
    popularTask: "مقبول اسٹیشن",
  },
  vi: {
    justNow: "vừa xong",
    min: "{n} phút",
    playing: "Đang phát",
    idleLast: "Hiện không phát gì. Gần nhất: {last}.",
    hint: "Hãy nói “mở radio” và tên đài hoặc thể loại.",
    nowOn: "Đang mở {title}",
    sayPlaying: "Đang phát {title}.",
    sayIdle: "Radio hiện không phát.",
    first: "Đây là đài đầu tiên.",
    last: "Đó là đài cuối cùng.",
    off: "Đài “{title}” đang tắt. Bạn có thể bật lại trong cửa sổ “Radio”.",
    popularTask: "Đài phổ biến",
  },
};

// Карточка на столе пульта (docs/plugins/cards.md): что играет и станции; молчавшие на колонке помечены. Пульт
// перечитывает её раз в минуту — «играет 12 мин» идёт само. Only reads: choices are made in the app's window.
export function radioCard() {
  const data = panelStations({});
  const now = data.now && !(data.now.until && Date.now() > data.now.until) ? data.now : null;
  const minutes = now ? Math.max(0, Math.round((Date.now() - now.since) / 60000)) : 0;
  const rows = data.stations.slice(0, 6).map((station) => ({ text: station.title, mark: station.broken ? "warn" : "off" }));
  if (now) rows.unshift({ text: now.title, value: minutes < 1 ? host.i18n.t(T, "justNow") : host.i18n.t(T, "min", { n: minutes }), mark: "on" });
  return {
    cap: now
      ? host.i18n.t(T, "playing")
      : data.last
        ? host.i18n.t(T, "idleLast", { last: data.last })
        : host.i18n.t(T, "hint"),
    rows,
    say: now ? host.i18n.t(T, "sayPlaying", { title: now.title }) : host.i18n.t(T, "sayIdle"),
  };
}
