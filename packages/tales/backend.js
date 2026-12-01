// Сказки: файлы из папки дома (CONTENT_DIR/tales) — источник для плеера шлюза, и сказка, которую сочиняет модель
// шлюза (ответ `model`, связь call:system/brain). Перенос встроенного навыка сказок в плагин, этап 10 плана.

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
    about: "Tell a fairy tale about {about}.",
    any: "Tell a new fairy tale.",
  },
};

// The topic without «про»; in English without «about», «of», «the story of».
function topicOf(text) {
  const said = String(text ?? "");
  if (host.i18n.locale === "en") return said.trim().replace(/^(about|of|on|the (fairy )?(tale|story) of)\s+/i, "").trim();
  return said.replace(/^(про|о|об)\s+/, "");
}

export async function shelf({ query, limit = 50 }) {
  return await host.bus.call("system/content", "tales", { query: query ?? "", limit: Math.min(Number(limit) || 50, 100) });
}

// «Включи сказку про колобка»: готовая из папки, а нет её — сочинённая.
export async function playTale({ query }) {
  const topic = topicOf(query);
  const items = await host.bus.call("system/content", "tales", { query: topic, limit: 50 });
  if (items.length > 0) return { say: host.i18n.t(T, "playing", { title: items[0].title }), play: items };
  return composeTale({ topic });
}

// «Сочини сказку про ёжика»: говорит модель шлюза.
export function composeTale({ topic }) {
  const about = topicOf(topic).trim();
  return {
    model: {
      system: host.i18n.t(T, "system"),
      prompt: about ? host.i18n.t(T, "about", { about }) : host.i18n.t(T, "any"),
      key: "tale",
      fresh: true,
    },
  };
}
