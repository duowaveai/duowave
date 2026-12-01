// «Папки» — голосом по домашней папке DuoWave (docs/plans/shared-folders.md). «Что в папке Фото», «открой папку
// Рецепты», «покажи фото из Отпуска», «прочитай файл борщ», «найди рецепт борща», «запиши в папку Рецепты блины…»,
// «что на флешке». Дальше разговор идёт без «Алиса» три минуты: «дальше», «предыдущая», «назад», «номер три»,
// «открой …», «прочитай», «найди …», «запиши …», «хватит».
//
// Фото и видео открываются и окном на экране компьютера (device/screen): «оставь», «закрой», «пауза», «продолжи»;
// агенту — folder_show и folder_play, окнами он правит инструментами screen_* шлюза.
//
// Где человек сейчас — в своём kv по колонке (`walk:<колонка>`), последняя колонка — `last`: большая карточка на столе
// показывает то же место, её кнопки ведут ту же прогулку. Код ничего не решает о том, что уходит из дома: шлюз говорит
// `speak` у папки (можно ли называть файлы вслух — свой голос или галочка), а облачной модели без галочки папка сама не
// даётся. Без `speak` «Папки» говорят только числа и «на экране».

const HOME = "files/home";
const ATTACHED = "files/home/Connected";
const PAGE = 200;
const SAID = 5;
const CHUNK = 900;
const WALK = { handler: "walk" };
const SCREEN = "device/screen";
const SHOWN = ["image", "video", "audio"];

// ——— Тексты на языке дома ———

const T = {
  ru: {
    folder: { one: "папка", few: "папки", many: "папок" },
    file: { one: "файл", few: "файла", many: "файлов" },
    things: { one: "вещь", few: "вещи", many: "вещей" },
    windows: { one: "окно", few: "окна", many: "окон" },
    recordings: { one: "запись", few: "записи", many: "записей" },
    and: " и ",
    nothing: "ничего",
    empty: "В «{title}» пусто.",
    onScreenCounts: "В «{title}» {counts}. Они на экране.",
    listFirst: "В «{title}» {counts}: {names}{more}. Что открыть?",
    listNext: "Дальше: {names}{more}. Что открыть?",
    more: ", и ещё {rest}",
    showing: "Показываю «{name}».",
    showingBare: "Показываю на экране.",
    videoNoScreen: "Видео показываю окном на компьютере с приложением DuoWave, а его здесь нет.",
    playingOnScreen: "Включаю «{name}» на экране.",
    playingOnScreenBare: "Включаю на экране.",
    playing: "Включаю «{name}».",
    playingBare: "Включаю.",
    cantRead: "Этот файл на экране: прочитать его вслух я не могу.",
    unreadable: "Не читается: {error}",
    thatsAll: "Это всё.",
    textOnScreen: "Текст на экране.",
    goOn: " … Дальше?",
    restOnScreen: "Остальное на экране.",
    nothingMore: "Больше ничего. Скажите название или «назад».",
    listStart: "Это начало списка.",
    last: "Это последняя.",
    first: "Это первая.",
    noFolders: "Папок пока нет.",
    folderList: "Папки: {names}. Какую открыть?",
    noFolder: "Папки «{name}» нет. Скажите «какие у меня папки».",
    folderNotFound: "Папки «{name}» не нашла.",
    noPhotos: "В «{title}» нет фотографий.",
    photo: "фото",
    photosFirst: "В «{title}» {count} {photos}. Показываю первое.",
    nothingFound: "Ничего не нашла по «{query}».",
    found: "Нашла «{name}». {rest}",
    whichFolder: "В какую папку? Скажите: «запиши в папку Рецепты …».",
    whatToWrite: "Что записать?",
    written: "Записала «{name}» в «{folder}».",
    driveNotOpen: "Флешка подключена, но ещё не открыта. Открыть?",
    noDrives: "Флешек не вижу.",
    aDrive: "флешка",
    driveFound: "Подключена {name}. Посмотреть, что на ней?",
    notOpening: "Хорошо, не открываю.",
    yesOrNo: "Открыть флешку? Скажите «да» или «нет».",
    opened: "Открыла. {rest}",
    notOpened: "Не открылась: {error}",
    noMedia: "Здесь нет фото, видео и звука.",
    openedWindows: "открыла {count} {windows}",
    windowsOnlyApp: "окнами показываю только на компьютере с приложением DuoWave",
    playingRecordings: "включаю {count} {recordings}",
    closed: "Закрыла.",
    noWindow: "Окна «{name}» нет.",
    ok: "Хорошо.",
    kept: "Оставила на экране.",
    nothingToKeep: "На экране нечего оставлять.",
    paused: "Пауза.",
    nothingPlays: "Ничего не играет.",
    resumed: "Продолжаю.",
    nothingPaused: "Ничего не на паузе.",
    whatToRead: "Что прочитать? Скажите название.",
    notFound: "Не нашла «{query}».",
    sayFolder: "Скажите название папки.",
    notUnderstood: "Не поняла. Скажите название, «дальше», «назад» или «хватит».",
    cardHint: "Скажите: «Алиса, что в папке Фото»",
    homeFolders: "Папки дома.",
    position: "{where} · {at} из {total}",
    back: "Назад",
    previous: "Предыдущая",
    next: "Следующая",
    onward: "Дальше",
    up: "Наверх",
    emptyCard: "Пусто.",
    note: "Заметка",
    saved: "Записано.",
    kind_folder: "папка",
    kind_image: "фото",
    kind_text: "текст",
    kind_pdf: "pdf",
    kind_doc: "документ",
    kind_audio: "звук",
    kind_video: "видео",
    kind_other: "файл",
  },
  en: {
    folder: { one: "folder", other: "folders" },
    file: { one: "file", other: "files" },
    things: { one: "item", other: "items" },
    windows: { one: "window", other: "windows" },
    recordings: { one: "recording", other: "recordings" },
    and: " and ",
    nothing: "nothing",
    empty: "“{title}” is empty.",
    onScreenCounts: "“{title}” has {counts}. They’re on the screen.",
    listFirst: "“{title}” has {counts}: {names}{more}. Which one should I open?",
    listNext: "Next: {names}{more}. Which one should I open?",
    more: ", and {rest} more",
    showing: "Showing “{name}”.",
    showingBare: "Showing it on the screen.",
    videoNoScreen: "I show videos in a window on a computer with the DuoWave app, and there isn’t one here.",
    playingOnScreen: "Playing “{name}” on the screen.",
    playingOnScreenBare: "Playing it on the screen.",
    playing: "Playing “{name}”.",
    playingBare: "Playing.",
    cantRead: "This file is on the screen: I can’t read it aloud.",
    unreadable: "I can’t read it: {error}",
    thatsAll: "That’s all.",
    textOnScreen: "The text is on the screen.",
    goOn: " … Shall I go on?",
    restOnScreen: "The rest is on the screen.",
    nothingMore: "That’s everything. Say a name or “back”.",
    listStart: "This is the start of the list.",
    last: "That’s the last one.",
    first: "That’s the first one.",
    noFolders: "There are no folders yet.",
    folderList: "Folders: {names}. Which one should I open?",
    noFolder: "There’s no folder “{name}”. Say “what folders do I have”.",
    folderNotFound: "I couldn’t find the folder “{name}”.",
    noPhotos: "There are no photos in “{title}”.",
    photo: { one: "photo", other: "photos" },
    photosFirst: "“{title}” has {count} {photos}. Showing the first one.",
    nothingFound: "I found nothing for “{query}”.",
    found: "Found “{name}”. {rest}",
    whichFolder: "Which folder? Say: “write to the folder Recipes …”.",
    whatToWrite: "What should I write?",
    written: "Wrote “{name}” to “{folder}”.",
    driveNotOpen: "A USB drive is connected but not open yet. Open it?",
    noDrives: "I don’t see any USB drives.",
    aDrive: "A USB drive",
    driveFound: "{name} is connected. Shall I see what’s on it?",
    notOpening: "OK, I won’t open it.",
    yesOrNo: "Open the USB drive? Say “yes” or “no”.",
    opened: "Opened it. {rest}",
    notOpened: "It didn’t open: {error}",
    noMedia: "There are no photos, videos or sounds here.",
    openedWindows: "opened {count} {windows}",
    windowsOnlyApp: "I can only show windows on a computer with the DuoWave app",
    playingRecordings: "playing {count} {recordings}",
    closed: "Closed.",
    noWindow: "There’s no window “{name}”.",
    ok: "OK.",
    kept: "Kept it on the screen.",
    nothingToKeep: "There’s nothing on the screen to keep.",
    paused: "Paused.",
    nothingPlays: "Nothing is playing.",
    resumed: "Resuming.",
    nothingPaused: "Nothing is paused.",
    whatToRead: "What should I read? Say its name.",
    notFound: "I couldn’t find “{query}”.",
    sayFolder: "Say the folder’s name.",
    notUnderstood: "I didn’t get that. Say a name, “next”, “back” or “stop”.",
    cardHint: "Say: “Alice, what’s in the folder Photos”",
    homeFolders: "Home folders.",
    position: "{where} · {at} of {total}",
    back: "Back",
    previous: "Previous",
    next: "Next",
    onward: "Next",
    up: "Up",
    emptyCard: "Empty.",
    note: "Note",
    saved: "Saved.",
    kind_folder: "folder",
    kind_image: "photo",
    kind_text: "text",
    kind_pdf: "pdf",
    kind_doc: "document",
    kind_audio: "sound",
    kind_video: "video",
    kind_other: "file",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// ——— Слова ———

function norm(text) {
  return String(text ?? "")
    .toLowerCase()
    .replace(/ё/g, "е")
    .replace(/[«»"'’“”.,!?:;()_]/g, " ")
    .replace(/[-–—]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

// Имя без расширения: «Борщ.txt» → «Борщ».
function stem(name) {
  const text = String(name ?? "");
  const dot = text.lastIndexOf(".");
  return dot > 0 && text.length - dot <= 6 ? text.slice(0, dot) : text;
}

function distance(a, b) {
  const row = Array.from({ length: b.length + 1 }, (_, index) => index);
  for (let i = 1; i <= a.length; i += 1) {
    let previous = row[0];
    row[0] = i;
    for (let j = 1; j <= b.length; j += 1) {
      const kept = row[j];
      row[j] = Math.min(row[j] + 1, row[j - 1] + 1, previous + (a[i - 1] === b[j - 1] ? 0 : 1));
      previous = kept;
    }
  }
  return row[b.length];
}

// Кириллица латиницей: «скриншот» — «skrinshot», рядом с «Screenshot» в имени файла.
const LATIN = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ж: "zh", з: "z", и: "i", й: "y", к: "k", л: "l", м: "m", н: "n",
  о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f", х: "h", ц: "ts", ч: "ch", ш: "sh", щ: "sch", ъ: "", ы: "y",
  ь: "", э: "e", ю: "yu", я: "ya",
};

function latin(text) {
  return [...text].map((letter) => LATIN[letter] ?? letter).join("");
}

function likenessOf(a, b) {
  if (!a || !b) return 0;
  if (a === b) return 1;
  if (b.startsWith(`${a} `) || a.startsWith(`${b} `)) return 0.9;
  const shortest = Math.min(a.length, b.length);
  if (shortest >= 4 && a.slice(0, shortest - 2) === b.slice(0, shortest - 2)) return 0.85;
  const words = b.split(" ");
  if (a.length >= 4 && words.some((word) => word.length >= 4 && (word.startsWith(a.slice(0, -1)) || a.startsWith(word.slice(0, -1))))) {
    return 0.75;
  }
  let score = 1 - distance(a, b) / Math.max(a.length, b.length);
  // Одно слово — на похожее слово имени: «скриншот» на «Screenshot 2026-11-13 at 16.01.11».
  if (a.length >= 5 && !a.includes(" ")) {
    for (const word of words) {
      if (word.length >= 5) score = Math.max(score, 1 - distance(a, word) / Math.max(a.length, word.length));
    }
  }
  return score;
}

// Насколько сказанное похоже на имя: «отпуска» — на «Отпуск», «борщ» — на «Борщ украинский», «скриншот» — на
// «Screenshot…» (сказанное по-русски сравнивается и латиницей).
function likeness(said, name) {
  const a = norm(said);
  const b = norm(stem(name));
  const direct = likenessOf(a, b);
  const crossed = /[а-я]/.test(a + b) && /[a-z]/.test(a + b) ? likenessOf(latin(a), latin(b)) : 0;
  return Math.max(direct, crossed);
}

function scored(said, entries) {
  let top = null;
  for (const entry of entries) {
    const score = likeness(said, entry.name);
    if (score > 0 && (!top || score > top.score)) top = { entry, score };
  }
  return top;
}

function best(said, entries, at = 0.6) {
  const top = scored(said, entries);
  return top && top.score >= at ? top.entry : null;
}

const ORDINALS = {
  первый: 1, первая: 1, первую: 1, первое: 1, второй: 2, вторая: 2, вторую: 2, второе: 2, третий: 3, третья: 3,
  третью: 3, третье: 3, четвертый: 4, четвертая: 4, четвертую: 4, пятый: 5, пятая: 5, пятую: 5, шестой: 6, шестую: 6,
  седьмой: 7, седьмую: 7, восьмой: 8, восьмую: 8, девятый: 9, девятую: 9, десятый: 10, десятую: 10,
};
const NUMBERS = { один: 1, одна: 1, два: 2, две: 2, три: 3, четыре: 4, пять: 5, шесть: 6, семь: 7, восемь: 8, девять: 9, десять: 10 };
// По-английски: «number three», «the third».
const ORDINALS_EN = {
  first: 1, second: 2, third: 3, fourth: 4, fifth: 5, sixth: 6, seventh: 7, eighth: 8, ninth: 9, tenth: 10,
};
const NUMBERS_EN = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10 };

function numberIn(text) {
  const words = norm(text).split(" ");
  for (const word of words) {
    if (/^\d+$/.test(word)) return Number(word);
    if (ORDINALS[word]) return ORDINALS[word];
    if (NUMBERS[word]) return NUMBERS[word];
    if (ORDINALS_EN[word]) return ORDINALS_EN[word];
    if (NUMBERS_EN[word]) return NUMBERS_EN[word];
  }
  return null;
}

function counted(folders, files) {
  const parts = [];
  if (folders) parts.push(`${folders} ${t("folder", { count: folders })}`);
  if (files) parts.push(`${files} ${t("file", { count: files })}`);
  return parts.join(t("and")) || t("nothing");
}

const nameOf = (address) => String(address ?? "").split("/").pop();

// Папка-участник, в которой лежит адрес: files/home/Photos или files/home/Connected/Флешка.
function folderOf(address) {
  const parts = String(address ?? "").split("/");
  if (parts[0] !== "files") return address;
  if (parts[1] === "home" && parts[2] === "Connected" && parts.length > 3) return parts.slice(0, 4).join("/");
  return parts.slice(0, 3).join("/");
}

function capital(text) {
  const value = String(text ?? "").trim();
  return value ? value[0].toUpperCase() + value.slice(1) : value;
}

// ——— Где человек ———

function deviceOf(request) {
  return String(request?.device ?? "panel");
}

function walkOf(device) {
  return host.kv.get(`walk:${device}`) ?? null;
}

function keep(device, walk) {
  host.kv.set(`walk:${device}`, walk);
  host.kv.set("last", device);
}

// ——— Экран ———

// Окна на экране компьютера (device/screen, gateway/src/screen): фото, видео, звук — каждое своим окном поверх всех.
// Ссылку на файл даёт шлюз (`media` папки), экран показывает только её. Без `add` новые окна встают на место временных;
// оставленные («оставь») стоят, пока их не закроют. Экрана нет (шлюз на колонке, нет приложения DuoWave) — бросает.
async function onScreen(addresses, add = false) {
  const items = [];
  for (const address of addresses) {
    const media = await host.bus.call(address, "media", {});
    items.push({ kind: media.kind, title: media.title, file: media.file, from: address });
  }
  const answer = await host.bus.call(SCREEN, "open", { items, add });
  return answer.opened ?? [];
}

// То же без экрана — null: тогда показывает только карточка на столе.
async function screenTry(addresses, add = false) {
  try {
    return await onScreen(addresses, add);
  } catch {
    return null;
  }
}

// Окнам: оставить, закрыть, пауза, продолжить; не вышло (окна уже нет, экрана нет) — null.
async function toScreen(handle, input = {}) {
  try {
    return await host.bus.call(SCREEN, handle, input);
  } catch {
    return null;
  }
}

// ——— Папка ———

// Папки дома, которые приложению видны (его связи на шине): имя для голоса — заголовок участника.
async function known() {
  const seen = await host.bus.list();
  return seen
    .filter((participant) => participant.address.startsWith(`${HOME}/`) && participant.address !== ATTACHED)
    .map((participant) => ({ address: participant.address, name: participant.title, folder: true, kind: "folder" }));
}

// Подписи папок дома, как их даёт шлюз на языке дома: на диске Photos, вслух — «Фото». Своя папка человека — своё имя.
async function titles() {
  const seen = await host.bus.list();
  return new Map(seen.filter((participant) => participant.address.startsWith(`${HOME}/`)).map((participant) => [participant.address, participant.title]));
}

// Имя для голоса и карточки: у папки дома — её подпись, у остального — имя на диске.
function titleOf(address, names) {
  return names?.get(address) ?? nameOf(address);
}

// Можно ли называть файлы этой папки вслух (шлюз считает: свой голос или галочка «Голос может называть файлы»).
async function speakable(address) {
  try {
    const stat = await host.files.stat(folderOf(address));
    return stat.speak === true;
  } catch {
    return false;
  }
}

async function listing(path) {
  return host.files.list(path, { limit: PAGE });
}

// «Фото › Отпуск 2025 › 1.png»: папка дома — подписью, «Подключено» перед флешкой не говорится.
function crumbs(path, names) {
  const text = String(path ?? "");
  const parts = text.split("/").slice(2);
  if (!text.startsWith(`${HOME}/`)) return parts.join(" › ");
  if (parts[0] === "Connected" && parts.length > 1) return parts.slice(1).join(" › ");
  return [titleOf(`${HOME}/${parts[0]}`, names), ...parts.slice(1)].join(" › ");
}

// Список вслух: до пяти имён и «и ещё», или — без `speak` — только числа.
async function sayList(path, page, speak, from = 0) {
  const title = titleOf(path, await titles());
  if (page.total === 0) return t("empty", { title });
  const folders = page.items.filter((item) => item.folder).length;
  const counts = counted(folders, page.total - folders);
  if (!speak) return t("onScreenCounts", { title, counts });
  const said = page.items.slice(from, from + SAID).map((item) => stem(item.name));
  const rest = page.total - from - said.length;
  const more = rest > 0 ? t("more", { rest }) : "";
  return t(from === 0 ? "listFirst" : "listNext", { title, counts, names: said.join(", "), more });
}

async function goTo(device, path) {
  const page = await listing(path);
  const speak = await speakable(path);
  keep(device, { path, items: page.items, total: page.total, said: SAID, open: null, kind: null, part: 0, offset: 0 });
  return { say: await sayList(path, page, speak), continue: WALK };
}

// Открыть строку списка: папку — зайти, картинку — показать, документ — прочитать, звук — сыграть.
async function openItem(device, walk, item) {
  if (item.folder) return goTo(device, item.address);
  const speak = await speakable(item.address);
  const index = walk.items.findIndex((entry) => entry.address === item.address);
  const shown = { ...walk, open: item.address, kind: item.kind, index, part: 0, offset: 0 };
  if (item.kind === "image") {
    keep(device, shown);
    await screenTry([item.address]);
    return { say: speak ? t("showing", { name: stem(item.name) }) : t("showingBare"), continue: WALK };
  }
  if (item.kind === "video") {
    keep(device, shown);
    const opened = await screenTry([item.address]);
    if (!opened) return { say: t("videoNoScreen"), continue: WALK };
    return { say: speak ? t("playingOnScreen", { name: stem(item.name) }) : t("playingOnScreenBare"), continue: WALK };
  }
  if (item.kind === "audio") {
    const element = await host.files.play(item.address);
    keep(device, shown);
    return { say: speak ? t("playing", { name: stem(item.name) }) : t("playingBare"), play: [element] };
  }
  if (["text", "pdf", "doc"].includes(item.kind)) {
    keep(device, shown);
    return readOn(device, shown, speak);
  }
  keep(device, shown);
  return { say: t("cantRead"), continue: WALK };
}

// Следующий кусок текста: по ~900 знаков, на границе предложения.
async function readOn(device, walk, speak) {
  let { part = 0, offset = 0 } = walk;
  let text;
  try {
    text = await host.files.text(walk.open, { part });
  } catch (error) {
    return { say: t("unreadable", { error: String(error?.message ?? error).slice(0, 200) }), continue: WALK };
  }
  let rest = text.text.slice(offset);
  if (!rest.trim()) {
    if (part + 1 >= text.parts) return { say: t("thatsAll"), continue: WALK };
    part += 1;
    offset = 0;
    text = await host.files.text(walk.open, { part });
    rest = text.text;
  }
  let piece = rest.slice(0, CHUNK);
  if (rest.length > CHUNK) {
    const cut = Math.max(piece.lastIndexOf(". "), piece.lastIndexOf("\n"));
    if (cut > CHUNK / 2) piece = piece.slice(0, cut + 1);
  }
  keep(device, { ...walk, part, offset: offset + piece.length, reading: piece });
  if (!speak) return { say: t("textOnScreen"), continue: WALK };
  const more = offset + piece.length < text.text.length || part + 1 < text.parts;
  return { say: `${piece.trim()}${more ? t("goOn") : ""}`.slice(0, 1000), continue: WALK };
}

// Соседняя вещь того же рода: «следующая» фотография, «предыдущий» документ.
async function step(device, walk, by) {
  if (!walk.open) {
    if (by > 0 && walk.said < walk.total) {
      const page = { items: walk.items, total: walk.total };
      const speak = await speakable(walk.path);
      keep(device, { ...walk, said: walk.said + SAID });
      return { say: speak ? await sayList(walk.path, page, true, walk.said) : t("restOnScreen"), continue: WALK };
    }
    return { say: by > 0 ? t("nothingMore") : t("listStart"), continue: WALK };
  }
  const same = walk.items.filter((item) => !item.folder && (item.kind === walk.kind || walk.kind === null));
  const at = same.findIndex((item) => item.address === walk.open);
  const next = same[at + by];
  if (!next) return { say: by > 0 ? t("last") : t("first"), continue: WALK };
  return openItem(device, walk, next);
}

// ——— Голос ———

export async function folders({ request }) {
  const list = await known();
  const device = deviceOf(request);
  keep(device, { path: null, items: list, total: list.length, said: list.length, open: null, kind: null });
  if (list.length === 0) return t("noFolders");
  return { say: t("folderList", { names: list.map((folder) => folder.name).join(", ") }), continue: WALK };
}

async function folderNamed(name) {
  const list = await known();
  // «Photos from the Holiday»: артикль — не часть имени.
  return best(String(name ?? "").replace(/^(?:the|my)\s+/i, ""), list);
}

export async function openFolder({ name, request }) {
  const folder = await folderNamed(name);
  if (!folder) return t("noFolder", { name });
  return goTo(deviceOf(request), folder.address);
}

// «Покажи фото из отпуска»: папка — среди папок дома, а не нашлась — среди вложенных; первая картинка на экране.
export async function photos({ name, request }) {
  const device = deviceOf(request);
  let folder = await folderNamed(name);
  if (!folder) {
    for (const home of await known()) {
      const found = await host.files.find(home.address, name, { limit: 5 }).catch(() => ({ items: [] }));
      folder = found.items.find((item) => item.folder) ?? null;
      if (folder) break;
    }
  }
  if (!folder) return t("folderNotFound", { name });
  const page = await listing(folder.address);
  keep(device, { path: folder.address, items: page.items, total: page.total, said: SAID, open: null, kind: "image" });
  const first = page.items.find((item) => item.kind === "image");
  const title = titleOf(folder.address, await titles());
  if (!first) return { say: t("noPhotos", { title }), continue: WALK };
  const pictures = page.items.filter((item) => item.kind === "image").length;
  const answer = await openItem(device, walkOf(device), first);
  return { ...answer, say: t("photosFirst", { title, count: pictures, photos: t("photo", { count: pictures }) }) };
}

// Ищет по всем папкам дома (и по укороченному слову: «борща» — «борщ»).
async function findEverywhere(query, within) {
  const roots = within ? [{ address: within }] : await known();
  const hits = [];
  const words = [query];
  const short = norm(query).replace(/[аеиоуыэюяйь]+$/u, "");
  if (short.length >= 3 && short !== norm(query)) words.push(short);
  for (const root of roots) {
    for (const word of words) {
      const found = await host.files.find(root.address, word, { limit: 10 }).catch(() => ({ items: [] }));
      for (const item of found.items) if (!hits.some((hit) => hit.address === item.address)) hits.push(item);
    }
  }
  hits.sort((a, b) => b.score - a.score);
  return hits;
}

export async function find({ query, request }) {
  const device = deviceOf(request);
  const hits = await findEverywhere(query);
  if (hits.length === 0) return t("nothingFound", { query });
  const top = hits[0];
  const path = top.address.split("/").slice(0, -1).join("/");
  const page = await listing(path);
  const walk = { path, items: page.items, total: page.total, said: SAID, open: null, kind: null };
  keep(device, walk);
  const answer = await openItem(device, walk, page.items.find((item) => item.address === top.address) ?? top);
  if (hits.length > 1 && answer.say && (await speakable(top.address))) {
    return { ...answer, say: t("found", { name: stem(top.name), rest: answer.say }).slice(0, 1000) };
  }
  return answer;
}

export async function readFile({ name, request }) {
  const device = deviceOf(request);
  const walk = walkOf(device);
  const here = walk?.items ? best(name, walk.items.filter((item) => !item.folder)) : null;
  if (here) return openItem(device, walk, here);
  return find({ query: name, request });
}

// «Запиши в папку Рецепты блины два яйца стакан муки»: папка — первые слова, имя файла — следующее слово.
export async function write({ rest, request }) {
  const words = String(rest ?? "").trim().split(/\s+/);
  const list = await known();
  // The folder's name is the first one to three words: the take that is most like a folder wins («мои рецепты»).
  let chosen = null;
  for (let take = 1; take <= Math.min(3, words.length - 1); take += 1) {
    const said = words.slice(0, take).join(" ");
    for (const folder of list) {
      const score = likeness(said, folder.name);
      if (score >= 0.75 && (!chosen || score > chosen.score)) chosen = { folder, take, score };
    }
  }
  if (chosen) return writeInto(deviceOf(request), chosen.folder.address, words.slice(chosen.take).join(" "));
  return t("whichFolder");
}

async function writeInto(device, folder, said) {
  const text = String(said ?? "").trim();
  if (!text) return { say: t("whatToWrite"), continue: WALK };
  const parts = text.match(/^(.+?)\s*[:—–-]\s+(.+)$/s);
  const name = capital(parts ? parts[1] : text.split(/\s+/)[0]).slice(0, 60);
  const body = parts ? capital(parts[2]) : capital(text);
  let address = `${folder}/${name}.txt`;
  for (let n = 2; n < 50; n += 1) {
    const there = await host.files.stat(address).then(() => true).catch(() => false);
    if (!there) break;
    address = `${folder}/${name} ${n}.txt`;
  }
  await host.files.write(address, `${body}\n`);
  const page = await listing(folder);
  keep(device, { path: folder, items: page.items, total: page.total, said: SAID, open: address, kind: "text", part: 0, offset: 0 });
  return { say: t("written", { name: nameOf(address).replace(/\.txt$/, ""), folder: titleOf(folder, await titles()) }), continue: WALK };
}

export async function drive({ request }) {
  const attached = await host.files.list(ATTACHED).catch(() => ({ items: [] }));
  const here = attached.items.filter((item) => item.here !== false);
  if (here.length === 0) {
    const offers = await host.bus.call(ATTACHED, "offers", {}).catch(() => ({ offers: [] }));
    if ((offers.offers ?? []).some((offer) => offer.kind === "drive")) {
      return { say: t("driveNotOpen"), continue: { handler: "driveAnswer" } };
    }
    return t("noDrives");
  }
  return goTo(deviceOf(request), here[here.length - 1].address);
}

// Флешку воткнули, колонка свободна: шлюз зовёт это сам (плитка на столе спрашивает тоже).
export function driveFound({ name, offer, request }) {
  host.kv.set(`offer:${deviceOf(request)}`, offer);
  // По-русски имя внутри фразы — со строчной («Подключена флешка»), по-английски оно начинает фразу.
  const label = String(name ?? t("aDrive"));
  const said = host.i18n.locale === "ru" ? label.toLowerCase() : label;
  return { say: t("driveFound", { name: said }), continue: { handler: "driveAnswer" } };
}

const YES = /^(да|давай|ага|конечно|посмотреть|покажи|открой|хочу|можно)/;
const NO = /^(нет|не надо|не нужно|потом|отмена|не сейчас)/;
// По-английски — целыми словами: «no» не должно ловить «now».
const YES_EN = /^(yes|yeah|yep|yup|sure|ok|okay|of course|please|go ahead|open|show|let s see|do it)(\s|$)/;
const NO_EN = /^(no|nope|nah|not now|not yet|later|cancel|don t|do not|never mind|skip)(\s|$)/;

export async function driveAnswer({ text, request }) {
  const device = deviceOf(request);
  const said = norm(text);
  const offer = host.kv.get(`offer:${device}`) ?? undefined;
  if (NO.test(said) || NO_EN.test(said)) {
    await host.bus.call(ATTACHED, "skip", offer ? { offer } : {}).catch(() => null);
    host.kv.delete(`offer:${device}`);
    return t("notOpening");
  }
  if (!YES.test(said) && !YES_EN.test(said)) return { say: t("yesOrNo"), continue: { handler: "driveAnswer" } };
  host.kv.delete(`offer:${device}`);
  try {
    const opened = await host.bus.call(ATTACHED, "look", offer ? { offer } : {});
    const answer = await goTo(device, opened.address);
    return { ...answer, say: t("opened", { rest: answer.say }).slice(0, 1000) };
  } catch (error) {
    return t("notOpened", { error: String(error?.message ?? error).slice(0, 200) });
  }
}

// «Открой все»: фото и видео папки — окнами (до восьми, на месте временных), звук — на колонку очередью.
async function openAll(state, request) {
  const media = (state.items ?? []).filter((item) => SHOWN.includes(item.kind));
  if (media.length === 0) return { say: t("noMedia"), continue: WALK };
  const pictures = media.filter((item) => item.kind !== "audio").slice(0, 8);
  const sounds = media.filter((item) => item.kind === "audio").slice(0, 20);
  const opened = pictures.length ? await screenTry(pictures.map((item) => item.address)) : [];
  const play = [];
  for (const sound of sounds) play.push(await host.files.play(sound.address));
  const parts = [];
  if (opened?.length) parts.push(t("openedWindows", { count: opened.length, windows: t("windows", { count: opened.length }) }));
  if (pictures.length && !opened) parts.push(t("windowsOnlyApp"));
  if (play.length) parts.push(t("playingRecordings", { count: play.length, recordings: t("recordings", { count: play.length }) }));
  const say = capital(`${parts.join(", ")}.`);
  keep(deviceOf(request), { ...state, open: null, kind: null });
  if (play.length) return { say, play };
  return { say, continue: WALK };
}

// Что человек назвал: в открытой папке или среди папок дома («открой документы», стоя в «Фото»); поровну — здешнее.
async function namedThing(state, said, foldersOnly = false) {
  const here = scored(said, state.items.filter((item) => !foldersOnly || item.folder));
  const home = scored(said, await known());
  const top = home && (!here || home.score > here.score) ? home : here;
  return top && top.score >= 0.6 ? top.entry : null;
}

// Фразы самого приложения: пока идёт разговор, всё сказанное приходит в walk, а не в них (живое 14.11: «что в папке
// фото» в разговоре было «Не поняла»).
const LIST_ASK = /^(какие (у меня |есть )?папки|мои папки|что в домашней папке)/;
const FOLDER_ASK = /^(?:что (?:лежит )?в папке|открой папку|покажи папку|зайди в папку|перейди в папку)\s+(.+)$/;
const PHOTOS_ASK = /^покажи (?:фото|фотографии|картинки|снимки) из\s+(.+)$/;
const DRIVE_ASK = /^(что на флешке|открой флешку|покажи флешку|что на диске)/;
// Те же фразы по-английски (norm делает из «what's» — «what s»).
const LIST_ASK_EN = /^(what folders (do i have|are there|have i got)|(show )?my folders|what s in (my|the) home folder)/;
const FOLDER_ASK_EN = /^(?:what s in(?: the)? folder|what is in(?: the)? folder|open(?: the)? folder|show(?: me)?(?: the)? folder|go to(?: the)? folder|go into(?: the)? folder)\s+(.+)$/;
const FOLDER_ASK_EN_AFTER = /^(?:what s in|what is in|open|show(?: me)?|go to|go into)(?: the| my)? (.+) folder$/;
const PHOTOS_ASK_EN = /^show (?:me )?(?:the )?(?:photos|pictures|images|snaps) from\s+(?:the |my )?(.+)$/;
const DRIVE_ASK_EN = /^(what s on the (usb |flash )?(drive|stick)|(open|show) the (usb |flash )?(drive|stick))/;

// Слова в разговоре: «дальше», «назад», «номер три», «открой отпуск», «прочитай», «найди…», «запиши…», «хватит»,
// и фразы приложения: «что в папке документы», «покажи фото из отпуска», «какие у меня папки», «что на флешке».
// Английские слова понимаются всегда, рядом с русскими: «next», «back», «number three», «the third», «read», «stop».
export async function walk({ text, request }) {
  const device = deviceOf(request);
  const state = walkOf(device);
  const said = norm(text);
  if (!state) return folders({ request });
  // «Закрой видео», «закрой отпуск» — те окна; просто «закрой», «хватит» — временные окна, и разговор кончен. «Stop»
  // латиницей — так его иногда слышит распознавание.
  const closing =
    said.match(/^(?:закрой|закрыть|убери)(?:\s+(?:окно|окна))?\s*(.*)$/) ??
    said.match(/^(?:close|hide)(?:\s+(?:it|them|the window|the windows|window|windows))?(?:\s+(?:the\s+)?(.*))?$/);
  if (closing && closing[1]) {
    const closed = await toScreen("close", { window: closing[1] });
    return { say: closed?.closed?.length ? t("closed") : t("noWindow", { name: closing[1] }), continue: WALK };
  }
  // «Всё» — конец, только само по себе: «все три открой» — открыть все (живое 14.11).
  if (
    closing ||
    /^(хватит|стоп|stop|спасибо|пока|отмена|выход)(\s|$)/.test(said) ||
    /^(все|всё)( спасибо)?$/.test(said) ||
    /^(enough|thanks|thank you|bye|goodbye|cancel|exit|quit|that s all|that s it|done|all done|i m done)(\s|$)/.test(said)
  ) {
    await toScreen("close", { window: "temporary" });
    return t("ok");
  }
  if (/^((открой|покажи|включи) (все|всё)|(все|всё)( \S+)? (открой|покажи|включи))/.test(said) || /^(open|show|play) (them )?(all|everything)(\s|$)/.test(said)) {
    return openAll(state, request);
  }
  // «Оставь» — окно того, что открыто сейчас, остаётся, пока его не закроют.
  if (/^(оставь|не закрывай|пусть останется)/.test(said) || /^(keep|leave it|don t close)(\s|$)/.test(said)) {
    const kept = await toScreen("keep", { window: state.open ?? "temporary" });
    return { say: kept?.kept?.length ? t("kept") : t("nothingToKeep"), continue: WALK };
  }
  if (/^(пауза|на паузу|поставь на паузу|останови)/.test(said) || /^(pause|hold on)(\s|$)/.test(said)) {
    const paused = await toScreen("pause", {});
    return { say: paused ? t("paused") : t("nothingPlays"), continue: WALK };
  }
  if (/^(продолжи|продолжай|играй|включи снова)/.test(said) || /^(resume|unpause|continue|keep playing|play again)(\s|$)/.test(said)) {
    const resumed = await toScreen("resume", {});
    return { say: resumed ? t("resumed") : t("nothingPaused"), continue: WALK };
  }
  if (LIST_ASK.test(said) || LIST_ASK_EN.test(said)) return folders({ request });
  if (DRIVE_ASK.test(said) || DRIVE_ASK_EN.test(said)) return drive({ request });
  const photosAsked = said.match(PHOTOS_ASK) ?? said.match(PHOTOS_ASK_EN);
  if (photosAsked) return photos({ name: photosAsked[1], request });
  const folderAsked = said.match(FOLDER_ASK) ?? said.match(FOLDER_ASK_EN) ?? said.match(FOLDER_ASK_EN_AFTER);
  if (folderAsked) {
    const folder = await namedThing(state, folderAsked[1], true);
    if (folder) return goTo(device, folder.address);
    return { say: t("noFolder", { name: folderAsked[1] }), continue: WALK };
  }
  if (/^(дальше|следующ|еще|ещё|вперед)/.test(said) || /^(next|more|go on|keep going|forward|carry on|continue reading)(\s|$)/.test(said)) {
    if (state.open && ["text", "pdf", "doc"].includes(state.kind)) return readOn(device, state, await speakable(state.open));
    return step(device, state, 1);
  }
  // «Shall I go on?» после куска текста: «yes» читает дальше.
  if (state.open && ["text", "pdf", "doc"].includes(state.kind) && /^(yes|yeah|yep|sure|ok|okay|please)(\s|$)/.test(said)) {
    return readOn(device, state, await speakable(state.open));
  }
  if (/^(предыдущ|обратно|прошл)/.test(said) || /^(the )?(previous|prev|last one|one before)(\s|$)/.test(said)) return step(device, state, -1);
  if (/^(назад|наверх|выше|вверх|выйди)/.test(said) || /^(back|go back|up|go up|level up|leave|exit folder)(\s|$)/.test(said)) {
    if (state.open) {
      keep(device, { ...state, open: null, kind: null });
      const speak = await speakable(state.path);
      return { say: await sayList(state.path, { items: state.items, total: state.total }, speak), continue: WALK };
    }
    if (!state.path) return folders({ request });
    const parts = state.path.split("/");
    const top = state.path === folderOf(state.path);
    if (top) return folders({ request });
    return goTo(device, parts.slice(0, -1).join("/"));
  }
  if (/^(прочитай|читай|прочти)/.test(said) || /^read(\s|$)/.test(said)) {
    const what = /^read(\s|$)/.test(said)
      ? said.replace(/^read(?: me| it| out| aloud)?(?:\s+|$)/, "").replace(/^(?:the )?(?:(?:file|document)(?:\s+|$))?/, "")
      : said.replace(/^(прочитай|читай|прочти)\s*/, "").replace(/^(файл|документ)\s*/, "");
    if (!what && state.open) return readOn(device, { ...state, part: 0, offset: 0 }, await speakable(state.open));
    const item = best(what, state.items.filter((entry) => !entry.folder));
    if (item) return openItem(device, state, item);
    return { say: t("whatToRead"), continue: WALK };
  }
  if (/^(найди|поищи|ищи)/.test(said) || /^(find|search|look for)(\s|$)/.test(said)) {
    const query = /^(find|search|look for)(\s|$)/.test(said)
      ? said.replace(/^(?:find|search(?: for)?|look for)(?:\s+|$)(?:the )?/, "")
      : said.replace(/^(найди|поищи|ищи)\s*/, "");
    const hits = await findEverywhere(query, state.path ?? undefined);
    if (hits.length === 0) return { say: t("notFound", { query }), continue: WALK };
    const top = hits[0];
    return find({ query: stem(top.name), request });
  }
  if ((/^(запиши|сохрани)/.test(said) || /^(write|save|note)(\s|$)/.test(said)) && state.path) {
    const note = /^(write|save|note)(\s|$)/.test(said)
      ? said.replace(/^(?:write(?: down)?|save|note(?: down)?)(?:\s+|$)/, "")
      : said.replace(/^(запиши|сохрани)\s*/, "");
    return writeInto(device, state.path, note);
  }
  if (/^(что тут|что здесь|список|повтори)/.test(said) || /^(what s here|what s in here|what is here|list|repeat|say again)(\s|$)/.test(said)) {
    const speak = state.path ? await speakable(state.path) : true;
    return { say: state.path ? await sayList(state.path, { items: state.items, total: state.total }, speak) : t("sayFolder"), continue: WALK };
  }
  const number =
    /^(номер|открой|покажи)?\s*\d/.test(said) ||
    /^(номер|первую|вторую|третью|четвертую|пятую|первый|второй|третий)/.test(said) ||
    /^((open|show|play|read) )?(number|no) ?\d/.test(said) ||
    /^((open|show|play|read) )?number /.test(said) ||
    /^((open|show|play|read) )?(the )?(first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth)( one)?$/.test(said)
      ? numberIn(said)
      : null;
  if (number && state.items[number - 1]) return openItem(device, state, state.items[number - 1]);
  // «Открой фото» — это папка «Фото»: слово рода снимается, только если за ним есть имя («открой фото 3»).
  const english = /^(open|show|go to|go into|play)(\s|$)/.test(said);
  const named = english
    ? said.replace(/^(?:open|show me|show|go to|go into|play)(?:\s+|$)(?:the )?/, "")
    : said.replace(/^(открой|покажи|зайди в|включи|давай)\s*/, "");
  const bare = english
    ? named.replace(/^(?:folder|file|photo|picture|video|document)\s+/, "")
    : named.replace(/^(папку|файл|фото)\s+/, "");
  const item = (await namedThing(state, bare)) ?? (bare !== named ? await namedThing(state, named) : null);
  if (item) return openItem(device, state, item);
  return { say: t("notUnderstood"), continue: WALK };
}

// ——— Карточка на столе ———

function rowsOf(text) {
  const rows = [];
  for (const paragraph of String(text ?? "").split("\n")) {
    let rest = paragraph.trim();
    while (rest && rows.length < 50) {
      rows.push({ text: rest.slice(0, 200) });
      rest = rest.slice(200);
    }
  }
  return rows;
}

const KINDS = ["folder", "image", "text", "pdf", "doc", "audio", "video", "other"];

export async function card() {
  const device = host.kv.get("last");
  const state = device ? walkOf(device) : null;
  if (!state || !state.path) {
    const list = await known();
    return {
      cap: t("cardHint"),
      rows: list.map((folder) => ({ text: folder.name, value: t("kind_folder"), tap: "cardOpen", with: { address: folder.address } })),
      empty: t("noFolders"),
      say: t("homeFolders"),
    };
  }
  const where = crumbs(state.open ? state.open : state.path, await titles());
  if (state.open && state.kind === "image") {
    const pictures = state.items.filter((item) => item.kind === "image");
    const at = pictures.findIndex((item) => item.address === state.open);
    return {
      cap: t("position", { where, at: at + 1, total: pictures.length }),
      picture: { address: state.open, caption: stem(nameOf(state.open)) },
      buttons: [
        { text: t("back"), tap: "cardUp" },
        { text: t("previous"), tap: "cardPrev" },
        { text: t("next"), tap: "cardNext" },
      ],
    };
  }
  if (state.open && ["text", "pdf", "doc"].includes(state.kind)) {
    let shown = state.reading;
    if (!shown) {
      shown = await host.files.text(state.open, { part: 0 }).then((text) => text.text).catch((error) => String(error?.message ?? error));
    }
    return {
      cap: where,
      rows: rowsOf(shown),
      buttons: [
        { text: t("back"), tap: "cardUp" },
        { text: t("onward"), tap: "cardNext" },
      ],
    };
  }
  return {
    cap: `${where} · ${state.total} ${t("things", { count: state.total })}`,
    rows: state.items.slice(0, 50).map((item) => ({
      text: item.name.slice(0, 200),
      value: KINDS.includes(item.kind) ? t(`kind_${item.kind}`) : "",
      tap: "cardOpen",
      with: { address: item.address },
    })),
    buttons: [{ text: t("up"), tap: "cardUp" }],
    empty: t("emptyCard"),
  };
}

function panelDevice() {
  return host.kv.get("last") ?? "panel";
}

export async function cardOpen({ address }) {
  const device = panelDevice();
  const state = walkOf(device) ?? { items: [], path: null };
  const item = state.items.find((entry) => entry.address === address) ?? (await known()).find((entry) => entry.address === address);
  if (!item) return card();
  if (item.folder) await goTo(device, item.address);
  else await openItem(device, state, item);
  return card();
}

export async function cardUp() {
  await walk({ text: "назад", request: { device: panelDevice() } });
  return card();
}

export async function cardNext() {
  await walk({ text: "дальше", request: { device: panelDevice() } });
  return card();
}

export async function cardPrev() {
  await walk({ text: "предыдущая", request: { device: panelDevice() } });
  return card();
}

// ——— Инструменты «Мозга» ———

export async function toolFind({ query, folder }) {
  const hits = await findEverywhere(String(query ?? ""), folder);
  return hits.slice(0, 10).map((hit) => ({ address: hit.address, name: hit.name, kind: hit.kind }));
}

export async function toolOpen({ address, request }) {
  if (!address) return (await known()).map((folder) => ({ address: folder.address, name: folder.name }));
  const device = panelDevice();
  const stat = await host.files.stat(address);
  if (stat.folder) {
    await goTo(device, address);
    const state = walkOf(device);
    return { address, total: state.total, items: state.items.slice(0, 50).map((item) => ({ name: item.name, kind: item.kind, address: item.address })) };
  }
  const path = address.split("/").slice(0, -1).join("/");
  const page = await listing(path);
  keep(device, { path, items: page.items, total: page.total, said: SAID, open: address, kind: stat.kind, part: 0, offset: 0 });
  // Звук по слову колонке — на колонку (её плеер, «Алиса, пауза» и «стоп» — её же); в пульте — окном.
  if (stat.kind === "audio" && request?.station) return playOnStation(address);
  if (SHOWN.includes(stat.kind)) {
    const opened = await screenTry([address]);
    if (opened) return { address, kind: stat.kind, shown: "в окне на экране компьютера", window: opened[0]?.id };
  }
  return { address, kind: stat.kind, shown: "на карточке на столе" };
}

// Звук из папки — колонке: ответ инструмента с `play` шлюз включает в её ответе.
async function playOnStation(address) {
  const element = await host.files.play(address);
  const speak = await speakable(address);
  return { play: [element], say: speak ? t("playing", { name: element.title }) : t("playingBare") };
}

// Инструмент folder_show: фото, видео и звук окнами на экране компьютера, каждое — своим окном.
export async function toolShow({ addresses, add }) {
  const list = (Array.isArray(addresses) ? addresses : [addresses]).map((one) => String(one ?? "")).filter(Boolean);
  if (list.length === 0) return { opened: [], note: "Нет адресов: найди их через folder_find или folder_open" };
  const opened = await onScreen(list.slice(0, 8), add === true);
  return { opened: opened.map((window) => ({ window: window.id, title: window.title, kind: window.kind })) };
}

// Инструмент folder_play: видео или звук домашней папки в окне — играть, пауза, продолжить, стоп (окно закрывается).
export async function toolPlay({ address, action = "play", request }) {
  const at = String(address ?? "");
  const station = request?.station === true;
  if (action === "play") {
    if (!at) return { error: "Нужен адрес files/home/… видео или звука" };
    const stat = await host.files.stat(at);
    // Звук по слову колонке — на колонке; видео и звук из пульта — окном на экране компьютера.
    if (stat.kind === "audio" && station) return playOnStation(at);
    const opened = await onScreen([at], false);
    return { playing: opened.map((window) => ({ window: window.id, title: window.title, kind: window.kind })) };
  }
  const handle = { pause: "pause", resume: "resume", stop: "close" }[action];
  if (!handle) return { error: "action — play, pause, resume или stop" };
  // Сперва окна на экране; ничего там не играет, а слово — колонке, — её плеер.
  const target = at || (handle === "close" ? "temporary" : undefined);
  const done = await toScreen(handle, target ? { window: target } : {});
  const touched = done && (done.paused ?? done.resumed ?? done.closed ?? []).length > 0;
  if (touched) return done;
  if (station) return { player: action };
  return { error: "Ни окна с видео или звуком, ни колонки рядом: останавливать нечего" };
}

export async function toolRead({ address, part }) {
  return host.files.text(address, { part: Number(part ?? 0) || 0 });
}

export async function toolWrite({ folder, name, text }) {
  const result = await writeInto(panelDevice(), String(folder), `${String(name ?? t("note"))}: ${String(text ?? "")}`);
  return result.say ?? t("saved");
}
