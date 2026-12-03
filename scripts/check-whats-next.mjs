// The app «Что дальше» (packages/whats-next/backend.js, docs/plans/day-offers.md) run in node with a stand-in host:
// the picture, the model and the cards are canned, so the app's own rules can be checked without a gateway — once a
// day, nothing new, skips, silence, «Включить снова», a settings change, the chat keys, the phone, the late run.
// Run: node scripts/check-whats-next.mjs
import assert from "node:assert/strict";
const state = { locale: "ru", settings: {}, kv: new Map(), calls: [], logs: [], picture: null, model: null };

// The host's own way (crates/duowave-apps/src/plugins/quickjs.rs): the home's language, then English, then Russian; a
// plural form by `count`; a `{name}` only when it is among the params.
const pluralOf = (code, count) => {
  const n = Math.abs(Number(count));
  if (code !== "ru") return n === 1 ? "one" : "other";
  const [units, tens] = [n % 10, n % 100];
  if (units === 1 && tens !== 11) return "one";
  if (units >= 2 && units <= 4 && (tens < 12 || tens > 14)) return "few";
  return "many";
};
globalThis.host = {
  i18n: {
    get locale() { return state.locale; },
    t: (T, key, params = {}) => {
      for (const code of [...new Set([state.locale, "en", "ru"])]) {
        let text = T?.[code]?.[key];
        if (text === undefined) continue;
        if (text !== null && typeof text === "object") {
          text = text[pluralOf(code, params?.count)] ?? text.other ?? text.many ?? text.one ?? "";
        }
        return String(text).replace(/\{(\w+)\}/g, (whole, name) => (params && name in params ? String(params[name]) : whole));
      }
      return String(key);
    },
  },
  settings: { get: (key) => (key ? state.settings[key] : state.settings) },
  kv: {
    get: (key) => (state.kv.has(key) ? JSON.parse(state.kv.get(key)) : null),
    set: (key, value) => state.kv.set(key, JSON.stringify(value)),
  },
  bus: {
    call: async (to, handle, input) => {
      state.calls.push({ to, handle, input });
      if (to === "system/chat" && handle === "context") return state.picture;
      if (to === "system/brain" && handle === "write") return { text: "", json: state.model };
      if (to === "system/chat" && handle === "offer") {
        const line = 100 + state.calls.length;
        state.lastCard = { line, ...input };
        return { line, dropped: [] };
      }
      if (to === "system/notify") return { sent: true };
      throw new Error(`no ${to} ${handle}`);
    },
  },
};
console.log = (...args) => state.logs.push(args.join(" "));
console.warn = (...args) => state.logs.push(`WARN ${args.join(" ")}`);

const app = await import(new URL("../packages/whats-next/backend.js", import.meta.url).href);
const settings = { time: "09:00", weekdays: false, phone: false, stopAfter: 3 };
const person = (over = {}) => ({
  person: "u-owner",
  name: "Owner",
  thread: "t-main",
  lines: [{ at: 0, text: "найди квартиры у моря", thread: "t-main" }],
  projects: [{ thread: "t-move", title: "Переезд", at: 0, lines: [{ at: 0, text: "сравни три квартиры" }] }],
  works: [{ id: "w1", title: "Подборка квартир", state: "unfinished", at: 0, thread: "t-move" }],
  last: null,
  mark: "1:1",
  ...over,
});
const picture = (day, over = {}, people = [person()]) => ({ now: Date.parse(`${day}T09:00:00Z`), day, time: "09:00", weekday: "wed", quiet: false, people, ...over });
const run = async (late = 0) => {
  state.calls = [];
  state.lastCard = undefined;
  await app.offer({ schedule: { id: "offer", late } });
  return state.lastCard;
};
const offers = () => state.calls.filter((call) => call.handle === "offer");
const modelCalls = () => state.calls.filter((call) => call.to === "system/brain");

state.settings = { ...settings };
state.model = { items: [
  { title: "Сравнить квартиры", why: "вчера остановились", phrase: "Сравни три квартиры из подборки", chat: "p1" },
  { title: "Чужой ключ", phrase: "x", chat: "constructor" },
  { title: "Без фразы", chat: "main" },
  { title: "Написать риелтору", phrase: "Напиши письмо риелтору", chat: "main" },
] };

// Day 1: a card with one checked item (`ITEMS_MAX`), the note of the first card, the chats as keys for the model.
state.picture = picture("2026-12-02");
let card = await run();
assert.equal(card.thread, "t-main");
assert.deepEqual(card.items.map((item) => [item.title, item.thread]), [["Сравнить квартиры", "t-move"]]);
assert.ok(modelCalls()[0].input.system.includes("Предложи один следующий шаг на сегодня, самый нужный. Каждый шаг"));
assert.ok(!modelCalls()[0].input.system.includes("{steps}"));
assert.equal(card.text, "Доброе утро. Можно продолжить:");
assert.ok(card.note?.includes("Настроить"));
const prompt = JSON.parse(modelCalls()[0].input.prompt);
assert.deepEqual(prompt.chats, { main: "Общий чат", p1: "Переезд" });
assert.equal(prompt.tasks[0].chat, "p1");
assert.equal(modelCalls()[0].input.model, "fast");
// The same day again: nothing.
card = await run();
assert.equal(card, undefined);
assert.equal(state.calls.length, 1, "only the picture");

// Day 2: the card was left with no answer (skip 1); nothing new: no model call, no card.
const first = { line: 1, at: 0, day: "2026-12-02", items: [{ title: "Сравнить квартиры" }], ask: null, answer: null };
state.picture = picture("2026-12-03", {}, [person({ last: first })]);
card = await run();
assert.equal(card, undefined);
assert.equal(modelCalls().length, 0, "nothing new: no model call");
assert.equal(JSON.parse(state.kv.get("state.u-owner")).skipped, 1);

// Day 3: something new, the old card still unanswered (counted once, still 1), a card without the note.
state.picture = picture("2026-12-04", {}, [person({ last: first, mark: "2:1" })]);
card = await run();
assert.ok(card && !card.note);
assert.equal(JSON.parse(state.kv.get("state.u-owner")).skipped, 1);

// Days 4 and 5: two more cards with no answer. With 2 skips of 3 the card says it is the last; at 3 the silence card
// comes instead of a card.
let line = 2;
const cards = [];
for (const day of ["2026-12-05", "2026-12-06"]) {
  const last = { line: line++, at: 0, day, items: [], ask: null, answer: null };
  state.picture = picture(day, {}, [person({ last, mark: `${line}:1` })]);
  cards.push(await run());
}
assert.equal(
  cards[0].note,
  "Ответа не было уже 2 раза подряд, поэтому предлагаю в последний раз. Если ответа не будет и сейчас, предложения " +
    "прекратятся. Вернуть их можно будет кнопкой «Включить снова».",
);
assert.ok(cards[0].note.length <= 200, "the hub keeps 200 characters of a note");
card = cards[1];
assert.equal(card.ask, "resume");
assert.equal(card.text, "Больше не предлагаю дела: 3 раза подряд без ответа.");
assert.equal(JSON.parse(state.kv.get("state.u-owner")).silent, true);
// Silent: nothing, even with news.
const silence = { line: 50, at: 0, day: "2026-12-06", items: [], ask: "resume", answer: null };
state.picture = picture("2026-12-07", {}, [person({ last: silence, mark: "9:9" })]);
card = await run();
assert.equal(card, undefined);
assert.equal(modelCalls().length, 0);
// «Включить снова»: the count starts again, a card comes.
state.picture = picture("2026-12-08", {}, [person({ last: { ...silence, answer: { resume: true } }, mark: "10:9" })]);
card = await run();
assert.ok(card?.items?.length);
let kept = JSON.parse(state.kv.get("state.u-owner"));
assert.equal(kept.silent, false);
assert.equal(kept.skipped, 0);

// A card answered after it was counted as a skip: the answer wins.
state.kv.set("state.u-owner", JSON.stringify({ ...kept, lastDay: "x", skipped: 2, counted: { line: 60, answered: false } }));
state.picture = picture("2026-12-09", {}, [person({ last: { line: 60, day: "2026-12-08", items: [], answer: { declined: true } }, mark: "10:9" })]);
await run();
assert.equal(JSON.parse(state.kv.get("state.u-owner")).skipped, 0);

// New settings start the count again.
state.kv.set("state.u-owner", JSON.stringify({ ...JSON.parse(state.kv.get("state.u-owner")), lastDay: "x", skipped: 2 }));
state.settings = { ...settings, time: "10:00" };
state.picture = picture("2026-12-10", {}, [person({ last: { line: 60, day: "2026-12-08", items: [], answer: { declined: true } }, mark: "10:9" })]);
await run();
assert.equal(JSON.parse(state.kv.get("state.u-owner")).skipped, 0);

// Weekdays only: nothing on a Saturday. Late by 9 h: nothing at all.
state.settings = { ...settings, weekdays: true };
state.picture = picture("2026-12-12", { weekday: "sat" }, [person({ mark: "99:9" })]);
assert.equal(await run(), undefined);
state.settings = { ...settings };
state.picture = picture("2026-12-13", {}, [person({ mark: "99:9" })]);
assert.equal(await run(9 * 3600), undefined);
assert.equal(state.calls.length, 0, "a late run reads nothing");

// The phone: one line, only when on, not quiet, in the day; an afternoon text.
state.settings = { ...settings, phone: true };
state.picture = picture("2026-12-14", { time: "13:00" }, [person({ mark: "100:9" })]);
card = await run();
assert.equal(card.text, "Можно продолжить:");
assert.deepEqual(state.calls.filter((call) => call.to === "system/notify").map((call) => call.input.text), ["Дело на сегодня: Сравнить квартиры. Оно в чате."]);
state.picture = picture("2026-12-15", { quiet: true }, [person({ mark: "101:9" })]);
await run();
assert.equal(state.calls.filter((call) => call.to === "system/notify").length, 0, "quiet: no phone");

// «Запустить сейчас» (`schedule.hand`): a card at once, though it is the second run today, nothing is new, it is a
// weekend with «Только по будням» and the app is silent; the count starts again. A timed run the same day: nothing.
state.settings = { ...settings, weekdays: true };
state.kv.set("state.u-owner", JSON.stringify({
  ...JSON.parse(state.kv.get("state.u-owner")),
  lastDay: "2026-12-19", mark: "200:9", skipped: 2, silent: true,
  settings: JSON.stringify({ time: "09:00", weekdays: true, phone: false, stopAfter: 3 }),
}));
state.picture = picture("2026-12-19", { weekday: "sat" }, [person({ mark: "200:9" })]);
state.calls = [];
state.lastCard = undefined;
await app.offer({ schedule: { id: "offer", late: 0, hand: true } });
assert.ok(state.lastCard?.items?.length, "a card by hand");
kept = JSON.parse(state.kv.get("state.u-owner"));
assert.equal(kept.silent, false);
assert.equal(kept.skipped, 0);
assert.equal(await run(), undefined);
state.settings = { ...settings };

// English.
state.locale = "en";
state.settings = { ...settings };
state.picture = picture("2026-12-16", {}, [person({ person: "u-two", mark: "1:1" })]);
card = await run();
assert.equal(card.text, "Good morning. You could go on with:");
assert.ok(card.note.includes("Settings"));
assert.ok(modelCalls()[0].input.system.startsWith("You help a person"));
assert.ok(modelCalls()[0].input.system.includes("Suggest one next step for today, the one most needed. Each step"));
// English: the card before the silence.
state.kv.set("state.u-two", JSON.stringify({ ...JSON.parse(state.kv.get("state.u-two")), lastDay: "x", skipped: 2 }));
state.picture = picture("2026-12-17", {}, [person({ person: "u-two", mark: "2:2" })]);
card = await run();
assert.ok(card.note.startsWith("No answer 2 times in a row, so this is the last suggestion."), card.note);
assert.ok(card.note.length <= 200);

// A person with nothing at all: no model call.
state.picture = picture("2026-12-16", {}, [person({ person: "u-three", lines: [], projects: [], works: [], mark: "0:0" })]);
await run();
assert.equal(modelCalls().length, 0);

console.info(`whats-next: all checks passed (${state.logs.length} journal lines)`);
