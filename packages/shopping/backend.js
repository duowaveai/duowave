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

// «Молоко, хлеб и яблоки» — три покупки; «milk, eggs and bread», «milk, eggs, and bread» — three too.
function split(text) {
  return clean(text)
    .split(/\s*(?:,(?:\s*[Aa]nd\s)?|\sи\s|\s[Aa]nd\s)\s*/u)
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
