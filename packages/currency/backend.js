// Exchange rates in the home's currency (docs/plans/radio-and-package-languages.md, B3). Roubles come from the Bank
// of Russia (cbr-xml-daily.ru, its XML as JSON, no key); every other home currency from the ECB's daily reference
// rates (ecb.europa.eu, no key). Voice: «курс доллара», «Dollarkurs», «dolar kuru»; the brain: the currency_rates
// tool; the panel desk: ratesCard. A schedule keeps the rates and the home's country fresh in kv, so a voice call
// (2 s) rarely goes to the network.

const DAILY = "https://www.cbr-xml-daily.ru/daily_json.js";
const ECB = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
const GEOCODE = "https://geocoding-api.open-meteo.com/v1/search";
const TTL_MS = 60 * 60 * 1000;
// A source that does not answer: the last rates serve while they are not older than this.
const STALE_MS = 24 * 60 * 60 * 1000;
// The ECB publishes on working days only: Friday's rates serve the whole weekend.
const ECB_STALE_MS = 4 * 24 * 60 * 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;
// A voice, brain or panel call has 2 s.
const TIMEOUT = 1700;
// A schedule run may wait longer.
const SLOW = 8000;
const MAIN = ["USD", "EUR", "CNY"];

// The words of the home's language. Languages the package has no words for speak English.
const LANGUAGES = ["ru", "en", "de", "es", "fr", "pt", "uk", "tr", "bn", "hi", "id", "tl", "ur", "vi"];
function language() {
  const code = String(host.i18n.locale ?? "ru").toLowerCase().slice(0, 2);
  return LANGUAGES.includes(code) ? code : "en";
}

// A qualifier decides which currency it is: «канадского доллара» is CAD, «египетского фунта» EGP. It counts only
// next to a currency's name: «курс английского языка» is no pound. Alone (alone) only «США» and «стерлингов»: they
// speak of money without a name. whole: only as a whole word.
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
  ["катарск", "QAR"], ["туркменск", "TMT"], ["европейск", "EUR"], ["пакистанск", "PKR"], ["мексиканск", "MXN"],
  ["филиппинск", "PHP"], ["бангладешск", "BDT"],
  // Ukrainian.
  ["американськ", "USD"], ["канадськ", "CAD"], ["австралійськ", "AUD"], ["британськ", "GBP"], ["англійськ", "GBP"],
  ["швейцарськ", "CHF"], ["японськ", "JPY"], ["китайськ", "CNY"], ["турецьк", "TRY"], ["індійськ", "INR"],
  ["пакистанськ", "PKR"], ["польськ", "PLN"], ["білоруськ", "BYN"], ["казахстанськ", "KZT"],
  // English: Russian words never meet them. Mostly whole words: English endings are short.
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
  ["turkmen", "TMT"], ["turkmenistani", "TMT"], ["european", "EUR"], ["pakistani", "PKR", true],
  ["mexican", "MXN", true], ["philippine", "PHP", true], ["filipino", "PHP", true], ["bangladeshi", "BDT", true],
  ["malaysian", "MYR", true], ["israeli", "ILS", true], ["hong", "HKD", true],
  // German, Spanish, French, Portuguese.
  ["amerikanisch", "USD"], ["kanadisch", "CAD"], ["australisch", "AUD"], ["britisch", "GBP"], ["englisch", "GBP"],
  ["schweizer", "CHF", true], ["japanisch", "JPY"], ["chinesisch", "CNY"], ["türkisch", "TRY"], ["indisch", "INR"],
  ["pakistanisch", "PKR"], ["mexikanisch", "MXN"], ["philippinisch", "PHP"], ["polnisch", "PLN"],
  ["estadounidense", "USD"], ["americano", "USD"], ["canadiense", "CAD"], ["australiano", "AUD"], ["británic", "GBP"],
  ["esterlina", "GBP", false, true], ["suizo", "CHF"], ["japonés", "JPY"], ["chino", "CNY"], ["turca", "TRY"],
  ["mexicano", "MXN"], ["filipino", "PHP"], ["pakistaní", "PKR"],
  ["américain", "USD"], ["canadien", "CAD"], ["australien", "AUD"], ["britannique", "GBP"], ["suisse", "CHF"],
  ["japonais", "JPY"], ["chinois", "CNY"], ["turque", "TRY"], ["mexicain", "MXN"], ["philippin", "PHP"],
  ["indienne", "INR"], ["pakistanais", "PKR"],
  ["canadense", "CAD"], ["britânic", "GBP"], ["suíço", "CHF"], ["japonês", "JPY"], ["chinês", "CNY"],
  ["indiana", "INR"], ["paquistanes", "PKR"],
  // Turkish, Indonesian, Filipino, Vietnamese: the country's name stands by the currency.
  ["amerikan", "USD"], ["abd", "USD", true], ["kanada", "CAD"], ["avustralya", "AUD"], ["ingiliz", "GBP"],
  ["isviçre", "CHF"], ["japon", "JPY"], ["çin", "CNY", true], ["hindistan", "INR"], ["pakistan", "PKR"],
  ["meksika", "MXN"], ["filipin", "PHP"], ["amerika", "USD"], ["as", "USD", true], ["australia", "AUD"],
  ["singapura", "SGD"], ["inggris", "GBP"], ["jepang", "JPY"], ["tiongkok", "CNY"], ["china", "CNY", true],
  ["india", "INR", true], ["meksiko", "MXN"], ["filipina", "PHP"], ["mỹ", "USD", true], ["canada", "CAD", true],
  ["úc", "AUD", true], ["anh", "GBP", true], ["nhật", "JPY", true],
  // Hindi, Bengali, Urdu.
  ["अमेरिकी", "USD"], ["कनाडाई", "CAD"], ["ऑस्ट्रेलियाई", "AUD"], ["ब्रिटिश", "GBP"], ["भारतीय", "INR"],
  ["पाकिस्तानी", "PKR"], ["মার্কিন", "USD"], ["কানাডীয়", "CAD"], ["কানাডিয়ান", "CAD"],
  ["ব্রিটিশ", "GBP"], ["ভারতীয়", "INR"], ["পাকিস্তানি", "PKR"], ["امریکی", "USD"], ["کینیڈین", "CAD"],
  ["آسٹریلوی", "AUD"], ["برطانوی", "GBP"], ["بھارتی", "INR"], ["ہندوستانی", "INR"], ["پاکستانی", "PKR"],
];
// How people name a currency by voice: a stem → code, when there is no qualifier. MAIN: no currency named, rates in
// general. RUBLE: rates in general in a rouble home, the rouble elsewhere. PESO and RUPEE are families: which peso or rupee it is depends on the home (resolve). whole: only the
// whole word, so «europe» is not the euro and «france» not a franc.
const NAMES = [
  ["доллар", "USD"], ["бакс", "USD"], ["евро", "EUR", true], ["юан", "CNY"], ["фунт", "GBP"], ["иен", "JPY"],
  ["йен", "JPY"], ["франк", "CHF"], ["лир", "TRY"], ["тенге", "KZT", true], ["гривн", "UAH"], ["дирхам", "AED"],
  ["рупи", "RUPEE"], ["вон", "KRW"], ["злот", "PLN"], ["крон", "SEK"], ["драм", "AMD"], ["лари", "GEL", true],
  ["манат", "AZN"], ["сомони", "TJS"], ["сом", "KGS"], ["сум", "UZS"], ["форинт", "HUF"], ["рубл", "RUBLE"],
  ["валют", "MAIN"], ["песо", "PESO", true],
  // Ukrainian.
  ["долар", "USD"], ["євро", "EUR", true], ["єн", "JPY"], ["лір", "TRY"], ["рупі", "RUPEE"], ["злот", "PLN"],
  // English.
  ["dollar", "USD", true], ["dollars", "USD", true], ["buck", "USD", true], ["bucks", "USD", true], ["euro", "EUR", true],
  ["euros", "EUR", true], ["yuan", "CNY", true], ["renminbi", "CNY", true], ["pound", "GBP", true], ["pounds", "GBP", true],
  ["quid", "GBP", true], ["yen", "JPY", true], ["franc", "CHF", true], ["francs", "CHF", true], ["lira", "TRY", true],
  ["lire", "TRY", true], ["liras", "TRY", true], ["tenge", "KZT", true], ["hryvnia", "UAH", true], ["hryvnias", "UAH", true],
  ["dirham", "AED", true], ["dirhams", "AED", true], ["rupee", "RUPEE", true],
  ["rupees", "RUPEE", true], ["rupiah", "IDR", true], ["won", "KRW", true], ["zloty", "PLN", true], ["zlotys", "PLN", true],
  ["zlotych", "PLN", true], ["krona", "SEK", true], ["kronor", "SEK", true], ["krone", "NOK", true], ["kroner", "NOK", true],
  ["koruna", "CZK", true], ["dram", "AMD", true], ["drams", "AMD", true], ["lari", "GEL", true], ["manat", "AZN", true],
  ["manats", "AZN", true], ["somoni", "TJS", true], ["som", "KGS", true], ["soms", "KGS", true], ["forint", "HUF", true],
  ["forints", "HUF", true], ["leu", "RON", true], ["lei", "RON", true], ["lev", "BGN", true], ["leva", "BGN", true],
  ["dinar", "RSD", true], ["dinars", "RSD", true], ["rand", "ZAR", true], ["baht", "THB", true], ["dong", "VND", true],
  ["riyal", "QAR", true], ["riyals", "QAR", true], ["ruble", "RUBLE", true], ["rubles", "RUBLE", true],
  ["rouble", "RUBLE", true], ["roubles", "RUBLE", true], ["currency", "MAIN", true], ["currencies", "MAIN", true],
  ["exchange", "MAIN", true], ["peso", "PESO", true], ["pesos", "PESO", true], ["taka", "BDT", true],
  ["ringgit", "MYR", true], ["shekel", "ILS", true], ["shekels", "ILS", true], ["real", "BRL", true], ["reais", "BRL", true],
  // German (compounds such as «Dollarkurs» are split in words()).
  ["pfund", "GBP", true], ["franken", "CHF", true], ["rubel", "RUBLE", true], ["rupie", "RUPEE", true],
  ["rupien", "RUPEE", true], ["wechsel", "MAIN", true], ["devisen", "MAIN", true], ["währung", "MAIN"], ["zł", "PLN", true],
  // Spanish, French, Portuguese.
  ["dólar", "USD"], ["dolar", "USD"], ["libra", "GBP", true], ["libras", "GBP", true], ["yenes", "JPY", true],
  ["yuanes", "CNY", true], ["franco", "CHF", true], ["francos", "CHF", true], ["rublo", "RUBLE", true],
  ["rublos", "RUBLE", true], ["rupia", "RUPEE", true], ["rupias", "RUPEE", true], ["reales", "BRL", true],
  ["cambio", "MAIN", true], ["câmbio", "MAIN", true], ["divisas", "MAIN", true], ["monedas", "MAIN", true],
  ["moedas", "MAIN", true], ["livre", "GBP", true], ["livres", "GBP", true], ["yens", "JPY", true],
  ["yuans", "CNY", true], ["roupie", "RUPEE", true], ["roupies", "RUPEE", true], ["change", "MAIN", true],
  ["devises", "MAIN", true], ["iene", "JPY", true], ["ienes", "JPY", true], ["réal", "BRL", true],
  // Turkish (suffixes: «doları», «euronun», «sterlinin»).
  ["avro", "EUR"], ["euro", "EUR"], ["sterlin", "GBP"], ["frank", "CHF"], ["frang", "CHF"], ["lira", "TRY"],
  ["ruble", "RUBLE"], ["rupi", "RUPEE"], ["döviz", "MAIN"], ["kurlar", "MAIN"], ["yuan", "CNY"],
  // Indonesian, Filipino.
  ["rupiah", "IDR"], ["valas", "MAIN", true], ["dolyar", "USD"], ["piso", "PESO", true], ["palitan", "MAIN", true],
  // Vietnamese (multi-word names are joined in words()).
  ["đôla", "USD", true], ["đô", "USD", true], ["ơrô", "EUR", true], ["bảng", "GBP", true], ["yên", "JPY", true],
  ["nhândântệ", "CNY", true], ["tệ", "CNY", true], ["rúp", "RUBLE", true], ["bạt", "THB", true], ["ngoạitệ", "MAIN", true],
  ["đồng", "VND", true],
  // Hindi.
  ["डॉलर", "USD"], ["डालर", "USD"], ["यूरो", "EUR"], ["पाउंड", "GBP"], ["येन", "JPY"], ["युआन", "CNY"], ["रुप", "RUPEE"],
  ["फ्रैंक", "CHF"], ["रूबल", "RUBLE"], ["टका", "BDT"], ["दिरहम", "AED"], ["मुद्रा", "MAIN"],
  // Bengali.
  ["ডলার", "USD"], ["ইউরো", "EUR"], ["পাউন্ড", "GBP"], ["ইয়েন", "JPY"], ["ইউয়ান", "CNY"], ["রুপি", "RUPEE"],
  ["টাকা", "BDT"], ["দিরহাম", "AED"], ["রুবল", "RUBLE"], ["মুদ্রা", "MAIN"],
  // Urdu.
  ["ڈالر", "USD"], ["یورو", "EUR"], ["پاؤنڈ", "GBP"], ["ین", "JPY", true], ["یوآن", "CNY"], ["روپ", "RUPEE"],
  ["ٹکا", "BDT"], ["درہم", "AED"], ["روبل", "RUBLE"], ["کرنسی", "MAIN"],
];
const SAID = {
  USD: "доллар", EUR: "евро", CNY: "юань", GBP: "фунт", CHF: "франк", BYN: "белорусский рубль", AED: "дирхам",
  CAD: "канадский доллар", AUD: "австралийский доллар", SGD: "сингапурский доллар", HKD: "гонконгский доллар",
};

// Which peso or rupee: the home's own when it is one, else the language's.
const FAMILIES = {
  PESO: { members: ["MXN", "PHP", "ARS", "COP", "CLP", "UYU", "DOP", "CUP"], by: { tl: "PHP" }, else: "MXN" },
  RUPEE: { members: ["INR", "PKR", "LKR", "NPR"], by: { ur: "PKR" }, else: "INR" },
};

const CBR_DOWN = "ЦБ сейчас не отвечает — курс не узнать. Попробуйте чуть позже.";
const ECB_DOWN = "ECB down";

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
    cardSay: "{name}: {value} {unit}",
    line: "{name} — {value} {unit}{trend}",
    rose: ", вырос на {amount}",
    fell: ", упал на {amount}",
    ecbRates: "Курс ЕЦБ на {date}: {parts}.",
    cbrRates: "Курс ЦБ России на {date}: {parts}.",
    ecbDown: "ЕЦБ сейчас не отвечает, курс не узнать. Попробуйте чуть позже.",
    noBase: "У ЕЦБ нет курса для валюты дома ({base}).",
    noRateEcb: "У ЕЦБ нет курса этой валюты ({name}).",
    noneEcb: "ЕЦБ не дал курсов.",
    ecb: "ЕЦБ",
    ecbOn: "ЕЦБ на {day}",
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
    cardSay: "{name}: {value} {unit}",
    rubles: { one: "ruble", other: "rubles" },
    kopecks: { one: "kopeck", other: "kopecks" },
    rose: ", up {amount}",
    fell: ", down {amount}",
    line: "{name}: {value} {unit}{trend}",
    ecbRates: "ECB rates for {date}: {parts}.",
    cbrRates: "Bank of Russia rates for {date}: {parts}.",
    ecbDown: "The ECB isn't responding, so no rates right now. Try again a little later.",
    noBase: "The ECB publishes no rate for this home's currency ({base}).",
    noRateEcb: "The ECB has no rate for this currency ({name}).",
    noneEcb: "The ECB returned no rates.",
    ecb: "ECB",
    ecbOn: "ECB, {day}",
  },
  de: {
    down: "Die Bank von Russland antwortet gerade nicht, deshalb gibt es keine Kurse. Bitte etwas später noch einmal versuchen.",
    none: "Die Bank von Russland hat keine Kurse geliefert.",
    cbr: "Bank von Russland",
    cbrOn: "Bank von Russland, {day}",
    unknown: "Die Währung „{currency}“ kenne ich nicht.",
    which: "Ich habe nicht verstanden, welche Währung gemeint ist.",
    noRate: "Für diese Währung hat die Bank von Russland keinen Kurs.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", gestiegen um {amount}",
    fell: ", gefallen um {amount}",
    ecbRates: "Kurse der EZB vom {date}: {parts}.",
    cbrRates: "Kurse der Bank von Russland vom {date}: {parts}.",
    ecbDown: "Die EZB antwortet gerade nicht, deshalb gibt es keine Kurse. Bitte etwas später noch einmal versuchen.",
    noBase: "Für die Währung dieses Zuhauses ({base}) veröffentlicht die EZB keinen Kurs.",
    noRateEcb: "Für diese Währung ({name}) hat die EZB keinen Kurs.",
    noneEcb: "Die EZB hat keine Kurse geliefert.",
    ecb: "EZB",
    ecbOn: "EZB, {day}",
  },
  es: {
    down: "El Banco de Rusia no responde ahora, así que no hay tipos de cambio. Inténtalo un poco más tarde.",
    none: "El Banco de Rusia no dio tipos de cambio.",
    cbr: "Banco de Rusia",
    cbrOn: "Banco de Rusia, {day}",
    unknown: "No conozco la moneda «{currency}».",
    which: "No entendí de qué moneda hablas.",
    noRate: "El Banco de Rusia no tiene tipo de cambio para esa moneda.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", sube {amount}",
    fell: ", baja {amount}",
    ecbRates: "Tipos de cambio del BCE del {date}: {parts}.",
    cbrRates: "Tipos de cambio del Banco de Rusia del {date}: {parts}.",
    ecbDown: "El BCE no responde ahora, así que no hay tipos de cambio. Inténtalo un poco más tarde.",
    noBase: "El BCE no publica tipo de cambio para la moneda de esta casa ({base}).",
    noRateEcb: "El BCE no tiene tipo de cambio para esta moneda ({name}).",
    noneEcb: "El BCE no dio tipos de cambio.",
    ecb: "BCE",
    ecbOn: "BCE, {day}",
  },
  fr: {
    down: "La Banque de Russie ne répond pas pour le moment, donc pas de cours. Réessayez un peu plus tard.",
    none: "La Banque de Russie n'a donné aucun cours.",
    cbr: "Banque de Russie",
    cbrOn: "Banque de Russie, {day}",
    unknown: "Je ne connais pas la monnaie « {currency} ».",
    which: "Je n'ai pas compris de quelle monnaie il s'agit.",
    noRate: "La Banque de Russie n'a pas de cours pour cette monnaie.",
    cardSay: "{name} : {value} {unit}",
    line: "{name} : {value} {unit}{trend}",
    rose: ", en hausse de {amount}",
    fell: ", en baisse de {amount}",
    ecbRates: "Cours de la BCE du {date} : {parts}.",
    cbrRates: "Cours de la Banque de Russie du {date} : {parts}.",
    ecbDown: "La BCE ne répond pas pour le moment, donc pas de cours. Réessayez un peu plus tard.",
    noBase: "La BCE ne publie pas de cours pour la monnaie de ce foyer ({base}).",
    noRateEcb: "La BCE n'a pas de cours pour cette monnaie ({name}).",
    noneEcb: "La BCE n'a donné aucun cours.",
    ecb: "BCE",
    ecbOn: "BCE, {day}",
  },
  pt: {
    down: "O Banco da Rússia não está respondendo agora, então não há cotações. Tente de novo daqui a pouco.",
    none: "O Banco da Rússia não deu cotações.",
    cbr: "Banco da Rússia",
    cbrOn: "Banco da Rússia, {day}",
    unknown: "Não conheço a moeda “{currency}”.",
    which: "Não entendi de qual moeda você está falando.",
    noRate: "O Banco da Rússia não tem cotação para essa moeda.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", subiu {amount}",
    fell: ", caiu {amount}",
    ecbRates: "Cotações do BCE de {date}: {parts}.",
    cbrRates: "Cotações do Banco da Rússia de {date}: {parts}.",
    ecbDown: "O BCE não está respondendo agora, então não há cotações. Tente de novo daqui a pouco.",
    noBase: "O BCE não publica cotação para a moeda desta casa ({base}).",
    noRateEcb: "O BCE não tem cotação para esta moeda ({name}).",
    noneEcb: "O BCE não deu cotações.",
    ecb: "BCE",
    ecbOn: "BCE, {day}",
  },
  uk: {
    down: "ЦБ Росії зараз не відповідає, курс не дізнатися. Спробуйте трохи пізніше.",
    none: "ЦБ Росії не дав курсів.",
    cbr: "ЦБ Росії",
    cbrOn: "ЦБ Росії на {day}",
    unknown: "Не знаю такої валюти: «{currency}».",
    which: "Не зрозуміла, курс якої валюти потрібен.",
    noRate: "ЦБ Росії не надіслав курс цієї валюти.",
    cardSay: "{name}: {value} {unit}",
    line: "{name} — {value} {unit}{trend}",
    rose: ", зріс на {amount}",
    fell: ", впав на {amount}",
    ecbRates: "Курс ЄЦБ на {date}: {parts}.",
    cbrRates: "Курс ЦБ Росії на {date}: {parts}.",
    ecbDown: "ЄЦБ зараз не відповідає, курс не дізнатися. Спробуйте трохи пізніше.",
    noBase: "ЄЦБ не публікує курсу для валюти дому ({base}).",
    noRateEcb: "У ЄЦБ немає курсу цієї валюти ({name}).",
    noneEcb: "ЄЦБ не дав курсів.",
    ecb: "ЄЦБ",
    ecbOn: "ЄЦБ на {day}",
  },
  tr: {
    down: "Rusya Merkez Bankası şu an yanıt vermiyor, kurlar alınamadı. Biraz sonra tekrar deneyin.",
    none: "Rusya Merkez Bankası kur vermedi.",
    cbr: "Rusya MB",
    cbrOn: "Rusya MB, {day}",
    unknown: "“{currency}” diye bir para birimi bilmiyorum.",
    which: "Hangi para biriminin kurunu istediğinizi anlayamadım.",
    noRate: "Rusya Merkez Bankası'nda bu para biriminin kuru yok.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", {amount} yükseldi",
    fell: ", {amount} düştü",
    ecbRates: "ECB'nin {date} tarihli kurları: {parts}.",
    cbrRates: "Rusya Merkez Bankası'nın {date} tarihli kurları: {parts}.",
    ecbDown: "ECB şu an yanıt vermiyor, kurlar alınamadı. Biraz sonra tekrar deneyin.",
    noBase: "ECB bu evin para birimi ({base}) için kur yayınlamıyor.",
    noRateEcb: "ECB'de bu para biriminin ({name}) kuru yok.",
    noneEcb: "ECB kur vermedi.",
    ecb: "ECB",
    ecbOn: "ECB, {day}",
  },
  bn: {
    down: "রাশিয়ার কেন্দ্রীয় ব্যাংক এখন সাড়া দিচ্ছে না, তাই রেট পাওয়া যাচ্ছে না। একটু পরে আবার চেষ্টা করুন।",
    none: "রাশিয়ার কেন্দ্রীয় ব্যাংক কোনো রেট দেয়নি।",
    cbr: "রাশিয়ার কেন্দ্রীয় ব্যাংক",
    cbrOn: "রাশিয়ার কেন্দ্রীয় ব্যাংক, {day}",
    unknown: "“{currency}” নামে কোনো মুদ্রা আমি চিনি না।",
    which: "কোন মুদ্রার রেট চান, বুঝতে পারিনি।",
    noRate: "এই মুদ্রার জন্য রাশিয়ার কেন্দ্রীয় ব্যাংকের কোনো রেট নেই।",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", {amount} বেড়েছে",
    fell: ", {amount} কমেছে",
    ecbRates: "{date} তারিখের ইসিবি রেট: {parts}।",
    cbrRates: "{date} তারিখের রাশিয়ার কেন্দ্রীয় ব্যাংকের রেট: {parts}।",
    ecbDown: "ইসিবি এখন সাড়া দিচ্ছে না, তাই রেট পাওয়া যাচ্ছে না। একটু পরে আবার চেষ্টা করুন।",
    noBase: "এই বাড়ির মুদ্রার ({base}) জন্য ইসিবি কোনো রেট প্রকাশ করে না।",
    noRateEcb: "এই মুদ্রার ({name}) জন্য ইসিবির কোনো রেট নেই।",
    noneEcb: "ইসিবি কোনো রেট দেয়নি।",
    ecb: "ইসিবি",
    ecbOn: "ইসিবি, {day}",
  },
  hi: {
    down: "बैंक ऑफ़ रशिया अभी जवाब नहीं दे रहा, इसलिए रेट नहीं मिल रहे। थोड़ी देर बाद फिर कोशिश करें।",
    none: "बैंक ऑफ़ रशिया ने कोई रेट नहीं दिया।",
    cbr: "बैंक ऑफ़ रशिया",
    cbrOn: "बैंक ऑफ़ रशिया, {day}",
    unknown: "“{currency}” नाम की कोई मुद्रा मुझे नहीं पता।",
    which: "समझ नहीं आया कि किस मुद्रा का रेट चाहिए।",
    noRate: "बैंक ऑफ़ रशिया के पास इस मुद्रा का रेट नहीं है।",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", {amount} बढ़ा",
    fell: ", {amount} घटा",
    ecbRates: "{date} के ईसीबी रेट: {parts}।",
    cbrRates: "{date} के बैंक ऑफ़ रशिया रेट: {parts}।",
    ecbDown: "ईसीबी अभी जवाब नहीं दे रहा, इसलिए रेट नहीं मिल रहे। थोड़ी देर बाद फिर कोशिश करें।",
    noBase: "ईसीबी इस घर की मुद्रा ({base}) का रेट जारी नहीं करता।",
    noRateEcb: "ईसीबी के पास इस मुद्रा ({name}) का रेट नहीं है।",
    noneEcb: "ईसीबी ने कोई रेट नहीं दिया।",
    ecb: "ईसीबी",
    ecbOn: "ईसीबी, {day}",
  },
  id: {
    down: "Bank Sentral Rusia sedang tidak merespons, jadi kurs belum bisa didapat. Coba lagi sebentar lagi.",
    none: "Bank Sentral Rusia tidak memberi kurs.",
    cbr: "Bank Sentral Rusia",
    cbrOn: "Bank Sentral Rusia, {day}",
    unknown: "Saya tidak kenal mata uang “{currency}”.",
    which: "Saya tidak menangkap mata uang mana yang dimaksud.",
    noRate: "Bank Sentral Rusia tidak punya kurs untuk mata uang itu.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", naik {amount}",
    fell: ", turun {amount}",
    ecbRates: "Kurs ECB tanggal {date}: {parts}.",
    cbrRates: "Kurs Bank Sentral Rusia tanggal {date}: {parts}.",
    ecbDown: "ECB sedang tidak merespons, jadi kurs belum bisa didapat. Coba lagi sebentar lagi.",
    noBase: "ECB tidak menerbitkan kurs untuk mata uang rumah ini ({base}).",
    noRateEcb: "ECB tidak punya kurs untuk mata uang ini ({name}).",
    noneEcb: "ECB tidak memberi kurs.",
    ecb: "ECB",
    ecbOn: "ECB, {day}",
  },
  tl: {
    down: "Hindi sumasagot ang Bangko Sentral ng Russia ngayon, kaya walang palitan. Subukan ulit mamaya.",
    none: "Walang ibinigay na palitan ang Bangko Sentral ng Russia.",
    cbr: "Bangko Sentral ng Russia",
    cbrOn: "Bangko Sentral ng Russia, {day}",
    unknown: "Hindi ko kilala ang perang “{currency}”.",
    which: "Hindi ko nakuha kung aling pera ang tinutukoy mo.",
    noRate: "Walang palitan ang Bangko Sentral ng Russia para sa perang iyan.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", tumaas ng {amount}",
    fell: ", bumaba ng {amount}",
    ecbRates: "Palitan ng ECB noong {date}: {parts}.",
    cbrRates: "Palitan ng Bangko Sentral ng Russia noong {date}: {parts}.",
    ecbDown: "Hindi sumasagot ang ECB ngayon, kaya walang palitan. Subukan ulit mamaya.",
    noBase: "Walang palitan ang ECB para sa pera ng bahay na ito ({base}).",
    noRateEcb: "Walang palitan ang ECB para sa perang ito ({name}).",
    noneEcb: "Walang ibinigay na palitan ang ECB.",
    ecb: "ECB",
    ecbOn: "ECB, {day}",
  },
  ur: {
    down: "بینک آف رشیا ابھی جواب نہیں دے رہا، اس لیے ریٹ نہیں مل رہے۔ تھوڑی دیر بعد دوبارہ کوشش کریں۔",
    none: "بینک آف رشیا نے کوئی ریٹ نہیں دیا۔",
    cbr: "بینک آف رشیا",
    cbrOn: "بینک آف رشیا، {day}",
    unknown: "“{currency}” نام کی کوئی کرنسی مجھے معلوم نہیں۔",
    which: "سمجھ نہیں آیا کہ کس کرنسی کا ریٹ چاہیے۔",
    noRate: "بینک آف رشیا کے پاس اس کرنسی کا ریٹ نہیں ہے۔",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: "، {amount} اضافہ",
    fell: "، {amount} کمی",
    ecbRates: "{date} کے ای سی بی ریٹ: {parts}۔",
    cbrRates: "{date} کے بینک آف رشیا ریٹ: {parts}۔",
    ecbDown: "ای سی بی ابھی جواب نہیں دے رہا، اس لیے ریٹ نہیں مل رہے۔ تھوڑی دیر بعد دوبارہ کوشش کریں۔",
    noBase: "ای سی بی اس گھر کی کرنسی ({base}) کا ریٹ جاری نہیں کرتا۔",
    noRateEcb: "ای سی بی کے پاس اس کرنسی ({name}) کا ریٹ نہیں ہے۔",
    noneEcb: "ای سی بی نے کوئی ریٹ نہیں دیا۔",
    ecb: "ای سی بی",
    ecbOn: "ای سی بی، {day}",
  },
  vi: {
    down: "Ngân hàng Trung ương Nga hiện không phản hồi nên chưa có tỷ giá. Bạn thử lại sau một chút nhé.",
    none: "Ngân hàng Trung ương Nga không đưa ra tỷ giá.",
    cbr: "NHTW Nga",
    cbrOn: "NHTW Nga, {day}",
    unknown: "Tôi không biết loại tiền “{currency}”.",
    which: "Tôi chưa nghe rõ bạn hỏi tỷ giá loại tiền nào.",
    noRate: "Ngân hàng Trung ương Nga không có tỷ giá cho loại tiền đó.",
    cardSay: "{name}: {value} {unit}",
    line: "{name}: {value} {unit}{trend}",
    rose: ", tăng {amount}",
    fell: ", giảm {amount}",
    ecbRates: "Tỷ giá ECB ngày {date}: {parts}.",
    cbrRates: "Tỷ giá Ngân hàng Trung ương Nga ngày {date}: {parts}.",
    ecbDown: "ECB hiện không phản hồi nên chưa có tỷ giá. Bạn thử lại sau một chút nhé.",
    noBase: "ECB không công bố tỷ giá cho tiền tệ của nhà này ({base}).",
    noRateEcb: "ECB không có tỷ giá cho loại tiền này ({name}).",
    noneEcb: "ECB không đưa ra tỷ giá.",
    ecb: "ECB",
    ecbOn: "ECB, {day}",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);
// The Bank of Russia's own Russian and English answers (unchanged): a home without a Russian dictionary speaks English.
const english = () => host.i18n.pick({ ru: false, en: true });

// Currencies in English: [one, several]. The Bank of Russia names them only in Russian; the ECB names none.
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
  MXN: ["Mexican peso", "Mexican pesos"], PHP: ["Philippine peso", "Philippine pesos"], PKR: ["Pakistani rupee", "Pakistani rupees"],
  ILS: ["Israeli shekel", "Israeli shekels"], ISK: ["Icelandic krona", "Icelandic kronur"], MYR: ["Malaysian ringgit", "Malaysian ringgit"],
  RUB: ["Russian ruble", "Russian rubles"], ARS: ["Argentine peso", "Argentine pesos"], COP: ["Colombian peso", "Colombian pesos"],
  CLP: ["Chilean peso", "Chilean pesos"], LKR: ["Sri Lankan rupee", "Sri Lankan rupees"], NPR: ["Nepalese rupee", "Nepalese rupees"],
};

// Currency names in the other languages, as said after a number: "one|other" or, in Russian and Ukrainian,
// "one|few|many"; one form — the word does not change. English comes from SAID_EN. A home's own currency is named
// the short way its people say it («lira», «টাকা», «piso»).
const SAY = {
  USD: { ru: "доллар|доллара|долларов", de: "US-Dollar", es: "dólar|dólares", fr: "dollar|dollars", pt: "dólar|dólares", uk: "долар|долари|доларів|долара", tr: "dolar", bn: "ডলার", hi: "डॉलर", id: "dolar AS", tl: "dolyar", ur: "ڈالر", vi: "đô la Mỹ" },
  EUR: { ru: "евро", de: "Euro", es: "euro|euros", fr: "euro|euros", pt: "euro|euros", uk: "євро", tr: "euro", bn: "ইউরো", hi: "यूरो", id: "euro", tl: "euro", ur: "یورو", vi: "euro" },
  GBP: { ru: "фунт стерлингов|фунта стерлингов|фунтов стерлингов", de: "britisches Pfund|britische Pfund", es: "libra esterlina|libras esterlinas", fr: "livre sterling|livres sterling", pt: "libra esterlina|libras esterlinas", uk: "фунт стерлінгів|фунти стерлінгів|фунтів стерлінгів", tr: "İngiliz sterlini", bn: "ব্রিটিশ পাউন্ড", hi: "ब्रिटिश पाउंड", id: "pound sterling", tl: "British pound", ur: "برطانوی پاؤنڈ", vi: "bảng Anh" },
  CNY: { ru: "юань|юаня|юаней", de: "chinesischer Yuan|chinesische Yuan", es: "yuan chino|yuanes chinos", fr: "yuan chinois|yuans chinois", pt: "yuan chinês|yuans chineses", uk: "юань|юані|юанів", tr: "Çin yuanı", bn: "চীনা ইউয়ান", hi: "चीनी युआन", id: "yuan Tiongkok", tl: "Chinese yuan", ur: "چینی یوآن", vi: "nhân dân tệ" },
  JPY: { ru: "японская иена|японские иены|японских иен", de: "japanischer Yen|japanische Yen", es: "yen japonés|yenes japoneses", fr: "yen japonais|yens japonais", pt: "iene japonês|ienes japoneses", uk: "японська єна|японські єни|японських єн", tr: "Japon yeni", bn: "জাপানি ইয়েন", hi: "जापानी येन", id: "yen Jepang", tl: "Japanese yen", ur: "جاپانی ین", vi: "yên Nhật" },
  CHF: { ru: "швейцарский франк|швейцарских франка|швейцарских франков|швейцарского франка", de: "Schweizer Franken", es: "franco suizo|francos suizos", fr: "franc suisse|francs suisses", pt: "franco suíço|francos suíços", uk: "швейцарський франк|швейцарські франки|швейцарських франків", tr: "İsviçre frangı", bn: "সুইস ফ্রাঁ", hi: "स्विस फ़्रैंक", id: "franc Swiss", tl: "Swiss franc", ur: "سوئس فرانک", vi: "franc Thụy Sĩ" },
  RUB: { ru: "рубль|рубля|рублей", de: "russischer Rubel|russische Rubel", es: "rublo ruso|rublos rusos", fr: "rouble russe|roubles russes", pt: "rublo russo|rublos russos", uk: "російський рубль|російські рублі|російських рублів|російського рубля", tr: "Rus rublesi", bn: "রুশ রুবল", hi: "रूसी रूबल", id: "rubel Rusia", tl: "Russian ruble", ur: "روسی روبل", vi: "rúp Nga" },
  UAH: { ru: "гривна|гривны|гривен", de: "ukrainische Hrywnja", es: "grivna ucraniana|grivnas ucranianas", fr: "hryvnia ukrainienne|hryvnias ukrainiennes", pt: "grívnia ucraniana|grívnias ucranianas", uk: "гривня|гривні|гривень", tr: "Ukrayna grivnası", bn: "ইউক্রেনীয় রিভনিয়া", hi: "यूक्रेनी रिव्निया", id: "hryvnia Ukraina", tl: "Ukrainian hryvnia", ur: "یوکرینی ہریونیا", vi: "hryvnia Ukraina" },
  TRY: { ru: "турецкая лира|турецкие лиры|турецких лир", de: "türkische Lira", es: "lira turca|liras turcas", fr: "livre turque|livres turques", pt: "lira turca|liras turcas", uk: "турецька ліра|турецькі ліри|турецьких лір", tr: "lira", bn: "তুর্কি লিরা", hi: "तुर्की लीरा", id: "lira Turki", tl: "Turkish lira", ur: "ترک لیرا", vi: "lira Thổ Nhĩ Kỳ" },
  INR: { ru: "индийская рупия|индийские рупии|индийских рупий", de: "indische Rupie|indische Rupien", es: "rupia india|rupias indias", fr: "roupie indienne|roupies indiennes", pt: "rupia indiana|rupias indianas", uk: "індійська рупія|індійські рупії|індійських рупій", tr: "Hindistan rupisi", bn: "ভারতীয় রুপি", hi: "रुपया|रुपये", id: "rupee India", tl: "Indian rupee", ur: "بھارتی روپیہ|بھارتی روپے", vi: "rupee Ấn Độ" },
  BDT: { ru: "бангладешская така|бангладешские таки|бангладешских так", de: "Bangladesch-Taka", es: "taka bangladesí|takas bangladesíes", fr: "taka bangladais|takas bangladais", pt: "taka bengali|takas bengalis", uk: "бангладеська така|бангладеські таки|бангладеських так", tr: "Bangladeş takası", bn: "টাকা", hi: "बांग्लादेशी टका", id: "taka Bangladesh", tl: "Bangladeshi taka", ur: "بنگلہ دیشی ٹکا", vi: "taka Bangladesh" },
  PKR: { ru: "пакистанская рупия|пакистанские рупии|пакистанских рупий", de: "pakistanische Rupie|pakistanische Rupien", es: "rupia pakistaní|rupias pakistaníes", fr: "roupie pakistanaise|roupies pakistanaises", pt: "rupia paquistanesa|rupias paquistanesas", uk: "пакистанська рупія|пакистанські рупії|пакистанських рупій", tr: "Pakistan rupisi", bn: "পাকিস্তানি রুপি", hi: "पाकिस्तानी रुपया|पाकिस्तानी रुपये", id: "rupee Pakistan", tl: "Pakistani rupee", ur: "روپیہ|روپے", vi: "rupee Pakistan" },
  IDR: { ru: "индонезийская рупия|индонезийские рупии|индонезийских рупий", de: "indonesische Rupiah", es: "rupia indonesia|rupias indonesias", fr: "roupie indonésienne|roupies indonésiennes", pt: "rupia indonésia|rupias indonésias", uk: "індонезійська рупія|індонезійські рупії|індонезійських рупій", tr: "Endonezya rupisi", bn: "ইন্দোনেশীয় রুপিয়া", hi: "इंडोनेशियाई रुपिया", id: "rupiah", tl: "Indonesian rupiah", ur: "انڈونیشیائی روپیہ", vi: "rupiah Indonesia" },
  PHP: { ru: "филиппинское песо", de: "philippinischer Peso|philippinische Peso", es: "peso filipino|pesos filipinos", fr: "peso philippin|pesos philippins", pt: "peso filipino|pesos filipinos", uk: "філіппінське песо", tr: "Filipin pesosu", bn: "ফিলিপাইন পেসো", hi: "फ़िलीपीनी पेसो", id: "peso Filipina", tl: "piso", ur: "فلپائنی پیسو", vi: "peso Philippines" },
  VND: { ru: "вьетнамский донг|вьетнамских донга|вьетнамских донгов", de: "vietnamesischer Dong|vietnamesische Dong", es: "dong vietnamita|dongs vietnamitas", fr: "dong vietnamien|dongs vietnamiens", pt: "dong vietnamita|dongs vietnamitas", uk: "вʼєтнамський донг|вʼєтнамські донги|вʼєтнамських донгів", tr: "Vietnam dongu", bn: "ভিয়েতনামি ডং", hi: "वियतनामी डोंग", id: "dong Vietnam", tl: "Vietnamese dong", ur: "ویتنامی ڈونگ", vi: "đồng" },
  BRL: { ru: "бразильский реал|бразильских реала|бразильских реалов", de: "brasilianischer Real|brasilianische Real", es: "real brasileño|reales brasileños", fr: "réal brésilien|réals brésiliens", pt: "real|reais", uk: "бразильський реал|бразильські реали|бразильських реалів", tr: "Brezilya reali", bn: "ব্রাজিলীয় রিয়াল", hi: "ब्राज़ीली रियल", id: "real Brasil", tl: "Brazilian real", ur: "برازیلی ریال", vi: "real Brazil" },
  MXN: { ru: "мексиканское песо", de: "mexikanischer Peso|mexikanische Peso", es: "peso mexicano|pesos mexicanos", fr: "peso mexicain|pesos mexicains", pt: "peso mexicano|pesos mexicanos", uk: "мексиканське песо", tr: "Meksika pesosu", bn: "মেক্সিকান পেসো", hi: "मैक्सिकन पेसो", id: "peso Meksiko", tl: "Mexican peso", ur: "میکسیکن پیسو", vi: "peso Mexico" },
  PLN: { ru: "польский злотый|польских злотых|польских злотых", de: "polnischer Złoty|polnische Złoty", es: "esloti polaco|eslotis polacos", fr: "złoty polonais|złotys polonais", pt: "złoty polonês|złotys poloneses", uk: "польський злотий|польські злоті|польських злотих|польського злотого", tr: "Polonya zlotisi", bn: "পোলিশ জ্লোটি", hi: "पोलिश ज़्लॉटी", id: "zloty Polandia", tl: "Polish zloty", ur: "پولش زلوٹی", vi: "zloty Ba Lan" },
  KZT: { ru: "тенге", de: "kasachischer Tenge|kasachische Tenge", es: "tenge kazajo|tenges kazajos", fr: "tenge kazakh|tenges kazakhs", pt: "tenge cazaque|tenges cazaques", uk: "казахстанський теньге|казахстанські теньге|казахстанських теньге", tr: "Kazakistan tengesi", bn: "কাজাখ টেঙ্গে", hi: "कज़ाख़ तेंगे", id: "tenge Kazakhstan", tl: "Kazakh tenge", ur: "قازق تنگے", vi: "tenge Kazakhstan" },
  BYN: { ru: "белорусский рубль|белорусских рубля|белорусских рублей", de: "belarussischer Rubel|belarussische Rubel", es: "rublo bielorruso|rublos bielorrusos", fr: "rouble biélorusse|roubles biélorusses", pt: "rublo bielorrusso|rublos bielorrussos", uk: "білоруський рубль|білоруські рублі|білоруських рублів", tr: "Belarus rublesi", bn: "বেলারুশীয় রুবল", hi: "बेलारूसी रूबल", id: "rubel Belarus", tl: "Belarusian ruble", ur: "بیلاروسی روبل", vi: "rúp Belarus" },
  AED: { ru: "дирхам ОАЭ|дирхама ОАЭ|дирхамов ОАЭ", de: "VAE-Dirham", es: "dírham de los EAU|dírhams de los EAU", fr: "dirham des EAU|dirhams des EAU", pt: "dirham dos EAU|dirhams dos EAU", uk: "дирхам ОАЕ|дирхами ОАЕ|дирхамів ОАЕ", tr: "BAE dirhemi", bn: "আমিরাতি দিরহাম", hi: "यूएई दिरहम", id: "dirham UEA", tl: "UAE dirham", ur: "اماراتی درہم", vi: "dirham UAE" },
  THB: { ru: "тайский бат|тайских бата|тайских батов", de: "thailändischer Baht|thailändische Baht", es: "baht tailandés|bahts tailandeses", fr: "baht thaïlandais|bahts thaïlandais", pt: "baht tailandês|bahts tailandeses", uk: "тайський бат|тайські бати|тайських батів", tr: "Tayland bahtı", bn: "থাই বাত", hi: "थाई बाट", id: "baht Thailand", tl: "Thai baht", ur: "تھائی بھات", vi: "baht Thái" },
  KRW: { ru: "южнокорейская вона|южнокорейские воны|южнокорейских вон", de: "südkoreanischer Won|südkoreanische Won", es: "won surcoreano|wones surcoreanos", fr: "won sud-coréen|wons sud-coréens", pt: "won sul-coreano|wons sul-coreanos", uk: "південнокорейська вона|південнокорейські вони|південнокорейських вон", tr: "Güney Kore wonu", bn: "দক্ষিণ কোরিয়ান ওন", hi: "दक्षिण कोरियाई वॉन", id: "won Korea Selatan", tl: "South Korean won", ur: "جنوبی کوریائی وون", vi: "won Hàn Quốc" },
  CAD: { ru: "канадский доллар|канадских доллара|канадских долларов", de: "kanadischer Dollar|kanadische Dollar", es: "dólar canadiense|dólares canadienses", fr: "dollar canadien|dollars canadiens", pt: "dólar canadense|dólares canadenses", uk: "канадський долар|канадські долари|канадських доларів", tr: "Kanada doları", bn: "কানাডীয় ডলার", hi: "कनाडाई डॉलर", id: "dolar Kanada", tl: "Canadian dollar", ur: "کینیڈین ڈالر", vi: "đô la Canada" },
  AUD: { ru: "австралийский доллар|австралийских доллара|австралийских долларов", de: "australischer Dollar|australische Dollar", es: "dólar australiano|dólares australianos", fr: "dollar australien|dollars australiens", pt: "dólar australiano|dólares australianos", uk: "австралійський долар|австралійські долари|австралійських доларів", tr: "Avustralya doları", bn: "অস্ট্রেলীয় ডলার", hi: "ऑस्ट्रेलियाई डॉलर", id: "dolar Australia", tl: "Australian dollar", ur: "آسٹریلوی ڈالر", vi: "đô la Úc" },
};

// The form of a name after a number, by the language's rule. A fraction takes Russian and Ukrainian «few»
// («0,92 гривні») or, when given, a fourth form («1,08 долара»); French and Portuguese «one» below two.
function formOf(lang, n, forms) {
  const parts = String(forms).split("|");
  if (parts.length === 1) return parts[0];
  const whole = Number.isInteger(n);
  if (lang === "ru" || lang === "uk") {
    if (parts.length < 3) return n === 1 ? parts[0] : parts[1];
    if (!whole) return parts[3] ?? parts[1];
    const units = n % 10;
    const tens = n % 100;
    if (units === 1 && tens !== 11) return parts[0];
    if (units >= 2 && units <= 4 && (tens < 12 || tens > 14)) return parts[1];
    return parts[2];
  }
  if (lang === "fr" || lang === "pt") return n < 2 ? parts[0] : parts[parts.length - 1];
  return n === 1 ? parts[0] : parts[parts.length - 1];
}

// A currency's name in the home's language for the number n: its own word, else English, else the code.
function nameIn(code, n = 1, lang = language()) {
  const own = lang === "en" ? null : SAY[code]?.[lang];
  if (own) return formOf(lang, n, own);
  const en = SAID_EN[code];
  if (en) return n === 1 ? en[0] : en[1];
  return code;
}

// The ru and en Bank of Russia names: Russian — the bank's own, English — SAID_EN; others — the table.
function nameOf(rate) {
  const lang = language();
  if (lang === "ru") return rate.name ?? nameIn(rate.code, 1, lang);
  if (lang === "en") return SAID_EN[rate.code]?.[0] ?? rate.name ?? rate.code;
  return nameIn(rate.code, 1, lang);
}

// The home's currency: the setting, else the country's, else the language's. A Russian home keeps roubles unless
// the setting says otherwise: its rates have always been the Bank of Russia's, wherever the home is.
const BY_LANGUAGE = {
  ru: "RUB", en: "USD", uk: "UAH", de: "EUR", fr: "EUR", es: "MXN", pt: "BRL", tr: "TRY", bn: "BDT", hi: "INR",
  id: "IDR", tl: "PHP", ur: "PKR", vi: "VND",
};
const EURO = "AT BE BG HR CY EE FI FR DE GR IE IT LV LT LU MT NL PT SK SI ES AD MC SM VA ME XK".split(" ");
const BY_COUNTRY = {
  US: "USD", EC: "USD", SV: "USD", PA: "USD", PR: "USD", TL: "USD", GB: "GBP", IM: "GBP", JE: "GBP", GG: "GBP",
  CH: "CHF", LI: "CHF", JP: "JPY", CN: "CNY", HK: "HKD", MO: "MOP", TW: "TWD", KR: "KRW", IN: "INR", PK: "PKR",
  BD: "BDT", LK: "LKR", NP: "NPR", ID: "IDR", PH: "PHP", VN: "VND", TH: "THB", MY: "MYR", SG: "SGD", KH: "KHR",
  LA: "LAK", MM: "MMK", RU: "RUB", UA: "UAH", BY: "BYN", KZ: "KZT", UZ: "UZS", KG: "KGS", TJ: "TJS", TM: "TMT",
  AM: "AMD", GE: "GEL", AZ: "AZN", MD: "MDL", TR: "TRY", PL: "PLN", CZ: "CZK", HU: "HUF", RO: "RON", RS: "RSD",
  BA: "BAM", MK: "MKD", AL: "ALL", DK: "DKK", SE: "SEK", NO: "NOK", IS: "ISK", BR: "BRL", MX: "MXN", AR: "ARS",
  CL: "CLP", CO: "COP", PE: "PEN", UY: "UYU", PY: "PYG", BO: "BOB", VE: "VES", CU: "CUP", DO: "DOP", GT: "GTQ",
  CR: "CRC", CA: "CAD", AU: "AUD", NZ: "NZD", ZA: "ZAR", NG: "NGN", KE: "KES", EG: "EGP", MA: "MAD", DZ: "DZD",
  TN: "TND", ET: "ETB", GH: "GHS", AO: "AOA", MZ: "MZN", AE: "AED", SA: "SAR", QA: "QAR", KW: "KWD", BH: "BHD",
  OM: "OMR", IL: "ILS", JO: "JOD", LB: "LBP", IR: "IRR", IQ: "IQD", AF: "AFN", MN: "MNT",
};
for (const country of EURO) BY_COUNTRY[country] = "EUR";

function setting(key) {
  try {
    return String(host.settings.get(key) ?? "").trim();
  } catch {
    return "";
  }
}

// The home's country: the setting, else the one found from the weather city (refreshed by the schedule).
function country() {
  const own = setting("country").toUpperCase();
  if (/^[A-Z]{2}$/.test(own)) return own;
  try {
    return host.kv.get("country")?.code ?? null;
  } catch {
    return null;
  }
}

function homeCurrency() {
  const own = setting("base").toUpperCase();
  if (/^[A-Z]{3}$/.test(own)) return own;
  const lang = language();
  if (lang === "ru") return "RUB";
  return BY_COUNTRY[country()] ?? BY_LANGUAGE[lang] ?? "USD";
}

// The country of the weather city, once a day: Open-Meteo's geocoding gives its country_code. «52.5, 13.4» is no
// name to look up. A Russian home does not need it.
async function refreshCountry() {
  if (language() === "ru" && !setting("base")) return;
  if (/^[A-Za-z]{2}$/.test(setting("country"))) return;
  let cached = null;
  try {
    cached = host.kv.get("country");
  } catch {}
  const place = await host.bus.call("system/home", "weather-place").catch(() => null);
  const name = String(place ?? "").split(",")[0].trim();
  if (cached && cached.place === name && Date.now() - cached.at < DAY_MS) return;
  if (!name || /^-?\d+([.,]\d+)?$/.test(name)) {
    host.kv.set("country", { code: null, place: name, at: Date.now() });
    return;
  }
  const url = `${GEOCODE}?name=${encodeURIComponent(name)}&count=1&language=${language()}&format=json`;
  const answer = await host.http.fetch(url, { timeoutMs: SLOW });
  if (!answer.ok) throw new Error(`geocoding: ${answer.status}`);
  const code = (await answer.json())?.results?.[0]?.country_code ?? null;
  host.kv.set("country", { code: code ? String(code).toUpperCase() : null, place: name, at: Date.now() });
}

function words(text) {
  let plain = String(text ?? "");
  if (typeof plain.normalize === "function") plain = plain.normalize("NFC");
  plain = plain
    .toLowerCase()
    .replace(/ё/g, "е")
    .replace(/i̇/g, "i")
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, " ")
    .trim();
  // Vietnamese names of more than one word are one word here.
  plain = ` ${plain} `
    .replace(/ nhân dân tệ /g, " nhândântệ ")
    .replace(/ ngoại tệ /g, " ngoạitệ ")
    .replace(/ đô la /g, " đôla ")
    .replace(/ ơ rô /g, " ơrô ")
    .trim();
  const list = [];
  for (const word of plain.split(" ").filter(Boolean)) {
    // German compounds: «Dollarkurs», «Wechselkurse» → «dollar», «wechsel».
    const compound = /^(\p{L}{3,}?)(kurs|kurse|kurses|kursen)$/u.exec(word);
    if (compound) list.push(compound[1], compound[2]);
    else list.push(word);
  }
  return list;
}

// After a stem only an ending: «доллар|ами», «канадск|ого». Longer is another word: «сум|асшедшего» is no som.
const ENDING = 3;

// The table's row for a word, or null.
function found(table, word) {
  if (!word) return null;
  return table.find(([stem, , whole]) => (whole ? word === stem : word.startsWith(stem) && word.length - stem.length <= ENDING)) ?? null;
}

// The currency in the words: its first name with a qualifier just before or after it («канадского доллара»,
// «доллара США», «dólar canadiense», «Kanada doları»), or a code (USD); MAIN: no currency named, rates in general.
// A qualifier without a name is no currency. A three-letter code counts only from known (the source's codes).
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
    // After the name: «доллара США». In «доллара китайского юаня» the qualifier is the yuan's.
    const after = found(QUALIFIERS, list[index + 1]);
    if (after && !found(NAMES, list[index + 2])) return after[1];
    if (named[1] === "MAIN") main = true;
    else return named[1];
  }
  // «try», «cup», «bob», «ils» are codes and words: in a phrase without Cyrillic they are words.
  const latin = !/[а-яіїєґ]/.test(list.join(" "));
  const code = list.find(
    (word) => word === "rub" || (/^[a-z]{3}$/.test(word) && known?.has(word.toUpperCase()) && !(latin && COMMON_WORDS.has(word))),
  );
  if (code) return code === "rub" ? "MAIN" : code.toUpperCase();
  return main ? "MAIN" : null;
}

const COMMON_WORDS = new Set(["try", "cup", "bob", "ils"]);

// A candidate for a code in the words: the source's list is needed to check it.
const codeLike = (text) => words(text).some((word) => /^[a-z]{3}$/.test(word));

// A family (peso, rupee) as the home means it; the home's own currency means rates in general.
function resolve(code, base) {
  if (code === "RUBLE") return base === "RUB" ? "MAIN" : "RUB";
  const family = FAMILIES[code];
  let real = code;
  if (family) real = family.members.includes(base) ? base : family.by[language()] ?? family.else;
  return real === base ? "MAIN" : real;
}

// The Bank of Russia's rates: from the cache, fresh or — when the bank does not answer — yesterday's.
async function daily(timeoutMs, maxAgeMs = TTL_MS) {
  let cached = null;
  try {
    cached = host.kv.get("daily");
  } catch (error) {
    console.warn(`rates cache unreadable: ${error.message}`);
  }
  if (cached && Date.now() - cached.at < maxAgeMs) return cached.data;
  let data;
  try {
    const answer = await host.http.fetch(DAILY, { timeoutMs });
    if (!answer.ok) throw new Error(`answer ${answer.status}`);
    data = await answer.json();
    if (!data?.Valute) throw new Error("no rates in the answer");
  } catch (error) {
    if (cached && Date.now() - cached.at < STALE_MS) return cached.data;
    console.warn(`Bank of Russia: ${error.message}`);
    throw new Error(CBR_DOWN);
  }
  // Only what is needed: a kv value is at most 64 KB.
  const valute = {};
  for (const [code, one] of Object.entries(data.Valute)) {
    valute[code] = { Nominal: one.Nominal, Name: one.Name, Value: one.Value, Previous: one.Previous };
  }
  const compact = { Date: data.Date, Valute: valute };
  try {
    host.kv.set("daily", { at: Date.now(), data: compact });
  } catch (error) {
    console.warn(`rates cache not written: ${error.message}`);
  }
  return compact;
}

// The ECB's reference rates: units per euro. The XML has one day; the day before is the one kept from earlier, so
// the change is known from the second day the app sees.
async function ecb(timeoutMs, maxAgeMs = TTL_MS) {
  let cached = null;
  try {
    cached = host.kv.get("ecb");
  } catch {}
  if (cached && Date.now() - cached.at < maxAgeMs) return cached;
  let date;
  const rates = { EUR: 1 };
  try {
    const answer = await host.http.fetch(ECB, { timeoutMs });
    if (!answer.ok) throw new Error(`answer ${answer.status}`);
    const xml = await answer.text();
    date = /time=['"](\d{4}-\d{2}-\d{2})['"]/.exec(xml)?.[1];
    const cube = /currency=['"]([A-Z]{3})['"]\s+rate=['"]([\d.]+)['"]/g;
    let match;
    while ((match = cube.exec(xml))) rates[match[1]] = Number(match[2]);
    if (!date || Object.keys(rates).length < 5) throw new Error("no rates in the answer");
  } catch (error) {
    if (cached && Date.now() - cached.at < ECB_STALE_MS) return cached;
    console.warn(`ECB: ${error.message}`);
    throw new Error(ECB_DOWN);
  }
  const prev = cached && cached.date !== date ? { date: cached.date, rates: cached.rates } : cached?.prev ?? null;
  const fresh = { at: Date.now(), date, rates, prev };
  try {
    host.kv.set("ecb", fresh);
  } catch (error) {
    console.warn(`ECB cache not written: ${error.message}`);
  }
  return fresh;
}

function rateOf(data, code) {
  const valute = data?.Valute?.[code];
  if (!valute) return null;
  const nominal = valute.Nominal || 1;
  const value = valute.Value / nominal;
  const previous = valute.Previous / nominal;
  return { code, name: valute.Name, value: Math.round(value * 100) / 100, change: Math.round((value - previous) * 100) / 100 };
}

// How many digits a value is said with: 19 899 rupiah, 51,21 lira, 0,9242 euro.
const digitsFor = (value) => (Math.abs(value) >= 1000 ? 0 : Math.abs(value) >= 10 ? 2 : 4);

function decimal(value, digits) {
  try {
    const said = host.i18n.decimal(value, digits);
    if (typeof said === "string" && said) return said;
  } catch {}
  return Number(value).toFixed(digits);
}

// A rate in the home's currency: how much `nominal` units of `code` cost in `base`. Small currencies go by 10, 100…
// units, as the Bank of Russia gives them: «100 yen: 0,5734 euro». change — since the day before, or null.
function quoteOf(source, base, code) {
  if (source.kind === "cbr") {
    const valute = source.data?.Valute?.[code];
    if (!valute) return null;
    return { code, name: valute.Name, nominal: valute.Nominal || 1, value: valute.Value, change: valute.Value - valute.Previous };
  }
  const rates = source.data.rates;
  if (!rates[code] || !rates[base]) return null;
  const one = rates[base] / rates[code];
  let nominal = 1;
  while (one * nominal < 0.1 && nominal < 1e6) nominal *= 10;
  const before = source.data.prev?.rates;
  const previous = before?.[code] && before?.[base] ? (before[base] / before[code]) * nominal : null;
  const value = one * nominal;
  return { code, nominal, value, change: previous === null ? null : value - previous };
}

// A rate as said: «US-Dollar: 0,9242 Euro, gestiegen um 0,0012 Euro».
function lineOf(quote, base) {
  const digits = digitsFor(quote.value);
  const shown = Number(quote.value.toFixed(digits));
  const lang = language();
  const name = quote.nominal > 1 ? `${quote.nominal} ${nameIn(quote.code, quote.nominal, lang)}` : nameIn(quote.code, 1, lang);
  const change = quote.change === null ? 0 : Number(quote.change.toFixed(digits));
  const amount = (n) => `${decimal(Math.abs(n), digits)} ${nameIn(base, Math.abs(n), lang)}`;
  const trend = change > 0 ? t("rose", { amount: amount(change) }) : change < 0 ? t("fell", { amount: amount(change) }) : "";
  return t("line", { name, value: decimal(shown, digits), unit: nameIn(base, shown, lang), trend });
}

// The day of the rates, in the home's language: «12 декабря», «December 12», «12. Dezember».
function dayOf(date) {
  const [year, month, day] = String(date ?? "").slice(0, 10).split("-").map(Number);
  if (!year || !month || !day) return "";
  try {
    const said = host.i18n.date(Date.UTC(year, month - 1, day, 12), "UTC");
    if (said) return String(said);
  } catch {}
  return `${String(day).padStart(2, "0")}.${String(month).padStart(2, "0")}`;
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

// The Bank of Russia rate as a Russian or English home has always heard it. Small currencies come by 10, 100 or
// 10 000 units and are named in the plural: «100 японских иен — 51 руб.», «100 Japanese yen: 51 rubles».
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

// The rates in base: the Bank of Russia for roubles, the ECB for the rest.
async function sourceOf(base, timeoutMs, maxAgeMs) {
  if (base === "RUB") {
    const data = await daily(timeoutMs, maxAgeMs);
    return { kind: "cbr", data, date: String(data.Date ?? "").slice(0, 10), known: new Set(Object.keys(data.Valute ?? {})) };
  }
  const data = await ecb(timeoutMs, maxAgeMs);
  return { kind: "ecb", data, date: data.date, known: new Set(Object.keys(data.rates ?? {})) };
}

// The main rates when no currency is named: dollar, euro, yuan in roubles; the big ones besides the home's own.
const mainFor = (base) => (base === "RUB" ? MAIN : ["USD", "EUR", "GBP", "CNY"].filter((code) => code !== base).slice(0, 3));

// A source's failure in the home's language.
const said = (error) =>
  error?.message === CBR_DOWN ? t("down") : error?.message === ECB_DOWN ? t("ecbDown") : String(error?.message ?? error);

// The phrase: «курс доллара», «Dollarkurs», «dolar kuru», «tỷ giá đô la», «exchange rates». The currency is read from
// all the person's words (request.text): {kind} is a qualifier before the name, {rest} the tail («США», «heute»).
// currency: the currency in words, when called without a request. A three-letter code («курс usd») is checked
// against the source's list, which is fetched first.
export async function rateSay({ currency, request }) {
  const base = homeCurrency();
  const lang = language();
  let source = null;
  let code = codeOf(request?.text) ?? codeOf(currency);
  if (!code && (codeLike(request?.text) || codeLike(currency))) {
    try {
      source = await sourceOf(base, TIMEOUT);
    } catch (error) {
      return said(error);
    }
    code = codeOf(request?.text, source.known) ?? codeOf(currency, source.known);
  }
  // No currency found: say so rather than read a rate at random.
  if (!code) return currency ? t("unknown", { currency }) : t("which");
  code = resolve(code, base);
  const codes = code === "MAIN" ? mainFor(base) : [code];
  // A Russian or English home on roubles hears the Bank of Russia as always.
  if (base === "RUB" && (lang === "ru" || lang === "en")) {
    let data = source?.data;
    if (!data) {
      try {
        data = await daily(TIMEOUT);
      } catch (error) {
        return said(error);
      }
    }
    const parts = codes.map((one) => spoken(data, one)).filter(Boolean).join("; ");
    // «…коп.» already ends with a dot.
    return parts ? t("today", { parts, dot: parts.endsWith(".") ? "" : "." }) : t("noRate");
  }
  try {
    source ??= await sourceOf(base, TIMEOUT);
  } catch (error) {
    return said(error);
  }
  const date = dayOf(source.date);
  // The ECB has no rates for this home's currency (hryvnia, dong, taka, Pakistani rupee…): say so, and give the
  // rate against the euro (for the euro itself, against the dollar), which is what the ECB does publish.
  if (source.kind === "ecb" && !source.data.rates[base]) {
    const asked = code === "MAIN" ? ["USD"] : codes;
    const reference = asked[0] === "EUR" ? "USD" : "EUR";
    const parts = asked.map((one) => quoteOf(source, reference, one)).filter(Boolean).map((quote) => lineOf(quote, reference));
    const note = t("noBase", { base: nameIn(base, 1, lang) });
    return parts.length ? `${note} ${t("ecbRates", { date, parts: parts.join("; ") })}` : note;
  }
  const quotes = codes.map((one) => quoteOf(source, base, one)).filter(Boolean);
  if (!quotes.length) {
    if (source.kind === "cbr") return t("noRate");
    return t("noRateEcb", { name: nameIn(codes[0], 1, lang) });
  }
  const parts = quotes.map((quote) => lineOf(quote, base)).join("; ");
  return t(source.kind === "cbr" ? "cbrRates" : "ecbRates", { date, parts });
}

// The currency_rates tool: rates in the home's currency, or in `base` when the caller names one.
export async function currencyRates({ codes, base: asked } = {}) {
  const base = /^[A-Za-z]{3}$/.test(String(asked ?? "")) ? String(asked).toUpperCase() : homeCurrency();
  let source;
  try {
    source = await sourceOf(base, TIMEOUT);
  } catch (error) {
    return { error: said(error) };
  }
  const wanted = Array.isArray(codes) && codes.length ? codes.map((code) => String(code).toUpperCase()) : mainFor(base);
  if (source.kind === "cbr") {
    const rates = wanted.map((code) => rateOf(source.data, code)).filter(Boolean);
    return { base, source: "Bank of Russia", date: source.data.Date, rates: rates.map((rate) => ({ ...rate, name: nameOf(rate) })) };
  }
  if (!source.data.rates[base]) return { error: t("noBase", { base: nameIn(base) }), base, source: "ECB" };
  const rates = wanted
    .map((code) => quoteOf(source, base, code))
    .filter(Boolean)
    .map((quote) => {
      const digits = digitsFor(quote.value);
      const rate = { code: quote.code, name: nameIn(quote.code), value: Number(quote.value.toFixed(digits)) };
      if (quote.nominal > 1) rate.per = quote.nominal;
      if (quote.change !== null) rate.change = Number(quote.change.toFixed(digits));
      return rate;
    });
  return { base, source: "ECB", date: source.date, rates };
}

// For the panel desk: the main rates in the home's currency.
export async function panelRates() {
  const base = homeCurrency();
  const source = await sourceOf(base, TIMEOUT);
  if (source.kind === "cbr") return { base, date: source.data.Date, rates: MAIN.map((code) => rateOf(source.data, code)).filter(Boolean) };
  const rates = mainFor(base).map((code) => quoteOf(source, base, code)).filter(Boolean);
  return { base, date: source.date, kind: "ecb", rates };
}

// The schedule: the home's country once a day, the rates every hour, so a voice call finds them in kv.
export async function refresh() {
  try {
    await refreshCountry();
  } catch (error) {
    console.warn(`country: ${error.message}`);
  }
  try {
    await sourceOf(homeCurrency(), SLOW, 30 * 60 * 1000);
  } catch (error) {
    console.warn(`rates: ${error.message}`);
  }
  return null;
}

// 92,50 in Russian, 92.50 in English.
const money = (value) => decimal(value, 2);

// The panel desk's card (docs/plugins/cards.md): the rate and its change since the day before. The panel draws it.
const MONEY_LOOK = { scene: "sparkles", colors: ["#0b5345", "#138a6b", "#35b98c"] };

const SYMBOLS = {
  RUB: "₽", EUR: "€", USD: "$", GBP: "£", TRY: "₺", INR: "₹", JPY: "¥", CNY: "¥", UAH: "₴", KZT: "₸", PHP: "₱",
  VND: "₫", KRW: "₩", THB: "฿", BDT: "৳", PKR: "Rs", IDR: "Rp", BRL: "R$", MXN: "$", PLN: "zł", ILS: "₪",
};

export async function ratesCard() {
  let data;
  try {
    data = await panelRates();
  } catch (error) {
    return { empty: said(error), look: MONEY_LOOK };
  }
  const [first, ...rest] = data.rates;
  const ecbCard = data.kind === "ecb";
  if (!first) return { empty: t(ecbCard ? "noneEcb" : "none"), look: MONEY_LOOK };
  const day = dayOf(data.date);
  const sign = SYMBOLS[data.base] ?? data.base;
  if (!ecbCard) {
    const change = (rate) => ({
      text: rate.change === 0 ? "0" : `${rate.change > 0 ? "+" : "−"}${money(Math.abs(rate.change))}`,
      tone: rate.change > 0 ? "up" : rate.change < 0 ? "down" : "flat",
    });
    const lang = language();
    const unit = lang === "ru" ? t("rub") : lang === "en" ? t("rubles", { count: 2 }) : nameIn("RUB", 2);
    // The first currency big, the rest as rows; the look is emerald with sparkles (docs/plugins/cards.md, «Вид»).
    return {
      big: `${money(first.value)} ₽`,
      delta: change(first),
      cap: `${nameOf(first)} · ${day ? t("cbrOn", { day }) : t("cbr")}`,
      rows: rest.map((rate) => ({ text: `${rate.code} · ${nameOf(rate)}`, value: `${money(rate.value)} ₽`, delta: change(rate) })),
      look: MONEY_LOOK,
      say: data.rates.map((rate) => t("cardSay", { name: nameOf(rate), value: money(rate.value), unit })).join("; "),
    };
  }
  const shown = (quote) => decimal(Number(quote.value.toFixed(digitsFor(quote.value))), digitsFor(quote.value));
  const label = (quote) => (quote.nominal > 1 ? `${quote.nominal} ${quote.code}` : quote.code);
  const change = (quote) => {
    const digits = digitsFor(quote.value);
    const value = quote.change === null ? 0 : Number(quote.change.toFixed(digits));
    if (quote.change === null) return undefined;
    return {
      text: value === 0 ? "0" : `${value > 0 ? "+" : "−"}${decimal(Math.abs(value), digits)}`,
      tone: value > 0 ? "up" : value < 0 ? "down" : "flat",
    };
  };
  const card = {
    big: `${shown(first)} ${sign}`,
    cap: `${first.nominal > 1 ? `${first.nominal} ` : ""}${nameIn(first.code, first.nominal)} · ${day ? t("ecbOn", { day }) : t("ecb")}`,
    rows: rest.map((quote) => {
      const row = { text: `${label(quote)} · ${nameIn(quote.code, quote.nominal)}`, value: `${shown(quote)} ${sign}` };
      const delta = change(quote);
      if (delta) row.delta = delta;
      return row;
    }),
    look: MONEY_LOOK,
    say: data.rates
      .map((quote) => {
        const value = Number(quote.value.toFixed(digitsFor(quote.value)));
        const name = quote.nominal > 1 ? `${quote.nominal} ${nameIn(quote.code, quote.nominal)}` : nameIn(quote.code);
        return t("cardSay", { name, value: shown(quote), unit: nameIn(data.base, value) });
      })
      .join("; "),
  };
  const delta = change(first);
  if (delta) card.delta = delta;
  return card;
}
