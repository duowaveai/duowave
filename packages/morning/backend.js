// Утреннее шоу (этап 10 плана): собирает погоду и новости из других приложений (их инструменты — письма шины) и
// музыку — свою из папки (system/content) или радио плагина «Радио» (его инструмент radio_play отдаёт, что играть).
// Части идут одновременно: голосовой вызов ограничен 2 с, и не ответившая часть просто пропускается.

// Адреса встроенных приложений: id у пакетов случайные (docs/plans/random-package-ids.md), имя — в их title.
const WEATHER = "app/p-ad07a08e06e1"; // «Погода»
const NEWS = "app/p-d530e4cef817"; // «Новости»
const RADIO = "app/p-a2fd1d7eb8a4"; // «Радио»

const T = {
  ru: {
    night: "Доброй ночи", morning: "Доброе утро", afternoon: "Добрый день", evening: "Добрый вечер",
    weather: "Погода. {text}", news: "Новости. {text}", music: "А теперь — музыка.", station: "А теперь — {title}.",
    goodDay: "Хорошего дня!", hits: "хиты",
  },
  en: {
    night: "Good night", morning: "Good morning", afternoon: "Good afternoon", evening: "Good evening",
    weather: "The weather. {text}", news: "The news. {text}", music: "And now, some music.", station: "And now, {title}.",
    goodDay: "Have a nice day!", hits: "hits",
  },
  de: {
    night: "Gute Nacht", morning: "Guten Morgen", afternoon: "Guten Tag", evening: "Guten Abend",
    weather: "Das Wetter. {text}", news: "Die Nachrichten. {text}", music: "Und jetzt etwas Musik.", station: "Und jetzt: {title}.",
    goodDay: "Einen schönen Tag!", hits: "hits",
  },
  es: {
    night: "Buenas noches", morning: "Buenos días", afternoon: "Buenas tardes", evening: "Buenas noches",
    weather: "El tiempo. {text}", news: "Las noticias. {text}", music: "Y ahora, un poco de música.", station: "Y ahora, {title}.",
    goodDay: "¡Que tengas un buen día!", hits: "hits",
  },
  fr: {
    night: "Bonne nuit", morning: "Bonjour", afternoon: "Bon après-midi", evening: "Bonsoir",
    weather: "La météo. {text}", news: "Les infos. {text}", music: "Et maintenant, un peu de musique.", station: "Et maintenant, {title}.",
    goodDay: "Bonne journée !", hits: "hits",
  },
  pt: {
    night: "Boa noite", morning: "Bom dia", afternoon: "Boa tarde", evening: "Boa noite",
    weather: "O tempo. {text}", news: "As notícias. {text}", music: "E agora, um pouco de música.", station: "E agora, {title}.",
    goodDay: "Tenha um bom dia!", hits: "hits",
  },
  uk: {
    night: "Доброї ночі", morning: "Доброго ранку", afternoon: "Доброго дня", evening: "Доброго вечора",
    weather: "Погода. {text}", news: "Новини. {text}", music: "А тепер — музика.", station: "А тепер — {title}.",
    goodDay: "Гарного дня!", hits: "hits",
  },
  tr: {
    night: "İyi geceler", morning: "Günaydın", afternoon: "İyi günler", evening: "İyi akşamlar",
    weather: "Hava durumu. {text}", news: "Haberler. {text}", music: "Şimdi biraz müzik.", station: "Şimdi {title}.",
    goodDay: "İyi günler dilerim!", hits: "hits",
  },
  bn: {
    night: "শুভ রাত্রি", morning: "সুপ্রভাত", afternoon: "শুভ দুপুর", evening: "শুভ সন্ধ্যা",
    weather: "আবহাওয়া। {text}", news: "খবর। {text}", music: "এবার একটু গান।", station: "এবার {title}।",
    goodDay: "দিনটা ভালো কাটুক!", hits: "hits",
  },
  hi: {
    night: "शुभ रात्रि", morning: "सुप्रभात", afternoon: "नमस्ते", evening: "शुभ संध्या",
    weather: "मौसम। {text}", news: "ख़बरें। {text}", music: "और अब थोड़ा संगीत।", station: "और अब {title}।",
    goodDay: "आपका दिन शुभ हो!", hits: "hits",
  },
  id: {
    night: "Selamat malam", morning: "Selamat pagi", afternoon: "Selamat siang", evening: "Selamat sore",
    weather: "Cuaca. {text}", news: "Berita. {text}", music: "Dan sekarang, sedikit musik.", station: "Dan sekarang, {title}.",
    goodDay: "Semoga harimu menyenangkan!", hits: "hits",
  },
  tl: {
    night: "Magandang gabi", morning: "Magandang umaga", afternoon: "Magandang hapon", evening: "Magandang gabi",
    weather: "Ang panahon. {text}", news: "Ang balita. {text}", music: "At ngayon, kaunting musika.", station: "At ngayon, {title}.",
    goodDay: "Magandang araw sa iyo!", hits: "hits",
  },
  ur: {
    night: "شب بخیر", morning: "صبح بخیر", afternoon: "سلام", evening: "شام بخیر",
    weather: "موسم۔ {text}", news: "خبریں۔ {text}", music: "اور اب کچھ موسیقی۔", station: "اور اب {title}۔",
    goodDay: "آپ کا دن اچھا گزرے!", hits: "hits",
  },
  vi: {
    night: "Chúc ngủ ngon", morning: "Chào buổi sáng", afternoon: "Chào buổi chiều", evening: "Chào buổi tối",
    weather: "Thời tiết. {text}", news: "Tin tức. {text}", music: "Và bây giờ là một chút âm nhạc.", station: "Và bây giờ là {title}.",
    goodDay: "Chúc một ngày tốt lành!", hits: "hits",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// Whether a part answered with something to say, the same way in every language (docs/plans/radio-and-package-languages.md,
// B3). What morning relies on from weather_now and news_headlines:
// - a failure is a thrown error (the bus call rejects), null, an empty answer, or an object with `error` set or
//   `ok: false`;
// - a good answer is a string, or an object with the text in `text` (or `say`);
// - a weather answer always holds a number (the temperature): one without a digit is a failure text.
// The old Russian and English failure sentences are still recognised, for packages from before that.
const WEATHER_FAILED = /^error|не задано|не получить|^no place is set|^couldn['’]t find|^i don['’]t know which city/i;
const NEWS_FAILED = /^error|не получить|^i can['’]t get the news/i;

function usable(answer, failed, looksRight = null) {
  if (answer === null || answer === undefined) return null;
  let text = answer;
  if (typeof answer === "object") {
    if (answer.error || answer.ok === false) return null;
    text = answer.text ?? answer.say ?? "";
  }
  text = String(text).trim();
  if (!text || failed.test(text) || (looksRight && !looksRight.test(text))) return null;
  return text;
}

// The hour on the home's wall clock: the request's time zone, else the computer's own (QuickJS has no Intl).
function greeting(timezone) {
  const clock = host.i18n.clock(timezone || null) ?? host.i18n.clock(null);
  const hour = clock?.hour ?? new Date().getHours();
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
  // Own music from the folder first; the radio when there is none or when the `radio` setting asks for it.
  const ownMusic = host.settings.get("radio") !== true;
  const [weather, news, tracks] = await Promise.all([
    host.bus.call(WEATHER, "weather_now", { timezone: request?.timezone }).catch(() => null),
    wantNews ? host.bus.call(NEWS, "news_headlines", { limit: 2 }).catch(() => null) : null,
    ownMusic ? host.bus.call("system/content", "music", { query: "", limit: 30 }).catch(() => []) : [],
  ]);
  const parts = [`${greeting(request?.timezone)}!`];
  const weatherText = usable(weather, WEATHER_FAILED, /\p{Nd}/u);
  const newsText = usable(news, NEWS_FAILED);
  if (weatherText) parts.push(t("weather", { text: short(weatherText, 2) }));
  if (newsText) parts.push(t("news", { text: short(newsText, 2) }));
  if (Array.isArray(tracks) && tracks.length > 0) {
    parts.push(t("music"));
    return { say: parts.join(" "), play: tracks };
  }
  // Без своей музыки — радио: radio_play отвечает {say, play}, и шоу включает его станции.
  const radio = await host.bus.call(RADIO, "radio_play", { station: t("hits") }).catch(() => null);
  if (Array.isArray(radio?.play) && radio.play.length > 0) {
    parts.push(t("station", { title: radio.play[0].title }));
    return { say: parts.join(" "), play: radio.play };
  }
  parts.push(t("goodDay"));
  return parts.join(" ");
}
