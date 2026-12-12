// Сказки: файлы из папки дома (CONTENT_DIR/tales) — источник для плеера шлюза, и сказка, которую сочиняет модель
// шлюза (ответ `model`, связь call:system/brain). Перенос встроенного навыка сказок в плагин, этап 10 плана.
//
// Languages (docs/plans/radio-and-package-languages.md, B3): the tales folder may hold `tales/<code>/` subfolders. Tales
// in the home's language come first, then the flat ones, then the other languages' folders. A made-up tale is told in
// the home's language: the prompt says which.

const LANGUAGES = ["ru", "en", "de", "es", "fr", "pt", "uk", "tr", "bn", "hi", "id", "tl", "ur", "vi"];

// The home's language by its English name, for the model's prompt.
const NAMES = {
  ru: "Russian", en: "English", de: "German", es: "Spanish", fr: "French", pt: "Portuguese", uk: "Ukrainian",
  tr: "Turkish", bn: "Bengali", hi: "Hindi", id: "Indonesian", tl: "Tagalog (Filipino)", ur: "Urdu", vi: "Vietnamese",
};

const T = {
  ru: {
    playing: "Включаю сказку «{title}».",
    system:
      "Ты рассказываешь детскую сказку вслух на умной колонке: всё, что ты пишешь, будет озвучено. Пиши простыми короткими " +
      "предложениями, без списков и разметки, с добрым концом. Сказка — на две-три минуты чтения.",
    about: "Расскажи сказку про {about}.",
    any: "Расскажи новую сказку.",
  },
  en: {
    playing: "Playing the fairy tale “{title}”.",
    system:
      "You are telling a children's fairy tale aloud on a smart speaker: everything you write will be spoken. Write in " +
      "English, in simple short sentences, with no lists or markup, and with a happy ending. The tale takes two or three " +
      "minutes to read.",
    // Homes in the other languages: the same prompt, in English, naming the language to tell the tale in.
    systemIn:
      "You are telling a children's fairy tale aloud on a smart speaker: everything you write will be spoken. Tell it in " +
      "{language}, in simple short sentences, with no lists or markup, and with a happy ending. The tale takes two or " +
      "three minutes to read.",
    about: "Tell a fairy tale about {about}.",
    any: "Tell a new fairy tale.",
  },
  de: { playing: "Ich spiele das Märchen „{title}“.", about: "Erzähl ein Märchen über {about}.", any: "Erzähl ein neues Märchen." },
  es: { playing: "Pongo el cuento «{title}».", about: "Cuenta un cuento sobre {about}.", any: "Cuenta un cuento nuevo." },
  fr: { playing: "Je mets le conte « {title} ».", about: "Raconte un conte sur {about}.", any: "Raconte un nouveau conte." },
  pt: { playing: "Tocando a história «{title}».", about: "Conte uma história sobre {about}.", any: "Conte uma história nova." },
  uk: { playing: "Вмикаю казку «{title}».", about: "Розкажи казку про {about}.", any: "Розкажи нову казку." },
  tr: { playing: "“{title}” masalını açıyorum.", about: "{about} hakkında bir masal anlat.", any: "Yeni bir masal anlat." },
  bn: { playing: "“{title}” রূপকথাটা চালাচ্ছি।", about: "{about} নিয়ে একটা রূপকথা বলো।", any: "একটা নতুন রূপকথা বলো।" },
  hi: { playing: "“{title}” कहानी चला रही हूँ।", about: "{about} के बारे में एक परी कथा सुनाओ।", any: "एक नई परी कथा सुनाओ।" },
  id: { playing: "Memutar dongeng “{title}”.", about: "Ceritakan dongeng tentang {about}.", any: "Ceritakan dongeng baru." },
  tl: { playing: "Pinapatugtog ang kuwentong “{title}”.", about: "Magkuwento ng kuwento tungkol sa {about}.", any: "Magkuwento ng bagong kuwento." },
  ur: { playing: "“{title}” کہانی چلا رہی ہوں۔", about: "{about} کے بارے میں ایک کہانی سناؤ۔", any: "ایک نئی کہانی سناؤ۔" },
  vi: { playing: "Đang mở truyện “{title}”.", about: "Hãy kể một truyện cổ tích về {about}.", any: "Hãy kể một truyện cổ tích mới." },
};

// Words that only say what the tale is about: «про колобка», «about a fox», «über einen Fuchs», «kedi hakkında».
// Languages that put them before the topic, and those that put them after it.
const BEFORE = {
  ru: /^(про|о|об)\s+/,
  uk: /^(про|о|об)\s+/,
  en: /^(about|of|on|the (fairy )?(tale|story) of)\s+/i,
  de: /^(über|von|vom|zum thema)\s+/i,
  es: /^(sobre|acerca de|de)\s+/i,
  fr: /^(?:(?:sur|à propos de|à propos des|à propos du|de|du|des)\s+|(?:à propos )?d')/i,
  pt: /^(sobre|acerca de|de|do|da|dos|das)\s+/i,
  id: /^(tentang|mengenai|soal)\s+/i,
  tl: /^(tungkol sa|ng)\s+/i,
  vi: /^(về)\s+/i,
};
const AFTER = {
  tr: /\s+(hakkında|ile ilgili|üzerine)$/,
  bn: /\s+(কে নিয়ে|নিয়ে|সম্পর্কে)$/,
  hi: /\s+(के बारे में|के ऊपर|पर)$/,
  ur: /\s+(کے بارے میں|کے متعلق|پر)$/,
};

// The topic without those words: the home's language first, then English and Russian (a guest may speak them).
function topicOf(text) {
  const said = String(text ?? "").trim();
  for (const code of [host.i18n.locale, "en", "ru"]) {
    const before = BEFORE[code];
    const after = AFTER[code];
    const left = said.replace(before ?? /$^/, "").replace(after ?? /$^/, "").trim();
    if (left !== said) return left;
  }
  return said;
}

// The language folder an item lies in: «tales/de/Rotkäppchen.mp3» → «de»; a flat file → null.
function languageOf(item) {
  const parts = String(item?.id ?? "").split("/");
  return parts.length > 2 && LANGUAGES.includes(parts[1]) ? parts[1] : null;
}

// Tales of the home's language first, then those of no language folder, then the other languages; the gateway's order
// (best match, or shuffled) stays inside each group.
function homeFirst(items) {
  if (!Array.isArray(items)) return items;
  const home = host.i18n.locale;
  const rank = (item) => {
    const language = languageOf(item);
    return language === home ? 0 : language === null ? 1 : 2;
  };
  return items.map((item, at) => [rank(item), at, item]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , item]) => item);
}

export async function shelf({ query, limit = 50 }) {
  const items = await host.bus.call("system/content", "tales", { query: query ?? "", limit: Math.min(Number(limit) || 50, 100) });
  return homeFirst(items);
}

// «Включи сказку про колобка»: готовая из папки, а нет её — сочинённая.
export async function playTale({ query }) {
  const topic = topicOf(query);
  const items = homeFirst(await host.bus.call("system/content", "tales", { query: topic, limit: 50 }));
  if (items.length > 0) return { say: host.i18n.t(T, "playing", { title: items[0].title }), play: items };
  return composeTale({ topic });
}

function systemPrompt() {
  const home = host.i18n.locale;
  if (home === "ru" || home === "en") return host.i18n.t(T, "system");
  return T.en.systemIn.replace("{language}", NAMES[home] ?? "the language of the request");
}

// «Сочини сказку про ёжика»: говорит модель шлюза.
export function composeTale({ topic }) {
  const about = topicOf(topic).trim();
  return {
    model: {
      system: systemPrompt(),
      prompt: about ? host.i18n.t(T, "about", { about }) : host.i18n.t(T, "any"),
      key: "tale",
      fresh: true,
    },
  };
}
