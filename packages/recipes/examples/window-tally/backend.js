// Home chores: an example of an app's HTML window (docs «cards», «Карточка или окошко»). The page is window.html:
// its own markup and styles, the panel's theme colours, no network. Everything it shows comes from these three
// functions, listed in contributes.panel.calls; the page calls them with duowave.call(name, args).
//
// Each function returns the whole list, so the page draws what it gets and keeps nothing of its own.

const MOST = 50;
const TEXT_MOST = 80;

// The list as kept: [{ id, text, done }], the newest first. A new home starts with two made-up chores.
function chores() {
  return host.kv.get("chores") ?? [
    { id: "a1", text: host.i18n.locale.startsWith("ru") ? "Полить цветы" : "Water the plants", done: false },
    { id: "a2", text: host.i18n.locale.startsWith("ru") ? "Вынести мусор" : "Take out the rubbish", done: true },
  ];
}

function keep(list) {
  host.kv.set("chores", list);
  return { chores: list };
}

export function list() {
  return { chores: chores() };
}

export function add({ text }) {
  const plain = String(text ?? "").trim().slice(0, TEXT_MOST);
  if (!plain) return list();
  const id = Date.now().toString(36) + Math.floor(Math.random() * 1e6).toString(36);
  return keep([{ id, text: plain, done: false }, ...chores()].slice(0, MOST));
}

// Marks a chore done or not done again; `remove` takes it off the list.
export function done({ id, on = true, remove = false }) {
  const all = chores();
  return keep(remove ? all.filter((chore) => chore.id !== id) : all.map((chore) => (chore.id === id ? { ...chore, done: !!on } : chore)));
}
