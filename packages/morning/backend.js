// Утреннее шоу (этап 10 плана): собирает погоду и новости из других приложений (их инструменты — письма шины) и
// музыку — свою из папки (system/content) или радио плагина «Радио» (его инструмент radio_play отдаёт, что играть).
// Части идут одновременно: голосовой вызов ограничен 2 с, и не ответившая часть просто пропускается.

// Адреса встроенных приложений: id у пакетов случайные (docs/plans/random-package-ids.md), имя — в их title.
const WEATHER = "app/p-ad07a08e06e1"; // «Погода»
const NEWS = "app/p-d530e4cef817"; // «Новости»
const RADIO = "app/p-a2fd1d7eb8a4"; // «Радио»

const T = {
  ru: {
    night: "Доброй ночи",
    morning: "Доброе утро",
    afternoon: "Добрый день",
    evening: "Добрый вечер",
    weather: "Погода. {text}",
    news: "Новости. {text}",
    music: "А теперь — музыка.",
    station: "А теперь — {title}.",
    goodDay: "Хорошего дня!",
  },
  en: {
    night: "Good night",
    morning: "Good morning",
    afternoon: "Good afternoon",
    evening: "Good evening",
    weather: "The weather. {text}",
    news: "The news. {text}",
    music: "And now, some music.",
    station: "And now, {title}.",
    goodDay: "Have a nice day!",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// Ответ «Погоды» и «Новостей» — ошибка, а не текст для шоу: их отказы по-русски и по-английски.
const WEATHER_FAILED = /^error|не задано|не получить|^no place is set|^couldn['’]t find|^i don['’]t know which city/i;
const NEWS_FAILED = /^error|не получить|^i can['’]t get the news/i;

function greeting(timezone) {
  let hour = new Date().getUTCHours() + 3;
  try {
    hour = Number(new Intl.DateTimeFormat("ru-RU", { hour: "numeric", hour12: false, timeZone: timezone || "Europe/Moscow" }).format(new Date()));
  } catch {
    // без часового пояса — по Москве
  }
  if (hour < 5) return t("night");
  if (hour < 12) return t("morning");
  if (hour < 18) return t("afternoon");
  return t("evening");
}

// Ответ инструмента без хвоста для модели: первые фразы.
function short(text, sentences) {
  return String(text ?? "").split(/(?<=[.!?])\s+/).slice(0, sentences).join(" ").trim();
}

export async function show({ request }) {
  const wantNews = host.settings.get("news") !== false;
  const music = host.settings.get("music") ?? "своя музыка";
  const [weather, news, tracks] = await Promise.all([
    host.bus.call(WEATHER, "weather_now", { timezone: request?.timezone }).catch(() => null),
    wantNews ? host.bus.call(NEWS, "news_headlines", { limit: 2 }).catch(() => null) : null,
    music === "своя музыка" ? host.bus.call("system/content", "music", { query: "", limit: 30 }).catch(() => []) : [],
  ]);
  const parts = [`${greeting(request?.timezone)}!`];
  if (weather && !WEATHER_FAILED.test(weather)) parts.push(t("weather", { text: short(weather, 2) }));
  if (news && !NEWS_FAILED.test(news)) parts.push(t("news", { text: short(news, 2) }));
  if (tracks.length > 0) {
    parts.push(t("music"));
    return { say: parts.join(" "), play: tracks };
  }
  // Без своей музыки — радио: radio_play отвечает {say, play}, и шоу включает его станции.
  const radio = await host.bus.call(RADIO, "radio_play", { station: "хиты" }).catch(() => null);
  if (Array.isArray(radio?.play) && radio.play.length > 0) {
    parts.push(t("station", { title: radio.play[0].title }));
    return { say: parts.join(" "), play: radio.play };
  }
  parts.push(t("goodDay"));
  return parts.join(" ");
}
