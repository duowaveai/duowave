// Список покупок: свой, у шлюза (kv), без Яндекса. Голосом — добавить, прочитать, вычеркнуть, очистить; «Мозгу» —
// инструмент shopping_list; столу пульта — виджет со списком (panel.js, docs/plans/desk.md).

const MAX_ITEMS = 100;

// Texts for people, in the home's language (host.i18n.locale, read on every call).
const T = {
  ru: {
    add: "Добавить",
    empty: "Пусто. Скажите: «добавь молоко в список покупок».",
    full: "Список полон: {max} {items}. Вычеркните купленное.",
    items: { one: "покупка", few: "покупки", many: "покупок" },
    listEmpty: "Список покупок пуст.",
    listFirst: "В списке покупок, первые {count}: {words} и ещё {rest}.",
    listAll: "В списке покупок: {words}.",
    and: " и ",
    whatToAdd: "Что добавить в список покупок?",
    already: "Это уже в списке.",
    added: "Добавила в список: {words}.",
    rest: "{said} Остальное не поместилось: в списке {max} {items}.",
    removed: "Вычеркнула.",
    notThere: "Такого в списке нет.",
    cleared: "Очистила список покупок.",
  },
  en: {
    add: "Add",
    empty: "Empty. Say “add milk to the shopping list”.",
    full: "The list is full: {max} {items}. Cross off what you've bought.",
    items: { one: "item", other: "items" },
    listEmpty: "The shopping list is empty.",
    listFirst: "On the shopping list, the first {count}: {words} and {rest} more.",
    listAll: "On the shopping list: {words}.",
    and: " and ",
    whatToAdd: "What should I add to the shopping list?",
    already: "That's already on the list.",
    added: "Added to the list: {words}.",
    rest: "{said} The rest didn't fit: the list has {max} {items}.",
    removed: "Crossed it off.",
    notThere: "That's not on the list.",
    cleared: "Cleared the shopping list.",
  },  de: {
    add: "Hinzufügen",
    empty: "Leer. Sag: „setz Milch auf die Einkaufsliste“.",
    full: "Die Liste ist voll: {max} {items}. Streich, was du gekauft hast.",
    items: { one: "Eintrag", other: "Einträge" },
    listEmpty: "Die Einkaufsliste ist leer.",
    listFirst: "Auf der Einkaufsliste, die ersten {count}: {words} und {rest} weitere.",
    listAll: "Auf der Einkaufsliste: {words}.",
    and: " und ",
    whatToAdd: "Was soll auf die Einkaufsliste?",
    already: "Das steht schon auf der Liste.",
    added: "Auf die Liste gesetzt: {words}.",
    rest: "{said} Der Rest passte nicht: Auf der Liste stehen {max} {items}.",
    removed: "Gestrichen.",
    notThere: "Das steht nicht auf der Liste.",
    cleared: "Die Einkaufsliste ist geleert.",
  },
  es: {
    add: "Añadir",
    empty: "Vacía. Di: «añade leche a la lista de la compra».",
    full: "La lista está llena: {max} {items}. Tacha lo que ya compraste.",
    items: { one: "producto", other: "productos" },
    listEmpty: "La lista de la compra está vacía.",
    listFirst: "En la lista de la compra, los primeros {count}: {words} y {rest} más.",
    listAll: "En la lista de la compra: {words}.",
    and: " y ",
    whatToAdd: "¿Qué añado a la lista de la compra?",
    already: "Eso ya está en la lista.",
    added: "Añadido a la lista: {words}.",
    rest: "{said} Lo demás no cabe: la lista tiene {max} {items}.",
    removed: "Tachado.",
    notThere: "Eso no está en la lista.",
    cleared: "Vacié la lista de la compra.",
  },
  fr: {
    add: "Ajouter",
    empty: "Vide. Dis : « ajoute du lait à la liste de courses ».",
    full: "La liste est pleine : {max} {items}. Raye ce que tu as acheté.",
    items: { one: "article", other: "articles" },
    listEmpty: "La liste de courses est vide.",
    listFirst: "Sur la liste de courses, les {count} premiers : {words} et {rest} de plus.",
    listAll: "Sur la liste de courses : {words}.",
    and: " et ",
    whatToAdd: "Qu’est-ce que j’ajoute à la liste de courses ?",
    already: "C’est déjà sur la liste.",
    added: "Ajouté à la liste : {words}.",
    rest: "{said} Le reste n’a pas tenu : la liste a {max} {items}.",
    removed: "C’est rayé.",
    notThere: "Ce n’est pas sur la liste.",
    cleared: "J’ai vidé la liste de courses.",
  },
  pt: {
    add: "Adicionar",
    empty: "Vazia. Diga: «adiciona leite à lista de compras».",
    full: "A lista está cheia: {max} {items}. Risque o que já comprou.",
    items: { one: "item", other: "itens" },
    listEmpty: "A lista de compras está vazia.",
    listFirst: "Na lista de compras, os primeiros {count}: {words} e mais {rest}.",
    listAll: "Na lista de compras: {words}.",
    and: " e ",
    whatToAdd: "O que adiciono à lista de compras?",
    already: "Isso já está na lista.",
    added: "Adicionei à lista: {words}.",
    rest: "{said} O resto não coube: a lista tem {max} {items}.",
    removed: "Risquei.",
    notThere: "Isso não está na lista.",
    cleared: "Limpei a lista de compras.",
  },
  uk: {
    add: "Додати",
    empty: "Порожньо. Скажіть: «додай молоко до списку покупок».",
    full: "Список повний: {max} {items}. Викресліть куплене.",
    items: { one: "покупка", few: "покупки", many: "покупок" },
    listEmpty: "Список покупок порожній.",
    listFirst: "У списку покупок, перші {count}: {words} і ще {rest}.",
    listAll: "У списку покупок: {words}.",
    and: " і ",
    whatToAdd: "Що додати до списку покупок?",
    already: "Це вже є в списку.",
    added: "Додала до списку: {words}.",
    rest: "{said} Решта не вмістилася: у списку {max} {items}.",
    removed: "Викреслила.",
    notThere: "Такого в списку немає.",
    cleared: "Очистила список покупок.",
  },
  tr: {
    add: "Ekle",
    empty: "Boş. “Alışveriş listesine süt ekle” de.",
    full: "Liste dolu: {max} {items}. Aldıklarını sil.",
    items: { one: "ürün", other: "ürün" },
    listEmpty: "Alışveriş listesi boş.",
    listFirst: "Alışveriş listesinde ilk {count}: {words} ve {rest} tane daha.",
    listAll: "Alışveriş listesinde: {words}.",
    and: " ve ",
    whatToAdd: "Alışveriş listesine ne ekleyeyim?",
    already: "Bu zaten listede.",
    added: "Listeye ekledim: {words}.",
    rest: "{said} Gerisi sığmadı: listede {max} {items} var.",
    removed: "Sildim.",
    notThere: "Bu listede yok.",
    cleared: "Alışveriş listesini temizledim.",
  },
  bn: {
    add: "যোগ করুন",
    empty: "খালি। বলুন: “কেনাকাটার তালিকায় দুধ যোগ করো”।",
    full: "তালিকা ভরা: {max} {items}। কেনা জিনিস কেটে দিন।",
    items: { one: "জিনিস", other: "জিনিস" },
    listEmpty: "কেনাকাটার তালিকা খালি।",
    listFirst: "কেনাকাটার তালিকায় প্রথম {count}টি: {words}, আরও {rest}টি আছে।",
    listAll: "কেনাকাটার তালিকায়: {words}।",
    and: " আর ",
    whatToAdd: "কেনাকাটার তালিকায় কী যোগ করব?",
    already: "এটা তালিকায় আগেই আছে।",
    added: "তালিকায় যোগ করেছি: {words}।",
    rest: "{said} বাকিটা আঁটেনি: তালিকায় {max} {items} আছে।",
    removed: "কেটে দিয়েছি।",
    notThere: "এটা তালিকায় নেই।",
    cleared: "কেনাকাটার তালিকা খালি করেছি।",
  },
  hi: {
    add: "जोड़ें",
    empty: "खाली है। कहिए: “ख़रीदारी की सूची में दूध जोड़ो”।",
    full: "सूची भर गई है: {max} {items}। जो ख़रीद लिया, उसे काट दीजिए।",
    items: { one: "चीज़", other: "चीज़ें" },
    listEmpty: "ख़रीदारी की सूची खाली है।",
    listFirst: "ख़रीदारी की सूची में पहली {count}: {words} और {rest} और।",
    listAll: "ख़रीदारी की सूची में: {words}।",
    and: " और ",
    whatToAdd: "ख़रीदारी की सूची में क्या जोड़ूँ?",
    already: "यह पहले से सूची में है।",
    added: "सूची में जोड़ दिया: {words}।",
    rest: "{said} बाकी नहीं समाया: सूची में {max} {items} हैं।",
    removed: "काट दिया।",
    notThere: "यह सूची में नहीं है।",
    cleared: "ख़रीदारी की सूची साफ़ कर दी।",
  },
  id: {
    add: "Tambah",
    empty: "Kosong. Bilang: “tambahkan susu ke daftar belanja”.",
    full: "Daftarnya penuh: {max} {items}. Coret yang sudah dibeli.",
    items: { other: "barang" },
    listEmpty: "Daftar belanja kosong.",
    listFirst: "Di daftar belanja, {count} yang pertama: {words}, dan {rest} lagi.",
    listAll: "Di daftar belanja: {words}.",
    and: " dan ",
    whatToAdd: "Apa yang perlu ditambahkan ke daftar belanja?",
    already: "Itu sudah ada di daftar.",
    added: "Sudah ditambahkan: {words}.",
    rest: "{said} Sisanya tidak muat: daftar berisi {max} {items}.",
    removed: "Sudah dicoret.",
    notThere: "Itu tidak ada di daftar.",
    cleared: "Daftar belanja sudah dikosongkan.",
  },
  tl: {
    add: "Idagdag",
    empty: "Walang laman. Sabihin: “idagdag ang gatas sa listahan ng bibilhin”.",
    full: "Puno na ang listahan: {max} {items}. Ekisan ang mga nabili na.",
    items: { one: "item", other: "item" },
    listEmpty: "Walang laman ang listahan ng bibilhin.",
    listFirst: "Sa listahan ng bibilhin, ang unang {count}: {words} at {rest} pa.",
    listAll: "Sa listahan ng bibilhin: {words}.",
    and: " at ",
    whatToAdd: "Ano ang idadagdag ko sa listahan ng bibilhin?",
    already: "Nasa listahan na iyan.",
    added: "Idinagdag sa listahan: {words}.",
    rest: "{said} Hindi na kasya ang iba: may {max} {items} na sa listahan.",
    removed: "Inekisan ko na.",
    notThere: "Wala iyan sa listahan.",
    cleared: "Nilinis ko ang listahan ng bibilhin.",
  },
  ur: {
    add: "شامل کریں",
    empty: "خالی ہے۔ کہیے: “خریداری کی فہرست میں دودھ شامل کرو”۔",
    full: "فہرست بھر گئی ہے: {max} {items}۔ جو خرید لیا، اسے کاٹ دیں۔",
    items: { one: "چیز", other: "چیزیں" },
    listEmpty: "خریداری کی فہرست خالی ہے۔",
    listFirst: "خریداری کی فہرست میں پہلی {count}: {words} اور {rest} مزید۔",
    listAll: "خریداری کی فہرست میں: {words}۔",
    and: " اور ",
    whatToAdd: "خریداری کی فہرست میں کیا شامل کروں؟",
    already: "یہ پہلے سے فہرست میں ہے۔",
    added: "فہرست میں شامل کر دیا: {words}۔",
    rest: "{said} باقی نہیں سمایا: فہرست میں {max} {items} ہیں۔",
    removed: "کاٹ دیا۔",
    notThere: "یہ فہرست میں نہیں ہے۔",
    cleared: "خریداری کی فہرست صاف کر دی۔",
  },
  vi: {
    add: "Thêm",
    empty: "Trống. Hãy nói: “thêm sữa vào danh sách mua sắm”.",
    full: "Danh sách đã đầy: {max} {items}. Hãy gạch những thứ đã mua.",
    items: { other: "món" },
    listEmpty: "Danh sách mua sắm đang trống.",
    listFirst: "Trong danh sách mua sắm, {count} món đầu: {words} và {rest} món nữa.",
    listAll: "Trong danh sách mua sắm: {words}.",
    and: " và ",
    whatToAdd: "Thêm gì vào danh sách mua sắm?",
    already: "Món này đã có trong danh sách.",
    added: "Đã thêm vào danh sách: {words}.",
    rest: "{said} Phần còn lại không vừa: danh sách có {max} {items}.",
    removed: "Đã gạch.",
    notThere: "Món này không có trong danh sách.",
    cleared: "Đã xóa hết danh sách mua sắm.",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

function items() {
  return host.kv.get("items") ?? [];
}

function save(list) {
  host.kv.set("items", list.slice(0, MAX_ITEMS));
}

// Покупка — не длиннее 60 символов. Режется по символам, а не по половинкам UTF-16: эмодзи на границе не оставляет
// одинокую половинку, а с ней kv.set отказывает («значение не JSON»).
function clean(text) {
  const one = String(text ?? "").trim().replace(/\s+/g, " ");
  return one.length <= 60 ? one : Array.from(one.slice(0, 120)).slice(0, 60).join("").trim();
}

const same = (a, b) => a.toLowerCase().replace(/ё/g, "е") === b.toLowerCase().replace(/ё/g, "е");

// The word «and» between items in each language; Russian and English are always heard, the rest by the home's language.
const AND = {
  de: "und", es: "y|e", fr: "et", pt: "e", uk: "і|й|та", tr: "ve", bn: "আর|ও|এবং", hi: "और", id: "dan", tl: "at",
  ur: "اور", vi: "và",
};

// «Молоко, хлеб и яблоки» — три покупки; «milk, eggs and bread», «milk, eggs, and bread» — three too; «Milch, Brot und
// Eier» in a German home too. The Urdu comma «،» and the Chinese-style «、» split as a comma.
function split(text) {
  const more = AND[host.i18n.locale];
  const and = more ? `и|[Aa]nd|${more}` : "и|[Aa]nd";
  const between = new RegExp(`\\s*(?:[,،、](?:\\s*(?:${and})\\s)?|\\s(?:${and})\\s)\\s*`, "u");
  return clean(text)
    .split(between)
    .map(clean)
    .filter(Boolean);
}

// Что добавилось; full — не всё поместилось: в списке уже MAX_ITEMS покупок.
function add(texts) {
  const list = items();
  const added = [];
  let full = false;
  for (const text of texts) {
    if (list.some((entry) => same(entry.text, text))) continue;
    if (list.length >= MAX_ITEMS) {
      full = true;
      break;
    }
    const entry = { id: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`, text, at: Date.now() };
    list.push(entry);
    added.push(entry);
  }
  if (added.length) save(list);
  return { added, full };
}

const full = () => t("full", { max: MAX_ITEMS, items: t("items", { count: MAX_ITEMS }) });

function remove(texts) {
  const list = items();
  const left = list.filter((entry) => !texts.some((text) => same(entry.text, text) || entry.id === text));
  save(left);
  return list.length - left.length;
}

// Речь — до 1000 знаков: длинный список — первые 20 покупок (не больше 700 знаков) и сколько ещё.
const SAID = 20;
const SAID_CHARS = 700;

function say(list) {
  if (list.length === 0) return t("listEmpty");
  const words = [];
  let length = 0;
  for (const entry of list) {
    if (words.length >= SAID || length + entry.text.length > SAID_CHARS) break;
    words.push(entry.text);
    length += entry.text.length + 2;
  }
  const rest = list.length - words.length;
  if (rest > 0) return t("listFirst", { count: words.length, words: words.join(", "), rest });
  return t("listAll", { words: words.length > 1 ? `${words.slice(0, -1).join(", ")}${t("and")}${words[words.length - 1]}` : words[0] });
}

export function addSay({ item }) {
  const texts = split(item);
  if (texts.length === 0) return t("whatToAdd");
  const { added, full: isFull } = add(texts);
  if (added.length === 0) return isFull ? full() : t("already");
  const said = t("added", { words: added.map((entry) => entry.text).join(", ") });
  return isFull ? t("rest", { said, max: MAX_ITEMS, items: t("items", { count: MAX_ITEMS }) }) : said;
}

export function listSay() {
  return say(items());
}

export function removeSay({ item }) {
  const removed = remove(split(item));
  return removed ? t("removed") : t("notThere");
}

export function clearSay() {
  save([]);
  return t("cleared");
}

export function shoppingTool({ action, items: texts }) {
  const list = Array.isArray(texts) ? texts.map(clean).filter(Boolean) : [];
  if (action === "add") {
    const { added, full: isFull } = add(list);
    const answer = { added: added.map((entry) => entry.text), list: items().map((entry) => entry.text) };
    return isFull ? { ...answer, full: true, note: full() } : answer;
  }
  if (action === "remove") return { removed: remove(list), list: items().map((entry) => entry.text) };
  return { list: items().map((entry) => entry.text) };
}

// Виджет на столе пульта.
export function panelList() {
  return { items: items() };
}

export function panelAdd({ text }) {
  const { full: isFull } = add(split(text));
  return isFull ? { items: items(), error: full() } : { items: items() };
}

export function panelRemove({ id }) {
  remove([String(id ?? "")]);
  return { items: items() };
}

export function panelClear() {
  save([]);
  return { items: [] };
}

// Карточка на столе пульта (docs/plugins/cards.md): строка — вычеркнуть, поле — добавить. Рисует пульт.
function card(note) {
  const list = items();
  return {
    rows: list.map((entry) => ({ text: entry.text, mark: "on", tap: "removeCard", with: { id: entry.id } })),
    input: { placeholder: t("add"), submit: "addCard" },
    cap: note ?? (list.length === 0 ? t("empty") : undefined),
    look: { scene: "bubbles", colors: ["#0b7a72", "#18b07a", "#7ad77f"] },
    say: list.length === 0 ? t("listEmpty") : t("listAll", { words: list.map((entry) => entry.text).join(", ") }),
  };
}

export function listCard() {
  return card();
}

export function addCard({ text }) {
  const { full: isFull } = add(split(text));
  return card(isFull ? full() : undefined);
}

export function removeCard({ id }) {
  remove([String(id ?? "")]);
  return card();
}
