// Team: an example of a feed (docs «recipes/work-panel», and «recipes/home» for the home's news): who did what and
// when, the newest on top. Each entry is a round initial of `who`, the name, the time, a short text and a small
// count beside it (here, the replies). A feed is for reading and has no buttons. An entry gets a `tap` only when it
// opens something.
//
// The entries are made up. A real feed takes them from the team's own system or from what the home's apps tell on
// the bus, keeps the latest twenty in host.kv, and the card only reads kv.

// The made-up entries in the home's language, with how many minutes ago each was written and the replies to it.
const ENTRIES = {
  ru: [
    { who: "Бариста", text: "Смена закрыта. Касса сошлась до рубля.", minutes: 25, replies: 3 },
    { who: "Агент", text: "Отчёт за неделю готов. Выручка выросла на 4 %, больше всего через сайт.", minutes: 90 },
    { who: "Повар", text: "Блюдо дня: тыквенный суп. Себестоимость 84 ₽ за порцию.", minutes: 240, replies: 5 },
    {
      who: "Администратор",
      text: "Смены на следующую неделю готовы. Свободны две: суббота и воскресенье.",
      minutes: 1500,
      replies: 1,
    },
  ],
  en: [
    { who: "Barista", text: "The shift is closed. The till matches to the last rouble.", minutes: 25, replies: 3 },
    {
      who: "Agent",
      text: "The weekly report is ready. Revenue grew by 4%, most of it through the website.",
      minutes: 90,
    },
    { who: "Cook", text: "Dish of the day: pumpkin soup. It costs 84 ₽ a portion to make.", minutes: 240, replies: 5 },
    {
      who: "Manager",
      text: "Next week's shifts are ready. Two are still free: Saturday and Sunday.",
      minutes: 1500,
      replies: 1,
    },
  ],
};

const T = {
  ru: {
    quiet: "Пока тихо. Здесь появится то, что делает команда.",
    say: "Последнее в ленте. {who}: {text}",
  },
  en: {
    quiet: "All quiet so far. What the team does shows up here.",
    say: "The latest in the feed. {who}: {text}",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

export function feedCard() {
  // The newest first, twenty at most: the feed holds no more.
  const entries = [...host.i18n.pick(ENTRIES)].sort((a, b) => a.minutes - b.minutes).slice(0, 20);
  if (entries.length === 0) return { empty: t("quiet") };
  return {
    feed: entries.map((entry) => ({
      who: entry.who,
      text: entry.text,
      // An ISO time: the panel shows it as «14:05» today, or as a date.
      time: new Date(Date.now() - entry.minutes * 60 * 1000).toISOString(),
      count: entry.replies,
    })),
    say: t("say", { who: entries[0].who, text: entries[0].text }),
  };
}
