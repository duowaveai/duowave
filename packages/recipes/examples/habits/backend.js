// Habits: an example of the recipe «Трекер» (docs «recipes/tracker»). Three cards, one question each: how today goes
// (each habit with its progress and buttons, and the count of habits done on top), how this week's water compares
// with the week before (bars, the week before as ghost bars), and which reminders are on (rows with switches).
//
// The card functions only read. «+1», «−1», «Отметить» and the switches are taps: each writes host.kv and returns
// the new card. The past days are made up, and so is a day with nothing written yet, so the example shows something
// at once. A real tracker starts each day from zero and keeps its days in kv. A real reminder also needs a schedule
// that reminds. This example keeps only the switches.

// `check`: one mark a day instead of a count.
const HABITS = [
  { id: "water", goal: 8, step: 1 },
  { id: "reading", goal: 30, step: 10, unit: "minutes" },
  { id: "stretch", goal: 1, step: 1, check: true },
];
// A made-up day with nothing written yet.
const START = { water: 5, reading: 30, stretch: 1 };
// Glasses of water on the 13 days before today, the oldest first.
const WATER = [6, 7, 5, 8, 6, 4, 7, 7, 8, 6, 8, 5, 7];
const REMINDERS = [
  { id: "water", text: "remindWater", when: "whenWater", on: true },
  { id: "reading", text: "remindReading", when: "whenReading", on: true },
  { id: "stretch", text: "remindStretch", when: "whenStretch", on: false },
];

const T = {
  ru: {
    water: "Вода",
    reading: "Чтение",
    stretch: "Растяжка",
    waterOf: {
      one: "{done} из {count} стакана",
      few: "{done} из {count} стаканов",
      many: "{done} из {count} стаканов",
    },
    readingOf: {
      one: "{done} из {count} минуты",
      few: "{done} из {count} минут",
      many: "{done} из {count} минут",
    },
    stretchOf: "Утром, 10 минут",
    minutes: "{n} мин",
    done: "Сделано",
    mark: "Отметить",
    unmark: "Снять отметку",
    ofAll: "{done} из {all}",
    todayCap: "привычки на сегодня",
    todaySay: {
      one: "Сегодня сделано {done} из {count} привычки.",
      few: "Сегодня сделано {done} из {count} привычек.",
      many: "Сегодня сделано {done} из {count} привычек.",
    },
    waterSay: {
      one: "Воды выпито {done} из {count} стакана.",
      few: "Воды выпито {done} из {count} стаканов.",
      many: "Воды выпито {done} из {count} стаканов.",
    },
    glasses: "Стаканы воды",
    weekSay: {
      one: "За неделю выпит {count} стакан воды, неделей раньше {before}.",
      few: "За неделю выпито {count} стакана воды, неделей раньше {before}.",
      many: "За неделю выпито {count} стаканов воды, неделей раньше {before}.",
    },
    remindWater: "Пить воду",
    whenWater: "каждые 2 часа",
    remindReading: "Почитать",
    whenReading: "в 21:00",
    remindStretch: "Растяжка",
    whenStretch: "в 8:00",
    remindersCap: "Включено {on} из {all}",
    remindersSay: "Напоминаний включено: {on} из {all}.",
  },
  en: {
    water: "Water",
    reading: "Reading",
    stretch: "Stretching",
    waterOf: { one: "{done} of {count} glass", other: "{done} of {count} glasses" },
    readingOf: { one: "{done} of {count} minute", other: "{done} of {count} minutes" },
    stretchOf: "In the morning, 10 minutes",
    minutes: "{n} min",
    done: "Done",
    mark: "Mark done",
    unmark: "Unmark",
    ofAll: "{done} of {all}",
    todayCap: "habits for today",
    todaySay: { one: "{done} of {count} habit done today.", other: "{done} of {count} habits done today." },
    waterSay: { one: "{done} of {count} glass of water so far.", other: "{done} of {count} glasses of water so far." },
    glasses: "Glasses of water",
    weekSay: {
      one: "{count} glass of water this week, {before} the week before.",
      other: "{count} glasses of water this week, {before} the week before.",
    },
    remindWater: "Drink water",
    whenWater: "every 2 hours",
    remindReading: "Read",
    whenReading: "at 9 pm",
    remindStretch: "Stretch",
    whenStretch: "at 8 am",
    remindersCap: "{on} of {all} on",
    remindersSay: "{on} of {all} reminders are on.",
  },
};
const DAY_NAMES = {
  ru: ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Сб"],
  en: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
};
const t = (key, params) => host.i18n.t(T, key, params);

const sum = (numbers) => numbers.reduce((total, value) => total + value, 0);
const pad = (number) => String(number).padStart(2, "0");
// Today in the gateway's own time, «2026-12-07».
function dateKey() {
  const now = new Date();
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}
// The names of the last `count` days, today last.
function lastDays(count) {
  const names = host.i18n.pick(DAY_NAMES);
  const today = new Date().getDay();
  return Array.from({ length: count }, (_, index) => names[(today - (count - 1 - index) + 7 * count) % 7]);
}
// Today's counts: what the taps wrote today, else the made-up start.
function counts() {
  const saved = host.kv.get("today");
  return saved && saved.date === dateKey() ? saved.counts : { ...START };
}

// One habit as a thing of `items`: the progress under the title, and up to two buttons.
function item(habit, count) {
  const finished = count >= habit.goal;
  const thing = {
    title: t(habit.id),
    sub: habit.check ? t(`${habit.id}Of`) : t(`${habit.id}Of`, { done: count, count: habit.goal }),
    progress: Math.round(Math.min(1, count / habit.goal) * 100) / 100,
  };
  if (finished) thing.value = t("done");
  if (habit.check) {
    const step = finished ? -1 : 1;
    thing.button = { text: t(finished ? "unmark" : "mark"), tap: "add", with: { id: habit.id, step } };
    return thing;
  }
  const said = (step) => (habit.unit ? t(habit.unit, { n: step }) : step);
  const plus = { text: said(`+${habit.step}`), tap: "add", with: { id: habit.id, step: habit.step } };
  const minus = { text: said(`−${habit.step}`), tap: "add", with: { id: habit.id, step: -habit.step } };
  // «−1» only when there is something to take back.
  thing.buttons = count > 0 ? [plus, minus] : [plus];
  return thing;
}

export function todayCard() {
  const today = counts();
  const done = HABITS.filter((habit) => (today[habit.id] ?? 0) >= habit.goal).length;
  const water = HABITS.find((habit) => habit.id === "water");
  return {
    big: t("ofAll", { done, all: HABITS.length }),
    cap: t("todayCap"),
    items: HABITS.map((habit) => item(habit, today[habit.id] ?? 0)),
    say: [
      t("todaySay", { done, count: HABITS.length }),
      t("waterSay", { done: today.water ?? 0, count: water.goal }),
    ].join(" "),
  };
}

// The buttons of a habit: `with` brings its id and the step. A step the habit does not have changes nothing.
export function add({ id, step }) {
  const habit = HABITS.find((known) => known.id === id);
  if (habit && (step === habit.step || step === -habit.step)) {
    const today = counts();
    const most = habit.check ? 1 : habit.goal * 3;
    today[id] = Math.max(0, Math.min(most, (today[id] ?? 0) + step));
    host.kv.set("today", { date: dateKey(), counts: today });
  }
  return todayCard();
}

// This week's water beside the week before. One series: no legend of colours to learn, the week before is a ghost.
export function weekCard() {
  const points = [...WATER.slice(-6), counts().water ?? 0];
  const previous = WATER.slice(-13, -6);
  return {
    series: { kind: "bars", labels: lastDays(7), lines: [{ name: t("glasses"), points, previous }] },
    say: t("weekSay", { count: sum(points), before: sum(previous) }),
  };
}

export function remindersCard() {
  const states = host.kv.get("reminders") ?? {};
  const rows = REMINDERS.map((reminder) => ({
    text: t(reminder.text),
    value: t(reminder.when),
    toggle: { on: states[reminder.id] ?? reminder.on, tap: "turn", with: { id: reminder.id } },
  }));
  const on = rows.filter((row) => row.toggle.on).length;
  return {
    cap: t("remindersCap", { on, all: rows.length }),
    rows,
    say: t("remindersSay", { on, all: rows.length }),
  };
}

// A switch: the panel sends its new state as `on`, beside the switch's `with`.
export function turn({ id, on }) {
  if (REMINDERS.some((reminder) => reminder.id === id) && typeof on === "boolean") {
    const states = host.kv.get("reminders") ?? {};
    states[id] = on;
    host.kv.set("reminders", states);
  }
  return remindersCard();
}
