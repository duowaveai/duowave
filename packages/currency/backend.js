// Курсы валют: официальные курсы ЦБ России (cbr-xml-daily.ru — зеркало XML ЦБ в JSON, без ключа). Голосом — «курс
// доллара», «Мозгу» — инструмент currency_rates, столу пульта — panelRates (docs/plans/desk.md). Курс держится час.

const DAILY = "https://www.cbr-xml-daily.ru/daily_json.js";
const TTL_MS = 60 * 60 * 1000;
// ЦБ не отвечает — ответ по прежнему курсу, если ему не больше суток.
const STALE_MS = 24 * 60 * 60 * 1000;
// Вызов голоса, «Мозга» и пульта ограничен 2 с.
const TIMEOUT = 1700;
const MAIN = ["USD", "EUR", "CNY"];

// Уточнение решает, какая это валюта: «канадского доллара» — CAD, «египетского фунта» — EGP, «фунта стерлингов» — GBP.
// Считается оно только рядом с названием валюты или словом «валюта»: «курс английского языка» — не фунт. Само по себе
// (alone) — только «США» и «стерлингов»: они и без названия о валюте. whole — только целым словом.
const QUALIFIERS = [
  ["американск", "USD"], ["сша", "USD", true, true], ["канадск", "CAD"], ["австралийск", "AUD"], ["новозеландск", "NZD"],
  ["гонконгск", "HKD"], ["сингапурск", "SGD"], ["египетск", "EGP"], ["британск", "GBP"], ["английск", "GBP"],
  ["стерлинг", "GBP", false, true], ["японск", "JPY"], ["китайск", "CNY"], ["швейцарск", "CHF"], ["турецк", "TRY"],
  ["казахстанск", "KZT"], ["казахск", "KZT"], ["белорусск", "BYN"], ["украинск", "UAH"], ["эмиратск", "AED"],
  ["индийск", "INR"], ["индонезийск", "IDR"], ["южнокорейск", "KRW"], ["корейск", "KRW"], ["польск", "PLN"],
  ["шведск", "SEK"], ["чешск", "CZK"], ["норвежск", "NOK"], ["датск", "DKK"], ["армянск", "AMD"], ["грузинск", "GEL"],
  ["азербайджанск", "AZN"], ["таджикск", "TJS"], ["киргизск", "KGS"], ["кыргызск", "KGS"], ["узбекск", "UZS"],
  ["молдавск", "MDL"], ["румынск", "RON"], ["венгерск", "HUF"], ["сербск", "RSD"], ["болгарск", "BGN"],
  ["бразильск", "BRL"], ["южноафриканск", "ZAR"], ["тайск", "THB"], ["таиландск", "THB"], ["вьетнамск", "VND"],
  ["катарск", "QAR"], ["туркменск", "TMT"], ["европейск", "EUR"],
  // English: the same, in Latin letters — Russian words never meet them. Mostly whole words: English endings are short.
  ["american", "USD"], ["us", "USD", true], ["usa", "USD", true, true], ["canadian", "CAD"], ["australian", "AUD"],
  ["zealand", "NZD"], ["kong", "HKD", true], ["singapore", "SGD"], ["egyptian", "EGP"], ["british", "GBP"],
  ["english", "GBP"], ["sterling", "GBP", true, true], ["japanese", "JPY"], ["chinese", "CNY"], ["swiss", "CHF"],
  ["turkish", "TRY"], ["kazakh", "KZT"], ["kazakhstani", "KZT"], ["belarusian", "BYN"], ["belarussian", "BYN"],
  ["ukrainian", "UAH"], ["emirati", "AED"], ["uae", "AED", true], ["indian", "INR"], ["indonesian", "IDR"],
  ["korean", "KRW"], ["polish", "PLN"], ["swedish", "SEK"], ["czech", "CZK"], ["norwegian", "NOK"], ["danish", "DKK"],
  ["armenian", "AMD"], ["georgian", "GEL"], ["azerbaijani", "AZN"], ["azeri", "AZN"], ["tajik", "TJS"],
  ["tajikistani", "TJS"], ["kyrgyz", "KGS"], ["kyrgyzstani", "KGS"], ["uzbek", "UZS"], ["uzbekistani", "UZS"],
  ["moldovan", "MDL"], ["romanian", "RON"], ["hungarian", "HUF"], ["serbian", "RSD"], ["bulgarian", "BGN"],
  ["brazilian", "BRL"], ["african", "ZAR"], ["thai", "THB"], ["vietnamese", "VND"], ["qatari", "QAR"],
  ["turkmen", "TMT"], ["turkmenistani", "TMT"], ["european", "EUR"],
];
// Как называют валюту голосом: основа слова → код, когда уточнения нет. «Евро» — только целым словом: «европу» — не
// евро. «Рубль» и «валюты» без названия — главные курсы.
const NAMES = [
  ["доллар", "USD"], ["бакс", "USD"], ["евро", "EUR", true], ["юан", "CNY"], ["фунт", "GBP"], ["иен", "JPY"],
  ["йен", "JPY"], ["франк", "CHF"], ["лир", "TRY"], ["тенге", "KZT", true], ["гривн", "UAH"], ["дирхам", "AED"],
  ["рупи", "INR"], ["вон", "KRW"], ["злот", "PLN"], ["крон", "SEK"], ["драм", "AMD"], ["лари", "GEL", true],
  ["манат", "AZN"], ["сомони", "TJS"], ["сом", "KGS"], ["сум", "UZS"], ["форинт", "HUF"], ["рубл", "MAIN"],
  ["валют", "MAIN"],
  // English names: whole words, so «france» is not a franc and «europe» is not the euro.
  ["dollar", "USD", true], ["dollars", "USD", true], ["buck", "USD", true], ["bucks", "USD", true], ["euro", "EUR", true],
  ["euros", "EUR", true], ["yuan", "CNY", true], ["renminbi", "CNY", true], ["pound", "GBP", true], ["pounds", "GBP", true],
  ["quid", "GBP", true], ["yen", "JPY", true], ["franc", "CHF", true], ["francs", "CHF", true], ["lira", "TRY", true],
  ["lire", "TRY", true], ["liras", "TRY", true], ["tenge", "KZT", true], ["hryvnia", "UAH", true], ["hryvnias", "UAH", true],
  ["dirham", "AED", true], ["dirhams", "AED", true], ["rupee", "INR", true],
  ["rupees", "INR", true], ["rupiah", "IDR", true], ["won", "KRW", true], ["zloty", "PLN", true], ["zlotys", "PLN", true],
  ["zlotych", "PLN", true], ["krona", "SEK", true], ["kronor", "SEK", true], ["krone", "NOK", true], ["kroner", "NOK", true],
  ["koruna", "CZK", true], ["dram", "AMD", true], ["drams", "AMD", true], ["lari", "GEL", true], ["manat", "AZN", true],
  ["manats", "AZN", true], ["somoni", "TJS", true], ["som", "KGS", true], ["soms", "KGS", true], ["forint", "HUF", true],
  ["forints", "HUF", true], ["leu", "RON", true], ["lei", "RON", true], ["lev", "BGN", true], ["leva", "BGN", true],
  ["dinar", "RSD", true], ["dinars", "RSD", true], ["rand", "ZAR", true], ["baht", "THB", true], ["dong", "VND", true],
  ["riyal", "QAR", true], ["riyals", "QAR", true], ["ruble", "MAIN", true], ["rubles", "MAIN", true],
  ["rouble", "MAIN", true], ["roubles", "MAIN", true], ["currency", "MAIN", true], ["currencies", "MAIN", true],
  ["exchange", "MAIN", true],
];
const SAID = {
  USD: "доллар", EUR: "евро", CNY: "юань", GBP: "фунт", CHF: "франк", BYN: "белорусский рубль", AED: "дирхам",
  CAD: "канадский доллар", AUD: "австралийский доллар", SGD: "сингапурский доллар", HKD: "гонконгский доллар",
};

const CBR_DOWN = "ЦБ сейчас не отвечает — курс не узнать. Попробуйте чуть позже.";

const T = {
  ru: {
    down: CBR_DOWN,
    none: "ЦБ России не дал курсов.",
    cbr: "ЦБ России",
    cbrOn: "ЦБ России на {day}",
    rub: "руб.",
    unknown: "Не знаю такую валюту: «{currency}».",
    which: "Не поняла, курс какой валюты нужен.",
    today: "Курс ЦБ на сегодня: {parts}{dot}",
    noRate: "ЦБ не прислал курс этой валюты.",
    cardSay: "{name}: {value} руб.",
  },
  en: {
    down: "The Central Bank isn't responding, so no rates right now. Try again a little later.",
    none: "The Bank of Russia returned no rates.",
    cbr: "Bank of Russia",
    cbrOn: "Bank of Russia, {day}",
    rub: "RUB",
    unknown: "I don't know the currency “{currency}”.",
    which: "I didn't catch which currency you mean.",
    today: "Bank of Russia rates for today. {parts}.",
    noRate: "The Bank of Russia has no rate for that currency.",
    cardSay: "{name}: {value} rubles",
    rubles: { one: "ruble", other: "rubles" },
    kopecks: { one: "kopeck", other: "kopecks" },
    rose: ", up {amount}",
    fell: ", down {amount}",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);
// Язык дома без русского словаря — английский (host.i18n: русский только последним).
const english = () => host.i18n.pick({ ru: false, en: true });

// Валюты ЦБ по-английски: [одна, несколько] — ЦБ называет их только по-русски.
const SAID_EN = {
  AUD: ["Australian dollar", "Australian dollars"], AZN: ["Azerbaijani manat", "Azerbaijani manats"],
  DZD: ["Algerian dinar", "Algerian dinars"], GBP: ["British pound", "British pounds"], AMD: ["Armenian dram", "Armenian drams"],
  BHD: ["Bahraini dinar", "Bahraini dinars"], BYN: ["Belarusian ruble", "Belarusian rubles"], BGN: ["Bulgarian lev", "Bulgarian leva"],
  BOB: ["Bolivian boliviano", "Bolivian bolivianos"], BRL: ["Brazilian real", "Brazilian reais"], HUF: ["Hungarian forint", "Hungarian forints"],
  VND: ["Vietnamese dong", "Vietnamese dong"], HKD: ["Hong Kong dollar", "Hong Kong dollars"], GEL: ["Georgian lari", "Georgian lari"],
  DKK: ["Danish krone", "Danish kroner"], AED: ["UAE dirham", "UAE dirhams"], USD: ["US dollar", "US dollars"], EUR: ["Euro", "euros"],
  EGP: ["Egyptian pound", "Egyptian pounds"], INR: ["Indian rupee", "Indian rupees"], IDR: ["Indonesian rupiah", "Indonesian rupiah"],
  IRR: ["Iranian rial", "Iranian rials"], KZT: ["Kazakh tenge", "Kazakh tenge"], CAD: ["Canadian dollar", "Canadian dollars"],
  QAR: ["Qatari riyal", "Qatari riyals"], KGS: ["Kyrgyz som", "Kyrgyz soms"], CNY: ["Chinese yuan", "Chinese yuan"],
  CUP: ["Cuban peso", "Cuban pesos"], MDL: ["Moldovan leu", "Moldovan lei"], MNT: ["Mongolian tugrik", "Mongolian tugriks"],
  NGN: ["Nigerian naira", "Nigerian naira"], NZD: ["New Zealand dollar", "New Zealand dollars"], NOK: ["Norwegian krone", "Norwegian kroner"],
  OMR: ["Omani rial", "Omani rials"], PLN: ["Polish zloty", "Polish zlotys"], SAR: ["Saudi riyal", "Saudi riyals"],
  RON: ["Romanian leu", "Romanian lei"], XDR: ["IMF special drawing right", "IMF special drawing rights"],
  SGD: ["Singapore dollar", "Singapore dollars"], TJS: ["Tajik somoni", "Tajik somoni"], THB: ["Thai baht", "Thai baht"],
  BDT: ["Bangladeshi taka", "Bangladeshi taka"], TRY: ["Turkish lira", "Turkish lira"], TMT: ["Turkmen manat", "Turkmen manats"],
  UZS: ["Uzbek som", "Uzbek soms"], UAH: ["Ukrainian hryvnia", "Ukrainian hryvnias"], CZK: ["Czech koruna", "Czech korunas"],
  SEK: ["Swedish krona", "Swedish kronor"], CHF: ["Swiss franc", "Swiss francs"], ETB: ["Ethiopian birr", "Ethiopian birr"],
  RSD: ["Serbian dinar", "Serbian dinars"], ZAR: ["South African rand", "South African rand"], KRW: ["South Korean won", "South Korean won"],
  JPY: ["Japanese yen", "Japanese yen"], MMK: ["Myanmar kyat", "Myanmar kyats"],
};
// По-русски — имя ЦБ, по-английски — из SAID_EN; незнакомая валюта — с именем ЦБ.
const nameOf = (rate) => (english() ? SAID_EN[rate.code]?.[0] ?? rate.name : rate.name);

function words(text) {
  return String(text ?? "")
    .toLowerCase()
    .replace(/ё/g, "е")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
    .split(" ")
    .filter(Boolean);
}

// После основы — только окончание: «доллар|ами», «канадск|ого». Длиннее — другое слово: «сум|асшедшего» — не сум.
const ENDING = 3;

// Строка таблицы для слова или null.
function found(table, word) {
  if (!word) return null;
  return table.find(([stem, , whole]) => (whole ? word === stem : word.startsWith(stem) && word.length - stem.length <= ENDING)) ?? null;
}

// Код валюты в словах: первое её название — с уточнением прямо перед ним или после («канадского доллара», «доллара
// США»), — или код (USD); MAIN — валюта не названа, а спрошено о курсах вообще. Уточнение без названия рядом — не
// валюта: «курс китайского» — null. Код из трёх букв — только из known (коды ЦБ): «the», «how», «are» — не валюта; без
// known код не берётся вовсе.
function codeOf(text, known) {
  const list = words(text);
  let main = false;
  for (let index = 0; index < list.length; index += 1) {
    const named = found(NAMES, list[index]);
    if (!named) {
      const alone = found(QUALIFIERS, list[index]);
      if (alone?.[3]) return alone[1];
      continue;
    }
    const before = found(QUALIFIERS, list[index - 1]);
    if (before) return before[1];
    // После названия: «доллара США», «фунта стерлингов». В «доллара китайского юаня» уточнение — юаня.
    const after = found(QUALIFIERS, list[index + 1]);
    if (after && !found(NAMES, list[index + 2])) return after[1];
    if (named[1] === "MAIN") main = true;
    else return named[1];
  }
  // «try», «cup», «bob» — и коды, и английские слова: в английской фразе (без кириллицы) это слова.
  const latin = !/[а-я]/.test(list.join(" "));
  const code = list.find(
    (word) => word === "rub" || (/^[a-z]{3}$/.test(word) && known?.has(word.toUpperCase()) && !(latin && ENGLISH_WORDS.has(word))),
  );
  if (code) return code === "rub" ? "MAIN" : code.toUpperCase();
  return main ? "MAIN" : null;
}

const ENGLISH_WORDS = new Set(["try", "cup", "bob"]);

// Есть ли в словах кандидат в код: тогда, чтобы его проверить, нужен список ЦБ.
const codeLike = (text) => words(text).some((word) => /^[a-z]{3}$/.test(word));

// Курс ЦБ: из кэша, свежий или — если ЦБ не ответил — вчерашний.
async function daily(timeoutMs) {
  let cached = null;
  try {
    cached = host.kv.get("daily");
  } catch (error) {
    console.warn(`кэш курса не читается: ${error.message}`);
  }
  if (cached && Date.now() - cached.at < TTL_MS) return cached.data;
  let data;
  try {
    const answer = await host.http.fetch(DAILY, { timeoutMs });
    if (!answer.ok) throw new Error(`ответ ${answer.status}`);
    data = await answer.json();
    if (!data?.Valute) throw new Error("в ответе нет курсов");
  } catch (error) {
    if (cached && Date.now() - cached.at < STALE_MS) return cached.data;
    console.warn(`ЦБ: ${error.message}`);
    throw new Error(CBR_DOWN);
  }
  // В кэш — только нужное: значение kv не больше 64 КБ.
  const valute = {};
  for (const [code, one] of Object.entries(data.Valute)) {
    valute[code] = { Nominal: one.Nominal, Name: one.Name, Value: one.Value, Previous: one.Previous };
  }
  const compact = { Date: data.Date, Valute: valute };
  try {
    host.kv.set("daily", { at: Date.now(), data: compact });
  } catch (error) {
    console.warn(`кэш курса не записался: ${error.message}`);
  }
  return compact;
}

function rateOf(data, code) {
  const valute = data?.Valute?.[code];
  if (!valute) return null;
  const nominal = valute.Nominal || 1;
  const value = valute.Value / nominal;
  const previous = valute.Previous / nominal;
  return { code, name: valute.Name, value: Math.round(value * 100) / 100, change: Math.round((value - previous) * 100) / 100 };
}

function rubles(value) {
  const total = Math.round(value * 100);
  const whole = Math.floor(total / 100);
  const kopecks = total % 100;
  if (english()) {
    const said = (count, key) => `${count} ${t(key, { count })}`;
    if (!whole) return said(kopecks, "kopecks");
    return kopecks ? `${said(whole, "rubles")} ${said(kopecks, "kopecks")}` : said(whole, "rubles");
  }
  if (!whole) return `${kopecks} коп.`;
  return kopecks ? `${whole} руб. ${kopecks} коп.` : `${whole} руб.`;
}

// Как курс звучит. Мелкую валюту ЦБ даёт за 10, 100 или 10 000 единиц и называет во множественном числе — так и
// сказано: «100 японских иен — 51 руб.», «10 египетских фунтов — 16 руб. 50 коп.». По-английски — так же:
// «100 Japanese yen: 51 rubles».
function spoken(data, code) {
  const valute = data?.Valute?.[code];
  if (!valute) return null;
  const nominal = valute.Nominal || 1;
  const change = Math.round((valute.Value - valute.Previous) * 100) / 100;
  if (english()) {
    const [one, other] = SAID_EN[code] ?? [code, code];
    const name = nominal > 1 ? `${nominal} ${other}` : one;
    const trend = change > 0 ? t("rose", { amount: rubles(change) }) : change < 0 ? t("fell", { amount: rubles(-change) }) : "";
    return `${name}: ${rubles(valute.Value)}${trend}`;
  }
  const name = nominal > 1 ? `${nominal} ${String(valute.Name).toLowerCase()}` : SAID[code] ?? String(valute.Name).toLowerCase();
  const trend = change > 0 ? `, вырос на ${rubles(change)}` : change < 0 ? `, упал на ${rubles(-change)}` : "";
  return `${name} — ${rubles(valute.Value)}${trend}`;
}

// Фраза: «курс доллара», «курс канадского доллара», «сколько стоит евро», «курсы валют»; «dollar rate», «what's the
// euro rate», «exchange rates». Валюту фразы называют сами, и она читается из всех слов человека (request.text): слот
// {kind} — уточнение перед названием, {rest} — хвост («США», «на сегодня»). currency — валюта словами, когда зовут без
// request. Код из трёх букв («курс usd») проверяется по списку ЦБ — за ним сходить приходится до ответа.
export async function rateSay({ currency, request }) {
  let data = null;
  let code = codeOf(request?.text) ?? codeOf(currency);
  if (!code && (codeLike(request?.text) || codeLike(currency))) {
    try {
      data = await daily(TIMEOUT);
    } catch (error) {
      return said(error);
    }
    const known = new Set(Object.keys(data.Valute ?? {}));
    code = codeOf(request?.text, known) ?? codeOf(currency, known);
  }
  // Валюта не нашлась — так и сказать, а не читать курс наугад.
  if (!code) return currency ? t("unknown", { currency }) : t("which");
  const codes = code === "MAIN" ? MAIN : [code];
  if (!data) {
    try {
      data = await daily(TIMEOUT);
    } catch (error) {
      return said(error);
    }
  }
  const parts = codes.map((one) => spoken(data, one)).filter(Boolean).join("; ");
  // «…коп.» уже кончается точкой.
  return parts ? t("today", { parts, dot: parts.endsWith(".") ? "" : "." }) : t("noRate");
}

// Ошибка ЦБ — на языке дома.
const said = (error) => (error?.message === CBR_DOWN ? t("down") : String(error?.message ?? error));

// Инструмент currency_rates.
export async function currencyRates({ codes }) {
  let data;
  try {
    data = await daily(TIMEOUT);
  } catch (error) {
    return { error: said(error) };
  }
  const wanted = Array.isArray(codes) && codes.length ? codes.map((code) => String(code).toUpperCase()) : MAIN;
  const rates = wanted.map((code) => rateOf(data, code)).filter(Boolean);
  return { date: data.Date, rates: rates.map((rate) => ({ ...rate, name: nameOf(rate) })) };
}

// Виджет на столе пульта.
export async function panelRates() {
  const data = await daily(TIMEOUT);
  return { date: data.Date, rates: MAIN.map((code) => rateOf(data, code)).filter(Boolean) };
}

// 92,50 по-русски, 92.50 по-английски.
const money = (value) => (english() ? Number(value).toFixed(2) : Number(value).toFixed(2).replace(".", ","));

// Карточка на столе пульта (docs/plugins/cards.md): курс ЦБ и изменение к прошлому дню. Рисует пульт.
const MONEY_LOOK = { scene: "sparkles", colors: ["#0b5345", "#138a6b", "#35b98c"] };

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

// День курса: «01.12» по-русски, «Dec 1» по-английски (в QuickJS нет Intl).
function dayOf(date) {
  const [, month, day] = String(date ?? "").slice(0, 10).split("-");
  if (!month || !day) return "";
  return english() ? `${MONTHS[Number(month) - 1] ?? month} ${Number(day)}` : `${day}.${month}`;
}

export async function ratesCard() {
  let data;
  try {
    data = await panelRates();
  } catch (error) {
    return { empty: said(error), look: MONEY_LOOK };
  }
  const day = dayOf(data.date);
  const change = (rate) => ({
    text: rate.change === 0 ? "0" : `${rate.change > 0 ? "+" : "−"}${money(Math.abs(rate.change))}`,
    tone: rate.change > 0 ? "up" : rate.change < 0 ? "down" : "flat",
  });
  const [first, ...rest] = data.rates;
  if (!first) return { empty: host.i18n.t(T, "none"), look: MONEY_LOOK };
  // Первая валюта крупно, остальные строками; вид — изумрудный с искрами (docs/plugins/cards.md, «Вид»).
  return {
    big: `${money(first.value)} ₽`,
    delta: change(first),
    cap: `${nameOf(first)} · ${day ? host.i18n.t(T, "cbrOn", { day }) : host.i18n.t(T, "cbr")}`,
    rows: rest.map((rate) => ({ text: `${rate.code} · ${nameOf(rate)}`, value: `${money(rate.value)} ₽`, delta: change(rate) })),
    look: MONEY_LOOK,
    say: data.rates.map((rate) => t("cardSay", { name: nameOf(rate), value: money(rate.value) })).join("; "),
  };
}
