// Revenue: an example of the recipe «Рабочая панель» (docs «recipes/work-panel»). Three cards, one question each:
// how much today (a number, its change against a named base, a small line), how sales move (bars by day and by
// week beside the period before, in two tabs), and what the week is made of (the sales channels in a ring).
//
// The data is made up, so the example runs anywhere. A real panel takes it from the business's own system: a `net:`
// right, a key in `settings`, a schedule that keeps the latest numbers in host.kv, and cards that only read kv.
//
// Texts for people are a dictionary by language: host.i18n.t takes a text with its plural forms, host.i18n.pick a
// whole value. QuickJS has no Intl, so numbers are grouped by hand. The voice (`say`) gets plain digits and words.

// Revenue of the last 14 days in roubles, the oldest first. The last one is today.
const DAYS = [14100, 14600, 15800, 16200, 15900, 16400, 17380, 15200, 13800, 16900, 17400, 16100, 17200, 18420];
// Revenue of the six weeks before those 14 days, the oldest first.
const OLDER_WEEKS = [95200, 97400, 99900, 100600, 101800, 98500];
// The last 7 days by sales channel, in roubles.
const CHANNELS = { site: 62110, market: 35660, wholesale: 17250 };

const T = {
  ru: {
    group: " ",
    percent: "{n} %",
    todayCap: "к тому же дню прошлой недели",
    channelsCap: "за последние 7 дней",
    revenue: "Выручка",
    week: "Неделя",
    month: "Месяц",
    weeksAgo: { one: "{count} неделю назад", few: "{count} недели назад", many: "{count} недель назад" },
    lastWeek: "Прошлая",
    thisWeek: "Эта",
    roubles: { one: "{count} рубль", few: "{count} рубля", many: "{count} рублей" },
    percents: { one: "{count} процент", few: "{count} процента", many: "{count} процентов" },
    todayMore: "Выручка сегодня {sum}, на {change} больше, чем в тот же день прошлой недели.",
    todayLess: "Выручка сегодня {sum}, на {change} меньше, чем в тот же день прошлой недели.",
    todaySame: "Выручка сегодня {sum}, как в тот же день прошлой недели.",
    weekMore: "За неделю выручка {sum}, на {change} больше, чем неделей раньше.",
    weekLess: "За неделю выручка {sum}, на {change} меньше, чем неделей раньше.",
    weekSame: "За неделю выручка {sum}, как неделей раньше.",
    channelsSay: "Выручка за неделю по каналам: {list}.",
  },
  en: {
    group: ",",
    percent: "{n}%",
    todayCap: "against the same day last week",
    channelsCap: "the last 7 days",
    revenue: "Revenue",
    week: "Week",
    month: "Month",
    weeksAgo: { one: "{count} week ago", other: "{count} weeks ago" },
    lastWeek: "Last week",
    thisWeek: "This week",
    roubles: { one: "{count} rouble", other: "{count} roubles" },
    percents: { one: "{count} percent", other: "{count} percent" },
    todayMore: "Revenue today is {sum}, {change} more than the same day last week.",
    todayLess: "Revenue today is {sum}, {change} less than the same day last week.",
    todaySame: "Revenue today is {sum}, the same as on the same day last week.",
    weekMore: "Revenue this week is {sum}, {change} more than the week before.",
    weekLess: "Revenue this week is {sum}, {change} less than the week before.",
    weekSame: "Revenue this week is {sum}, the same as the week before.",
    channelsSay: "This week's revenue by channel: {list}.",
  },
};
const DAY_NAMES = {
  ru: ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Сб"],
  en: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
};
const CHANNEL_NAMES = {
  ru: { site: "Сайт", market: "Маркетплейсы", wholesale: "Опт" },
  en: { site: "Website", market: "Marketplaces", wholesale: "Wholesale" },
};
const t = (key, params) => host.i18n.t(T, key, params);

const sum = (numbers) => numbers.reduce((total, value) => total + value, 0);
// «18 420» in Russian, «18,420» in English.
const grouped = (value) => String(Math.round(value)).replace(/\B(?=(\d{3})+(?!\d))/g, t("group"));
const change = (now, before) => Math.round(((now - before) / before) * 100);
const signed = (percent) => `${percent > 0 ? "+" : percent < 0 ? "−" : ""}${t("percent", { n: Math.abs(percent) })}`;
// A tone is a meaning, never a colour: more revenue is good. The panel takes the colours from the theme.
const tone = (percent) => (percent > 0 ? "up" : percent < 0 ? "down" : "flat");
// A sentence for the voice: the amount and the change in words, never «+6 %».
function compared(what, amount, percent) {
  const way = percent > 0 ? "More" : percent < 0 ? "Less" : "Same";
  return t(what + way, { sum: t("roubles", { count: amount }), change: t("percents", { count: Math.abs(percent) }) });
}
// The names of the last `count` days, today last.
function lastDays(count) {
  const names = host.i18n.pick(DAY_NAMES);
  const today = new Date().getDay();
  return Array.from({ length: count }, (_, index) => names[(today - (count - 1 - index) + 7 * count) % 7]);
}

// How much today: the number, its change with the base in the caption, and the last eight days as a small line in
// the theme's colour (no tone: the colour of the line means nothing here).
export function todayCard() {
  const today = DAYS[DAYS.length - 1];
  const percent = change(today, DAYS[DAYS.length - 8]);
  return {
    big: `${grouped(today)} ₽`,
    delta: { text: signed(percent), tone: tone(percent) },
    cap: t("todayCap"),
    line: { points: DAYS.slice(-8) },
    say: compared("today", today, percent),
  };
}

// How sales move: one series, the period before as ghost bars, two tabs. The kind is one for both tabs.
export function salesCard() {
  const thisWeek = DAYS.slice(-7);
  const weekBefore = DAYS.slice(-14, -7);
  const weeks = [...OLDER_WEEKS, sum(weekBefore), sum(thisWeek)];
  return {
    series: {
      kind: "bars",
      unit: "₽",
      tabs: [
        {
          name: t("week"),
          labels: lastDays(7),
          lines: [{ name: t("revenue"), points: thisWeek, previous: weekBefore }],
        },
        {
          name: t("month"),
          labels: [t("weeksAgo", { count: 3 }), t("weeksAgo", { count: 2 }), t("lastWeek"), t("thisWeek")],
          lines: [{ name: t("revenue"), points: weeks.slice(-4), previous: weeks.slice(-8, -4) }],
        },
      ],
    },
    say: compared("week", sum(thisWeek), change(sum(thisWeek), sum(weekBefore))),
  };
}

// What the week is made of: up to six parts, the biggest first. Channels are kinds, not meanings: no tones, the
// colours come from the theme's palette in order.
export function channelsCard() {
  const names = host.i18n.pick(CHANNEL_NAMES);
  const total = sum(Object.values(CHANNELS));
  const share = (value) => Math.round((value / total) * 100);
  const parts = Object.entries(CHANNELS)
    .map(([id, value]) => ({ label: names[id], value }))
    .sort((a, b) => b.value - a.value);
  const list = parts.map((part) => `${part.label.toLowerCase()} ${t("percents", { count: share(part.value) })}`);
  return {
    donut: { parts, value: t("percent", { n: share(parts[0].value) }), text: parts[0].label },
    cap: t("channelsCap"),
    say: t("channelsSay", { list: list.join(", ") }),
  };
}
