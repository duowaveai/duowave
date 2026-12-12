// Умный дом через подключение шлюза (Home Assistant; ключ — в шлюзе, плагин его не видит: письма
// system/smart-home по шине). Перенос голосовой части встроенного навыка (gateway/src/skills/smart_home/smart_home_skill.rs), этап 10
// плана: какое устройство названо — по имени, потом по виду.

// A kind by the words for it, in Russian and in English.
const KINDS = [
  [/свет|ламп|люстр|подсветк|торшер|бра|\blight|\blamp|chandelier/, ["light", "switch"]],
  [/кондиционер|отоплени|обогрев|температур|термостат|батаре|air condition|heating|heater|temperature|thermostat|radiator/, ["climate"]],
  [/штор|жалюзи|ворот|curtain|blind|shutter|\bgate|garage door/, ["cover"]],
  [/розетк|чайник|socket|outlet|\bplug|kettle/, ["switch"]],
  [/вентилятор|\bfan/, ["fan"]],
];

// The other languages' words for a kind, from the command packs' `words.kinds` (gateway/locales/commands/<code>.json).
// A word matches at the start of a word in what was said; a word of up to three letters only as a whole word.
const KIND_WORDS = {
  de: { light: ["licht", "lampe", "leuchte", "led"], climate: ["klimaanlage", "heizung", "heizlüfter", "heizgerät", "thermostat", "temperatur"], cover: ["vorhang", "jalousie", "rollo", "tor", "garagentor"], switch: ["steckdose", "stecker", "wasserkocher", "schalter"], fan: ["ventilator"] },
  es: { light: ["luz", "luces", "lámpara", "bombilla"], climate: ["aire acondicionado", "calefacción", "calefactor", "temperatura", "termostato", "radiador"], cover: ["cortina", "persiana", "estor", "portón"], switch: ["enchufe", "tomacorriente", "hervidor", "tetera", "interruptor"], fan: ["ventilador"] },
  fr: { light: ["lumière", "lampe", "ampoule", "lustre", "applique"], climate: ["climatisation", "clim", "chauffage", "radiateur", "thermostat", "température"], cover: ["rideau", "volet", "store", "portail", "porte de garage"], switch: ["prise", "bouilloire", "interrupteur"], fan: ["ventilateur"] },
  pt: { light: ["luz", "luzes", "candeeiro", "lâmpada", "lustre"], climate: ["ar condicionado", "aquecimento", "aquecedor", "temperatura", "termóstato", "termostato", "radiador"], cover: ["cortina", "estore", "persiana", "portão"], switch: ["tomada", "plugue", "chaleira", "interruptor"], fan: ["ventoinha", "ventilador"] },
  uk: { light: ["світл", "ламп", "світильник", "люстр", "торшер", "бра", "підсвіт", "нічник"], climate: ["кондиціонер", "опален", "обігрів", "температур", "термостат", "батаре", "радіатор"], cover: ["штор", "жалюзі", "ворот", "брам"], switch: ["розетк", "чайник", "вимикач"], fan: ["вентилятор"] },
  tr: { light: ["ışık", "lamba", "ampul", "avize", "abajur"], climate: ["klima", "ısıtma", "ısıtıcı", "kalorifer", "termostat", "sıcaklık"], cover: ["perde", "kepenk", "panjur", "garaj kapısı"], switch: ["priz", "çaydanlık", "kettle", "düğme"], fan: ["vantilatör", "fan"] },
  bn: { light: ["আলো", "বাতি", "লাইট", "ল্যাম্প", "বাল্ব"], climate: ["এসি", "এয়ার কন্ডিশনার", "হিটার", "তাপমাত্রা", "থার্মোস্ট্যাট"], cover: ["পর্দা", "শাটার", "গেট"], switch: ["সকেট", "প্লাগ", "কেটলি", "সুইচ"], fan: ["ফ্যান", "পাখা"] },
  hi: { light: ["बत्ती", "लाइट", "लैंप", "बल्ब"], climate: ["एसी", "कूलर", "हीटर", "हीटिंग", "तापमान", "थर्मोस्टैट"], cover: ["पर्दा", "परदे", "शटर", "गेट"], switch: ["सॉकेट", "प्लग", "केतली", "स्विच"], fan: ["पंखा", "फैन"] },
  id: { light: ["lampu", "bohlam"], climate: ["ac", "pendingin", "pemanas", "penghangat", "suhu", "termostat"], cover: ["gorden", "tirai", "gerbang", "pintu pagar"], switch: ["colokan", "stopkontak", "stop kontak", "ketel", "sakelar"], fan: ["kipas"] },
  tl: { light: ["ilaw", "lampara", "bumbilya"], climate: ["aircon", "air conditioner", "heater", "temperatura", "thermostat"], cover: ["kurtina", "blinds", "gate"], switch: ["saksakan", "outlet", "plug", "takure", "switch"], fan: ["bentilador", "electric fan"] },
  ur: { light: ["بتی", "روشنی", "لائٹ", "بلب"], climate: ["اے سی", "ایئر کنڈیشنر", "ہیٹر", "درجہ حرارت", "تھرموسٹیٹ"], cover: ["پردہ", "پردے", "شٹر", "گیٹ"], switch: ["ساکٹ", "پلگ", "کیتلی", "سوئچ"], fan: ["پنکھا", "فین"] },
  vi: { light: ["đèn", "bóng đèn"], climate: ["điều hòa", "máy lạnh", "lò sưởi", "máy sưởi", "nhiệt độ"], cover: ["rèm", "mành", "cửa cuốn", "cổng"], switch: ["ổ cắm", "phích cắm", "ấm đun", "công tắc"], fan: ["quạt"] },
};
// A kind of the packs is the gateway's kind: light words also find switches, as in Russian and English.
const KIND_OF = { light: ["light", "switch"], climate: ["climate"], cover: ["cover"], switch: ["switch"], fan: ["fan"] };

function saysWord(said, word) {
  const at = ` ${said} `;
  return word.length <= 3 ? at.includes(` ${word} `) : at.includes(` ${word}`);
}

// The kinds the words name, in any language.
function kindsIn(words) {
  const said = normalize(words);
  const kinds = KINDS.filter(([pattern]) => pattern.test(said)).flatMap(([, kinds]) => kinds);
  for (const table of Object.values(KIND_WORDS)) {
    for (const [kind, list] of Object.entries(table)) {
      if (list.some((word) => saysWord(said, word))) kinds.push(...KIND_OF[kind]);
    }
  }
  return [...new Set(kinds)];
}

// «Turn off», «mach aus», «apaga», «tắt»: the light goes off. Russian and English as before, the rest by these words.
const OFF_WORDS = [
  "aus", "ausschalten", "abschalten", // de
  "apaga", "apague", "apagar", // es, pt
  "éteins", "éteindre", "éteignez", "coupe", // fr
  "desliga", "desligar", // pt
  "вимкни", "вимкнути", "загаси", "погаси", // uk
  "kapat", "kapa", "söndür", // tr
  "নেভাও", "নিভিয়ে", "বন্ধ", // bn
  "बंद", "बुझाओ", "बुझा", // hi
  "matikan", "padamkan", "mati", // id
  "patayin", "isara", // tl
  "بند", "بجھاؤ", "بجھا", // ur
  "tắt", // vi
];

// Texts for people, in the home's language (host.i18n.locale, read on every call). Device names go as Home Assistant
// gives them.
const T = {
  ru: { on: "Включила: {name}.", off: "Выключила: {name}.", none: "Таких устройств нет." },
  en: { on: "Turned on: {name}.", off: "Turned off: {name}.", none: "No such devices." },
  de: { on: "Eingeschaltet: {name}.", off: "Ausgeschaltet: {name}.", none: "Solche Geräte gibt es nicht." },
  es: { on: "Encendido: {name}.", off: "Apagado: {name}.", none: "No hay dispositivos así." },
  fr: { on: "Allumé : {name}.", off: "Éteint : {name}.", none: "Aucun appareil de ce genre." },
  pt: { on: "Liguei: {name}.", off: "Desliguei: {name}.", none: "Não há aparelhos assim." },
  uk: { on: "Увімкнула: {name}.", off: "Вимкнула: {name}.", none: "Таких пристроїв немає." },
  tr: { on: "Açtım: {name}.", off: "Kapattım: {name}.", none: "Böyle bir cihaz yok." },
  bn: { on: "চালু করেছি: {name}।", off: "বন্ধ করেছি: {name}।", none: "এমন কোনো যন্ত্র নেই।" },
  hi: { on: "चालू कर दिया: {name}।", off: "बंद कर दिया: {name}।", none: "ऐसे कोई उपकरण नहीं हैं।" },
  id: { on: "Sudah dinyalakan: {name}.", off: "Sudah dimatikan: {name}.", none: "Tidak ada perangkat seperti itu." },
  tl: { on: "Binuksan: {name}.", off: "Pinatay: {name}.", none: "Walang ganoong device." },
  ur: { on: "چالو کر دیا: {name}۔", off: "بند کر دیا: {name}۔", none: "ایسے کوئی آلات نہیں ہیں۔" },
  vi: { on: "Đã bật: {name}.", off: "Đã tắt: {name}.", none: "Không có thiết bị như vậy." },
};
const t = (key, params) => host.i18n.t(T, key, params);

// Words that name no device: «в», «на»; «in the», «on», «light»; the same in the other languages.
const FILLER = [
  "в", "на", "во", "свет", "in", "the", "on", "at", "of", "my", "light", "lights",
  "im", "der", "die", "das", "den", "dem", "licht", "lichter", // de
  "en", "el", "la", "los", "las", "de", "del", "luz", "luces", // es
  "le", "les", "du", "des", "dans", "lumière", "lumières", // fr
  "na", "no", "da", "do", "em", "as", "os", "luzes", // pt
  "у", "світло", // uk
  "ışık", "ışığı", "ışıkları", "ışığını", "ışıklarını", // tr
  "আলো", "লাইট", "বাতি", // bn
  "की", "के", "में", "बत्ती", "लाइट", // hi
  "di", "lampu", // id
  "sa", "ang", "ng", "ilaw", // tl
  "کی", "کے", "میں", "بتی", "لائٹ", // ur
  "ở", "trong", "đèn", // vi
];

function normalize(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{M}\p{N}\s]+/gu, " ").replace(/\s+/g, " ").trim();
}

const stem = (word) => (word.length > 4 ? word.slice(0, -2) : word);

function score(words, name) {
  const asked = normalize(words).split(" ").filter((word) => word.length > 1 && !FILLER.includes(word));
  if (asked.length === 0) return 0;
  const haystack = normalize(name);
  return asked.filter((word) => haystack.includes(stem(word))).length / asked.length;
}

function pick(devices, words, fallbackKinds) {
  const kinds = kindsIn(words);
  const wanted = kinds.length > 0 ? kinds : fallbackKinds;
  const scored = devices
    .map((device) => [score(words, device.name) + (wanted.includes(device.kind) ? 0.25 : 0), device])
    .filter(([found, device]) => found >= 0.5 || (wanted.includes(device.kind) && normalize(words).split(" ").length <= 1))
    .sort((a, b) => b[0] - a[0]);
  return scored[0]?.[1] ?? null;
}

// «Включи свет на кухне», «погаси свет», «turn on the kitchen light», «lights off».
export async function light({ place, request }) {
  // «turn off the light», «lights off»: the English phrases say off later in the sentence.
  const said = normalize(request?.text);
  const off = /^(выключи|погаси)|\boff\b/.test(said) || OFF_WORDS.some((word) => saysWord(said, word));
  const devices = await host.bus.call("system/smart-home", "devices");
  const words = `свет ${place ?? ""}`.trim();
  const lights = devices.filter((device) => device.kind === "light" || device.kind === "switch");
  const device = pick(lights, words, ["light"]);
  if (!device) return null; // не нашла — пусть ответит встроенный навык
  await host.bus.call("system/smart-home", "act", { device: device.id, action: off ? "off" : "on" });
  return t(off ? "off" : "on", { name: device.name });
}

// Инструмент smart_home_status.
export async function status({ words }) {
  const devices = await host.bus.call("system/smart-home", "devices");
  const shown = words ? devices.filter((device) => score(words, device.name) >= 0.5 || kindsIn(words).includes(device.kind)) : devices;
  if (shown.length === 0) return t("none");
  return shown.slice(0, 40).map((device) => `${device.name} (${device.kind}): ${device.state ?? "—"}`).join("; ");
}
