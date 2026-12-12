// Своя музыка: файлы из папки дома (CONTENT_DIR/music). Перенос источника шлюза (FolderLibrary в
// gateway/src/skills/media/sources.rs) в плагин, этап 10 плана: файлы ищет и читает шлюз (письмо
// system/content по шине), плагин выбирает, что играть; ссылку для колонки делает шлюз по `content`.

const LIMIT = 100;

const T = {
  ru: {
    notFound: "В моей музыке нет «{query}».",
    empty: "В папке музыки пусто: положите файлы в content/music.",
    playingOne: "Включаю: {title}",
    playingAll: "Включаю вашу музыку.",
  },
  en: {
    notFound: "There’s no “{query}” in your music.",
    empty: "The music folder is empty: put some files in content/music.",
    playingOne: "Playing: {title}",
    playingAll: "Playing your music.",
  },
  de: {
    notFound: "In deiner Musik gibt es „{query}“ nicht.",
    empty: "Der Musikordner ist leer: lege Dateien in content/music.",
    playingOne: "Ich spiele: {title}",
    playingAll: "Ich spiele deine Musik.",
  },
  es: {
    notFound: "No hay «{query}» en tu música.",
    empty: "La carpeta de música está vacía: pon archivos en content/music.",
    playingOne: "Pongo: {title}",
    playingAll: "Pongo tu música.",
  },
  fr: {
    notFound: "Il n’y a pas « {query} » dans ta musique.",
    empty: "Le dossier de musique est vide : mets des fichiers dans content/music.",
    playingOne: "Je mets : {title}",
    playingAll: "Je mets ta musique.",
  },
  pt: {
    notFound: "Não há «{query}» na sua música.",
    empty: "A pasta de música está vazia: coloque arquivos em content/music.",
    playingOne: "Tocando: {title}",
    playingAll: "Tocando a sua música.",
  },
  uk: {
    notFound: "У вашій музиці немає «{query}».",
    empty: "У папці музики порожньо: покладіть файли в content/music.",
    playingOne: "Вмикаю: {title}",
    playingAll: "Вмикаю вашу музику.",
  },
  tr: {
    notFound: "Müziğinde “{query}” yok.",
    empty: "Müzik klasörü boş: dosyaları content/music içine koy.",
    playingOne: "Çalıyorum: {title}",
    playingAll: "Müziğini çalıyorum.",
  },
  bn: {
    notFound: "আপনার গানে “{query}” নেই।",
    empty: "গানের ফোল্ডার খালি: content/music-এ ফাইল রাখুন।",
    playingOne: "চালাচ্ছি: {title}",
    playingAll: "আপনার গান চালাচ্ছি।",
  },
  hi: {
    notFound: "आपके संगीत में “{query}” नहीं है।",
    empty: "संगीत का फ़ोल्डर खाली है: content/music में फ़ाइलें रखिए।",
    playingOne: "चला रही हूँ: {title}",
    playingAll: "आपका संगीत चला रही हूँ।",
  },
  id: {
    notFound: "Tidak ada “{query}” di musikmu.",
    empty: "Folder musik kosong: taruh file di content/music.",
    playingOne: "Memutar: {title}",
    playingAll: "Memutar musikmu.",
  },
  tl: {
    notFound: "Walang “{query}” sa musika mo.",
    empty: "Walang laman ang folder ng musika: maglagay ng mga file sa content/music.",
    playingOne: "Pinapatugtog: {title}",
    playingAll: "Pinapatugtog ang musika mo.",
  },
  ur: {
    notFound: "آپ کی موسیقی میں “{query}” نہیں ہے۔",
    empty: "موسیقی کا فولڈر خالی ہے: content/music میں فائلیں رکھیں۔",
    playingOne: "چلا رہی ہوں: {title}",
    playingAll: "آپ کی موسیقی چلا رہی ہوں۔",
  },
  vi: {
    notFound: "Trong nhạc của bạn không có “{query}”.",
    empty: "Thư mục nhạc đang trống: hãy đặt tệp vào content/music.",
    playingOne: "Đang phát: {title}",
    playingAll: "Đang phát nhạc của bạn.",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// Источник для встроенного навыка музыки: по запросу — лучшее, без запроса — вперемешку.
export async function library({ query, limit = LIMIT }) {
  return await host.bus.call("system/content", "music", { query: query ?? "", limit: Math.min(Number(limit) || LIMIT, LIMIT) });
}

// «Включи мою музыку Битлз».
export async function playMine({ query }) {
  const items = await host.bus.call("system/content", "music", { query: query ?? "", limit: LIMIT });
  if (items.length === 0) {
    return query ? t("notFound", { query }) : t("empty");
  }
  return { say: query ? t("playingOne", { title: items[0].title }) : t("playingAll"), play: items };
}
