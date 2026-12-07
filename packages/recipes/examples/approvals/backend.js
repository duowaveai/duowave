// Needs your OK: an example of the recipe «Рабочая панель» (docs «recipes/work-panel»), the list of what waits for
// a decision. Each request is a row: who asks (a round initial), what, since when, and two actions at the end, the
// main one «Одобрить» and the dangerous one «Отклонить». A decided request stays in the list with its decision in
// words and «Вернуть»: a wrong tap is easy to take back, so no tap asks «Вы уверены?».
//
// The card function only reads. A tap writes host.kv and returns the new card. The requests are made up. A real
// panel reads them from the business's own system and sends each decision back there.

// The made-up requests in the home's language, with the hours each has waited.
const REQUESTS = {
  ru: [
    { id: "refund", who: "Кассир", text: "Вернуть гостю деньги за заказ 418", hours: 26 },
    { id: "beans", who: "Бариста", text: "Заказать 10 кг зёрен у обжарщика", hours: 5 },
    { id: "menu", who: "Повар", text: "Убрать сырники из меню до вторника", hours: 3 },
    { id: "access", who: "Администратор", text: "Дать новой смене доступ к кассе", hours: 1 },
  ],
  en: [
    { id: "refund", who: "Cashier", text: "Refund a guest for order 418", hours: 26 },
    { id: "beans", who: "Barista", text: "Order 10 kg of beans from the roaster", hours: 5 },
    { id: "menu", who: "Cook", text: "Take the pancakes off the menu until Tuesday", hours: 3 },
    { id: "access", who: "Manager", text: "Give the new shift access to the till", hours: 1 },
  ],
};

const T = {
  ru: {
    approve: "Одобрить",
    decline: "Отклонить",
    approved: "Одобрено",
    declined: "Отклонено",
    back: "Вернуть",
    waiting: {
      one: "{count} просьба ждёт решения",
      few: "{count} просьбы ждут решения",
      many: "{count} просьб ждут решения",
    },
    allDone: "Всё решено",
    none: "Новых просьб нет. Они появятся здесь, когда команда о чём-то попросит.",
    sayOne: "Ждёт вашего «да» одна просьба: {first}.",
    sayMany: {
      one: "Ждёт вашего «да» {count} просьба. Первая в очереди: {first}.",
      few: "Ждут вашего «да» {count} просьбы. Первая в очереди: {first}.",
      many: "Ждут вашего «да» {count} просьб. Первая в очереди: {first}.",
    },
    sayDone: "Все просьбы решены.",
  },
  en: {
    approve: "Approve",
    decline: "Decline",
    approved: "Approved",
    declined: "Declined",
    back: "Undo",
    waiting: { one: "{count} request waits for a decision", other: "{count} requests wait for a decision" },
    allDone: "All decided",
    none: "No new requests. They show up here when the team asks for something.",
    sayOne: "One request needs your OK: {first}.",
    sayMany: {
      one: "{count} request needs your OK. The first in line: {first}.",
      other: "{count} requests need your OK. The first in line: {first}.",
    },
    sayDone: "All requests are decided.",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// An ISO time: the panel shows it as «14:05» today, or as a date.
const since = (hours) => new Date(Date.now() - hours * 3600 * 1000).toISOString();
// «Вернуть гостю…» inside a sentence: «…первая в очереди: вернуть гостю…».
const inSentence = (text) => text.charAt(0).toLowerCase() + text.slice(1);
const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);

function card() {
  const requests = host.i18n.pick(REQUESTS);
  if (requests.length === 0) return { empty: t("none") };
  const decided = host.kv.get("decided") ?? {};
  // The oldest request first: it has waited longest.
  const waiting = requests.filter((request) => !has(decided, request.id)).sort((a, b) => b.hours - a.hours);
  const done = requests.filter((request) => has(decided, request.id));
  const rows = [
    ...waiting.map((request) => ({
      who: request.who,
      text: request.text,
      time: since(request.hours),
      actions: [
        { text: t("approve"), tap: "decide", with: { id: request.id, yes: true }, tone: "main" },
        { text: t("decline"), tap: "decide", with: { id: request.id, yes: false }, tone: "danger" },
      ],
    })),
    // The decision in words and a mark beside it: the colour is never the only sign.
    ...done.map((request) => ({
      who: request.who,
      text: request.text,
      value: decided[request.id] ? t("approved") : t("declined"),
      mark: decided[request.id] ? "done" : "off",
      actions: [{ text: t("back"), tap: "undo", with: { id: request.id } }],
    })),
  ];
  const first = waiting[0] && inSentence(waiting[0].text);
  return {
    cap: waiting.length > 0 ? t("waiting", { count: waiting.length }) : t("allDone"),
    rows,
    say:
      waiting.length === 0
        ? t("sayDone")
        : waiting.length === 1
          ? t("sayOne", { first })
          : t("sayMany", { count: waiting.length, first }),
  };
}

export function waitingCard() {
  return card();
}

// «Одобрить» and «Отклонить»: `with` brings the request's id and the answer. An id the list does not know changes
// nothing.
export function decide({ id, yes }) {
  if (host.i18n.pick(REQUESTS).some((request) => request.id === id)) {
    const decided = host.kv.get("decided") ?? {};
    decided[id] = yes === true;
    host.kv.set("decided", decided);
  }
  return card();
}

// «Вернуть»: the request waits again.
export function undo({ id }) {
  const decided = host.kv.get("decided") ?? {};
  if (has(decided, id)) {
    delete decided[id];
    host.kv.set("decided", decided);
  }
  return card();
}
