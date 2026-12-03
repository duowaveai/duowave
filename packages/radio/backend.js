// Радио: свой список популярных станций и открытый каталог Radio Browser (https://www.radio-browser.info).
//
// Шлюз зовёт эти функции:
// - playStation — на фразу «включи радио …» (contributes.intents): находит станцию и отдаёт очередь плееру шлюза;
//   ничего не нашла — возвращает null, и тогда фразу обслуживает встроенное радио шлюза;
// - radioSearch — инструмент «Мозга» radio_search: список станций по названию, жанру или настроению;
// - radioPlay — инструмент radio_play: находит и сразу включает (ответ того же вида, что на фразу, — `{say, play}`);
// - stations — источник радио для встроенного навыка (contributes.media);
// - onPlayer — что колонка сказала о станции (player.started, player.stopped, player.silent, player.failed): что
//   играет — виджету; молчит — станция запоминается как нерабочая и уходит в конец выдачи, а вместо неё играет
//   следующая;
// - onStation — колонка подключилась или отключилась (station.connected, station.disconnected): не вернулась вовремя
//   (минута после обрыва, 3 — после смены режима) — у неё ничего не играет;
// - panelStations — виджету «Радио» на столе пульта (panel.js).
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

const english = () => host.i18n.locale === "en";

// The own list in the home's language: an English home gets the international one.
const own = () => (english() ? OWN_EN : OWN);

// The name or genre without the English filler words; in Russian the query stays as it is.
function asked(query) {
  if (!english()) return query;
  const words = normalize(query).split(" ").filter((word) => word && !EN_SKIP.has(word));
  return words.length > 0 ? words.join(" ") : String(query ?? "");
}

const SERVERS = ["de1.api.radio-browser.info", "de2.api.radio-browser.info", "fi1.api.radio-browser.info"];
// Голосовой вызов ограничен 2 с: каталог должен ответить раньше.
const BUDGET_MS = 1600;
// Из каталога — только то, что колонка проверенно играет: MP3 и HLS по https. AAC — когда пройдёт проба на «Рекорде».
const CODECS = ["MP3"];

function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

// Слово находится по основе: «джазовое» находит «джаз», «спокойную» — «спокойная».
function stem(word) {
  return word.length > 4 ? word.slice(0, -2) : word.length === 4 ? word.slice(0, 3) : word;
}

const SKIP = new Set(["радио", "радиостанцию", "станцию", "музыка", "музыку", "музыки", "песни", "что", "нибудь", "какое", "какую", "мне", "по", "на", "в", "и"]);

function score(query, station) {
  const en = english();
  const words = normalize(query).split(" ").filter((word) => word.length > 1 && !SKIP.has(word) && !(en && EN_SKIP.has(word)));
  if (words.length === 0) return 0;
  const haystack = normalize([station.title, ...station.aliases, ...station.tags].join(" "));
  // In English a genre word also finds the station's Russian tag: «jazz» — «джаз».
  const found = (word) => haystack.includes(stem(word)) || (en && EN_WORDS[word] && haystack.includes(stem(EN_WORDS[word])));
  return words.filter(found).length / words.length;
}

function item(station) {
  return {
    id: station.id,
    title: station.title,
    url: station.url,
    format: station.url.includes(".m3u8") ? "HLS" : "MP3",
    subtitle: station.tags.join(", "),
  };
}

function ownFind(query, limit) {
  if (!normalize(query)) return own().slice(0, limit).map(item);
  return own().map((station) => [score(query, station), station])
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
        timeoutMs: left - 50,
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

// The country to search the catalog in: the one the person set; none set — Russia in a Russian home, and the whole
// world in an English one (English is spoken in many countries, so no one of them comes first).
function countryOf() {
  const set = String(host.settings.get("country") ?? "").trim().toUpperCase();
  return set || (english() ? "" : "RU");
}

async function catalogFind(query, limit, until) {
  const key = normalize(query);
  if (!key || host.settings.get("catalog") === false) return [];
  const missed = misses.get(key);
  if (missed && Date.now() - missed < 30_000) return [];
  const country = countryOf();
  const common = `hidebroken=true&is_https=true&order=clickcount&reverse=true&limit=${limit}`;
  const tag = GENRES[key] ?? (english() ? EN_GENRES[key] : undefined);
  const path = tag
    ? `/json/stations/search?tag=${encodeURIComponent(tag)}${country ? `&countrycode=${country}` : ""}&${common}`
    : `/json/stations/search?name=${encodeURIComponent(query)}&${common}`;
  const found = (await browse(path, until))
    .filter((station) => station.lastcheckok === 1 && /^https:\/\//.test(station.url_resolved ?? ""))
    .filter((station) => CODECS.includes(String(station.codec).toUpperCase()) || station.hls)
    // The country's stations first, then the rest of the world.
    .sort((a, b) => (country ? (b.countrycode === country) - (a.countrycode === country) : 0))
    .map(fromCatalog);
  if (found.length === 0) misses.set(key, Date.now());
  return found;
}

// Станции, на которых колонка молчала или не смогла играть (этап 5а): помнятся неделю и уходят в конец выдачи — если
// назвать такую станцию, она всё равно попробует включиться.
const BROKEN_MS = 7 * 24 * 3600 * 1000;

function brokenAt(id) {
  const at = host.kv.get(`broken:${id}`);
  return typeof at === "number" && Date.now() - at < BROKEN_MS ? at : null;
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
async function find(said, limit) {
  const query = asked(said);
  const own = ownFind(query, limit);
  if (own.length > 0 || !normalize(query)) return own;
  try {
    return await catalogFind(query, limit, Date.now() + BUDGET_MS);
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

// Своя очередь: до 60 станций, по одной на колонку. Позицию в ней берём из «что играет сейчас» (now:<устройство>,
// его пишет onPlayer), а не из своего индекса, — иначе «дальше» встроенного плеера и «переключи станцию» разойдутся.
const QUEUE_MAX = 60;
const queueKey = (device) => `queue:${device}`.slice(0, 100);

function rememberQueue(device, items) {
  const seen = new Set();
  const queue = items
    .filter((one) => one?.url && !seen.has(one.url) && seen.add(one.url))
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
  for (let step = 0; step < queue.length; step += 1) {
    at += delta;
    if (at < 0) return { say: host.i18n.t(T, "first") };
    if (at >= queue.length) return { say: host.i18n.t(T, "last") };
    const one = queue[at];
    if (brokenAt(one.id)) continue;
    host.kv.set("last", one);
    // Отдаём хвост очереди, а не одну станцию: тогда и «дальше» встроенного плеера идёт по тому же списку.
    return { play: queue.slice(at).filter((next) => !brokenAt(next.id)), say: host.i18n.t(T, "nowOn", { title: one.title }) };
  }
  return { say: host.i18n.t(T, delta > 0 ? "last" : "first") };
}

// «Включи радио джаз». Без названия — последняя станция, которую включали, без повторного поиска: если её нет,
// отдаём null, и встроенное радио включит первую из своего списка.
export async function playStation({ station, request } = {}) {
  const device = String(request?.device ?? "");
  let asked = String(station ?? "").trim();
  if (!asked) {
    const last = lastStation();
    if (last) {
      const rest = workingFirst(own().map(item).filter((one) => one.url !== last.url));
      return { play: rememberQueue(device, [last, ...rest]) };
    }
    // До 2.1.5 последняя станция хранилась названием: её ищут по нему один раз, дальше она хранится объектом.
    const named = host.kv.get("last");
    asked = typeof named === "string" ? named.trim() : "";
    if (!asked) return null;
  }
  const found = workingFirst(await find(asked, 20));
  if (found.length === 0) return null;
  // «Дальше» переключает на следующую: остальное найденное, потом свой список; нерабочие — в конце.
  const seen = new Set(found.map((one) => one.url));
  const rest = workingFirst(own().map(item).filter((one) => !seen.has(one.url)));
  const queue = rememberQueue(device, [...found, ...rest]);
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
export async function radioPlay({ station }) {
  const answer = await playStation({ station: String(station ?? "") });
  if (!answer) return { found: false, note: host.i18n.t(T, "noStation") };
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
  host.kv.set(`broken:${id}`, Date.now());
  const silent = own().find((station) => station.id === id);
  const near = (station) => (silent ? station.tags.filter((tag) => silent.tags.includes(tag)).length : 0);
  const next = own().filter((station) => station.id !== id && !brokenAt(station.id))
    .sort((a, b) => near(b) - near(a))
    .map(item);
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

// Виджету «Радио» на столе пульта: что играет сейчас на колонке пульта и с какого времени, свои станции, какие молчали,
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
    stations: own().map((station) => ({ id: station.id, title: station.title, tags: station.tags, broken: brokenAt(station.id) !== null })),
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

// Источник радио для встроенного навыка: по названию, без названия — свой список.
export async function stations({ query, limit }) {
  return await find(String(query ?? ""), Math.min(Number(limit) || 20, 50));
}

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
  },
};

// Карточка на столе пульта (docs/plugins/cards.md): что играет и свои станции; молчавшие на колонке помечены. Пульт
// перечитывает её раз в минуту — «играет 12 мин» идёт само.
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
    // Играет — волны звука, молчит — тихое сияние (docs/plugins/cards.md, «Вид»).
    look: now
      ? { scene: "waves", colors: ["#3d1a78", "#7b2ff7", "#e0479e"] }
      : { scene: "aurora", colors: ["#0b1030", "#24124d"] },
    say: now ? host.i18n.t(T, "sayPlaying", { title: now.title }) : host.i18n.t(T, "sayIdle"),
  };
}
