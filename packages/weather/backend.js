// Погода: Open-Meteo (без ключа) — геокодер для города и прогноз. Перенос встроенного навыка шлюза
// (gateway/src/skills/lookups/weather_skill.rs) в плагин, этап 10 плана: те же ответы, то же место по умолчанию.
// Встроенный навык остаётся запасным: плагин вернул null или упал — отвечает он.

const GEOCODE = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST = "https://api.open-meteo.com/v1/forecast";
// Вызов голоса, «Мозга» и пульта ограничен 2 с: город — из кэша, прогноз — одним запросом, а все запросы вызова
// вместе — не дольше 1,7 с.
const TIMEOUT = 1700;

// Сколько ещё можно ждать сети в этом вызове.
function left(until) {
  const ms = until - Date.now();
  if (ms < 150) throw new Error(t("late"));
  return ms;
}

// Texts for people, in the home's language (host.i18n.locale, read on every call): answers, the card, the sky.
// `d0`…`d6` are weekdays from Sunday; `ms`, `kmh`, `mph` the wind's unit words.
const T = {
  ru: {
    noPlace: "Место для погоды не задано. Задайте его в «Настройки» → «Подключения» → «Погода».",
    notFound: "Не нашла такое место: {place}.",
    wind: "ветер {n} {unit}",
    tomorrow: "завтра",
    d0: "воскресенье", d1: "понедельник", d2: "вторник", d3: "среда", d4: "четверг", d5: "пятница", d6: "суббота",
    c0: "ясно", c1: "преимущественно ясно", c2: "переменная облачность", c3: "пасмурно", c45: "туман", c51: "морось",
    c56: "ледяная морось", c61: "небольшой дождь", c63: "дождь", c65: "сильный дождь", c66: "ледяной дождь",
    c71: "небольшой снег", c73: "снег", c75: "сильный снег", c77: "снежная крупа", c80: "ливень", c82: "сильный ливень",
    c85: "снегопад", c95: "гроза", c96: "гроза с градом", cNone: "погода без описания",
    late: "Open-Meteo не ответил вовремя",
    geocoderFailed: "геокодер Open-Meteo: ответ {status}",
    forecastFailed: "Open-Meteo: ответ {status}",
    here: "Здесь",
    noCity: "Не знаю, для какого города узнать погоду.",
    noPlaceTool: "Место для погоды не задано.",
    day: "от {min} до {max}, {sky}{rain}",
    rain: ", вероятность осадков {n}%",
    tomorrowSaid: "{place}, завтра: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, неделя: {days}.",
    weekendSaid: "{place}, выходные: {days}.",
    nowPart: "сейчас {temperature}, {sky}{wind}",
    windPart: ", ветер {n} {unit}",
    todayPart: "сегодня {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "послезавтра",
    ms: "м/с", kmh: "км/ч", mph: "миль/ч",
  },
  en: {
    noPlace: "No place is set for the weather. Set it in Settings → Connections → Weather.",
    notFound: "Couldn't find that place: {place}.",
    wind: "wind {n} {unit}",
    tomorrow: "tomorrow",
    d0: "Sunday", d1: "Monday", d2: "Tuesday", d3: "Wednesday", d4: "Thursday", d5: "Friday", d6: "Saturday",
    c0: "clear", c1: "mostly clear", c2: "partly cloudy", c3: "overcast", c45: "fog", c51: "drizzle",
    c56: "freezing drizzle", c61: "light rain", c63: "rain", c65: "heavy rain", c66: "freezing rain",
    c71: "light snow", c73: "snow", c75: "heavy snow", c77: "snow grains", c80: "showers", c82: "heavy showers",
    c85: "snow showers", c95: "thunderstorm", c96: "thunderstorm with hail", cNone: "no description",
    late: "Open-Meteo did not answer in time",
    geocoderFailed: "Open-Meteo geocoder: answer {status}",
    forecastFailed: "Open-Meteo: answer {status}",
    here: "Here",
    noCity: "I don't know which city to get the weather for.",
    noPlaceTool: "No place is set for the weather.",
    day: "from {min} to {max}, {sky}{rain}",
    rain: ", {n}% chance of precipitation",
    tomorrowSaid: "{place}, tomorrow: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, this week: {days}.",
    weekendSaid: "{place}, the weekend: {days}.",
    nowPart: "now {temperature}, {sky}{wind}",
    windPart: ", wind {n} {unit}",
    todayPart: "today {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "the day after tomorrow",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  de: {
    noPlace: "Für das Wetter ist kein Ort festgelegt. Lege ihn in den Einstellungen unter Verbindungen → Wetter fest.",
    notFound: "Diesen Ort habe ich nicht gefunden: {place}.",
    wind: "Wind {n} {unit}",
    tomorrow: "morgen",
    d0: "Sonntag", d1: "Montag", d2: "Dienstag", d3: "Mittwoch", d4: "Donnerstag", d5: "Freitag", d6: "Samstag",
    c0: "klar", c1: "überwiegend klar", c2: "teils bewölkt", c3: "bedeckt", c45: "Nebel", c51: "Nieselregen",
    c56: "gefrierender Nieselregen", c61: "leichter Regen", c63: "Regen", c65: "starker Regen", c66: "Eisregen",
    c71: "leichter Schneefall", c73: "Schnee", c75: "starker Schneefall", c77: "Schneegriesel", c80: "Schauer",
    c82: "starke Schauer", c85: "Schneeschauer", c95: "Gewitter", c96: "Gewitter mit Hagel", cNone: "keine Beschreibung",
    late: "Open-Meteo hat nicht rechtzeitig geantwortet",
    geocoderFailed: "Open-Meteo-Geocoder: Antwort {status}",
    forecastFailed: "Open-Meteo: Antwort {status}",
    here: "Hier",
    noCity: "Ich weiß nicht, für welche Stadt ich das Wetter sagen soll.",
    noPlaceTool: "Für das Wetter ist kein Ort festgelegt.",
    day: "von {min} bis {max}, {sky}{rain}",
    rain: ", Niederschlagswahrscheinlichkeit {n} %",
    tomorrowSaid: "{place}, morgen: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, diese Woche: {days}.",
    weekendSaid: "{place}, am Wochenende: {days}.",
    nowPart: "jetzt {temperature}, {sky}{wind}",
    windPart: ", Wind {n} {unit}",
    todayPart: "heute {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "übermorgen",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  es: {
    noPlace: "No hay ningún lugar para el tiempo. Elígelo en Ajustes → Conexiones → Tiempo.",
    notFound: "No encontré ese lugar: {place}.",
    wind: "viento {n} {unit}",
    tomorrow: "mañana",
    d0: "domingo", d1: "lunes", d2: "martes", d3: "miércoles", d4: "jueves", d5: "viernes", d6: "sábado",
    c0: "despejado", c1: "mayormente despejado", c2: "parcialmente nuboso", c3: "cubierto", c45: "niebla",
    c51: "llovizna", c56: "llovizna helada", c61: "lluvia débil", c63: "lluvia", c65: "lluvia fuerte",
    c66: "lluvia helada", c71: "nieve débil", c73: "nieve", c75: "nieve fuerte", c77: "granos de nieve",
    c80: "chubascos", c82: "chubascos fuertes", c85: "chubascos de nieve", c95: "tormenta", c96: "tormenta con granizo",
    cNone: "sin descripción",
    late: "Open-Meteo no respondió a tiempo",
    geocoderFailed: "geocodificador de Open-Meteo: respuesta {status}",
    forecastFailed: "Open-Meteo: respuesta {status}",
    here: "Aquí",
    noCity: "No sé de qué ciudad decirte el tiempo.",
    noPlaceTool: "No hay ningún lugar para el tiempo.",
    day: "de {min} a {max}, {sky}{rain}",
    rain: ", probabilidad de precipitación {n} %",
    tomorrowSaid: "{place}, mañana: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, esta semana: {days}.",
    weekendSaid: "{place}, el fin de semana: {days}.",
    nowPart: "ahora {temperature}, {sky}{wind}",
    windPart: ", viento {n} {unit}",
    todayPart: "hoy {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "pasado mañana",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  fr: {
    noPlace: "Aucun lieu n'est choisi pour la météo. Choisissez-le dans Réglages → Connexions → Météo.",
    notFound: "Je n'ai pas trouvé ce lieu : {place}.",
    wind: "vent {n} {unit}",
    tomorrow: "demain",
    d0: "dimanche", d1: "lundi", d2: "mardi", d3: "mercredi", d4: "jeudi", d5: "vendredi", d6: "samedi",
    c0: "ciel dégagé", c1: "ciel plutôt dégagé", c2: "partiellement nuageux", c3: "ciel couvert", c45: "brouillard",
    c51: "bruine", c56: "bruine verglaçante", c61: "pluie faible", c63: "pluie", c65: "forte pluie",
    c66: "pluie verglaçante", c71: "neige faible", c73: "neige", c75: "forte neige", c77: "neige en grains",
    c80: "averses", c82: "fortes averses", c85: "averses de neige", c95: "orage", c96: "orage avec grêle",
    cNone: "sans description",
    late: "Open-Meteo n'a pas répondu à temps",
    geocoderFailed: "géocodeur Open-Meteo : réponse {status}",
    forecastFailed: "Open-Meteo : réponse {status}",
    here: "Ici",
    noCity: "Je ne sais pas pour quelle ville donner la météo.",
    noPlaceTool: "Aucun lieu n'est choisi pour la météo.",
    day: "de {min} à {max}, {sky}{rain}",
    rain: ", risque de précipitations {n} %",
    tomorrowSaid: "{place}, demain : {day}.",
    daySaid: "{place}, {when} : {day}.",
    weekSaid: "{place}, cette semaine : {days}.",
    weekendSaid: "{place}, ce week-end : {days}.",
    nowPart: "maintenant {temperature}, {sky}{wind}",
    windPart: ", vent {n} {unit}",
    todayPart: "aujourd'hui {day}",
    nowSaid: "{place} : {parts}.",
    dayAfter: "après-demain",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  pt: {
    noPlace: "Não há um lugar definido para o tempo. Defina-o em Definições → Ligações → Tempo.",
    notFound: "Não encontrei esse lugar: {place}.",
    wind: "vento {n} {unit}",
    tomorrow: "amanhã",
    d0: "domingo", d1: "segunda-feira", d2: "terça-feira", d3: "quarta-feira", d4: "quinta-feira", d5: "sexta-feira",
    d6: "sábado",
    c0: "céu limpo", c1: "quase limpo", c2: "parcialmente nublado", c3: "nublado", c45: "nevoeiro", c51: "chuvisco",
    c56: "chuvisco gelado", c61: "chuva fraca", c63: "chuva", c65: "chuva forte", c66: "chuva gelada",
    c71: "neve fraca", c73: "neve", c75: "neve forte", c77: "grãos de neve", c80: "aguaceiros", c82: "aguaceiros fortes",
    c85: "aguaceiros de neve", c95: "trovoada", c96: "trovoada com granizo", cNone: "sem descrição",
    late: "O Open-Meteo não respondeu a tempo",
    geocoderFailed: "geocodificador do Open-Meteo: resposta {status}",
    forecastFailed: "Open-Meteo: resposta {status}",
    here: "Aqui",
    noCity: "Não sei de que cidade dizer o tempo.",
    noPlaceTool: "Não há um lugar definido para o tempo.",
    day: "de {min} a {max}, {sky}{rain}",
    rain: ", probabilidade de precipitação {n}%",
    tomorrowSaid: "{place}, amanhã: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, esta semana: {days}.",
    weekendSaid: "{place}, fim de semana: {days}.",
    nowPart: "agora {temperature}, {sky}{wind}",
    windPart: ", vento {n} {unit}",
    todayPart: "hoje {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "depois de amanhã",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  uk: {
    noPlace: "Місце для погоди не задано. Задайте його в «Налаштування» → «Підключення» → «Погода».",
    notFound: "Не знайшла такого місця: {place}.",
    wind: "вітер {n} {unit}",
    tomorrow: "завтра",
    d0: "неділя", d1: "понеділок", d2: "вівторок", d3: "середа", d4: "четвер", d5: "п'ятниця", d6: "субота",
    c0: "ясно", c1: "переважно ясно", c2: "мінлива хмарність", c3: "похмуро", c45: "туман", c51: "мряка",
    c56: "крижана мряка", c61: "невеликий дощ", c63: "дощ", c65: "сильний дощ", c66: "крижаний дощ",
    c71: "невеликий сніг", c73: "сніг", c75: "сильний сніг", c77: "снігова крупа", c80: "злива", c82: "сильна злива",
    c85: "снігопад", c95: "гроза", c96: "гроза з градом", cNone: "погода без опису",
    late: "Open-Meteo не відповів вчасно",
    geocoderFailed: "геокодер Open-Meteo: відповідь {status}",
    forecastFailed: "Open-Meteo: відповідь {status}",
    here: "Тут",
    noCity: "Не знаю, для якого міста дізнатися погоду.",
    noPlaceTool: "Місце для погоди не задано.",
    day: "від {min} до {max}, {sky}{rain}",
    rain: ", ймовірність опадів {n}%",
    tomorrowSaid: "{place}, завтра: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, тиждень: {days}.",
    weekendSaid: "{place}, вихідні: {days}.",
    nowPart: "зараз {temperature}, {sky}{wind}",
    windPart: ", вітер {n} {unit}",
    todayPart: "сьогодні {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "післязавтра",
    ms: "м/с", kmh: "км/год", mph: "миль/год",
  },
  tr: {
    noPlace: "Hava durumu için bir yer seçilmedi. Ayarlar → Bağlantılar → Hava durumu bölümünden seçin.",
    notFound: "Bu yeri bulamadım: {place}.",
    wind: "rüzgâr {n} {unit}",
    tomorrow: "yarın",
    d0: "pazar", d1: "pazartesi", d2: "salı", d3: "çarşamba", d4: "perşembe", d5: "cuma", d6: "cumartesi",
    c0: "açık", c1: "çoğunlukla açık", c2: "parçalı bulutlu", c3: "kapalı", c45: "sis", c51: "çisenti",
    c56: "donan çisenti", c61: "hafif yağmur", c63: "yağmur", c65: "kuvvetli yağmur", c66: "donan yağmur",
    c71: "hafif kar", c73: "kar", c75: "yoğun kar", c77: "kar taneleri", c80: "sağanak", c82: "kuvvetli sağanak",
    c85: "kar sağanağı", c95: "gök gürültülü fırtına", c96: "dolulu fırtına", cNone: "açıklama yok",
    late: "Open-Meteo zamanında yanıt vermedi",
    geocoderFailed: "Open-Meteo konum servisi: yanıt {status}",
    forecastFailed: "Open-Meteo: yanıt {status}",
    here: "Burası",
    noCity: "Hangi şehrin hava durumuna bakacağımı bilmiyorum.",
    noPlaceTool: "Hava durumu için bir yer seçilmedi.",
    day: "{min} ile {max} arası, {sky}{rain}",
    rain: ", yağış olasılığı %{n}",
    tomorrowSaid: "{place}, yarın: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, bu hafta: {days}.",
    weekendSaid: "{place}, hafta sonu: {days}.",
    nowPart: "şu an {temperature}, {sky}{wind}",
    windPart: ", rüzgâr {n} {unit}",
    todayPart: "bugün {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "öbür gün",
    ms: "m/sn", kmh: "km/sa", mph: "mil/sa",
  },
  bn: {
    noPlace: "আবহাওয়ার জন্য কোনো জায়গা ঠিক করা নেই। সেটিংস → সংযোগ → আবহাওয়া থেকে ঠিক করুন।",
    notFound: "এই জায়গাটা পেলাম না: {place}।",
    wind: "বাতাস {n} {unit}",
    tomorrow: "কাল",
    d0: "রবিবার", d1: "সোমবার", d2: "মঙ্গলবার", d3: "বুধবার", d4: "বৃহস্পতিবার", d5: "শুক্রবার", d6: "শনিবার",
    c0: "পরিষ্কার", c1: "প্রায় পরিষ্কার", c2: "আংশিক মেঘলা", c3: "মেঘলা", c45: "কুয়াশা", c51: "গুঁড়ি গুঁড়ি বৃষ্টি",
    c56: "বরফ-গুঁড়ি বৃষ্টি", c61: "হালকা বৃষ্টি", c63: "বৃষ্টি", c65: "ভারী বৃষ্টি", c66: "বরফ-বৃষ্টি",
    c71: "হালকা তুষার", c73: "তুষার", c75: "ভারী তুষার", c77: "তুষারকণা", c80: "দমকা বৃষ্টি", c82: "ভারী দমকা বৃষ্টি",
    c85: "তুষারপাত", c95: "বজ্রঝড়", c96: "শিলাসহ বজ্রঝড়", cNone: "বর্ণনা নেই",
    late: "Open-Meteo সময়মতো উত্তর দেয়নি",
    geocoderFailed: "Open-Meteo জিওকোডার: উত্তর {status}",
    forecastFailed: "Open-Meteo: উত্তর {status}",
    here: "এখানে",
    noCity: "কোন শহরের আবহাওয়া বলব, জানি না।",
    noPlaceTool: "আবহাওয়ার জন্য কোনো জায়গা ঠিক করা নেই।",
    day: "{min} থেকে {max}, {sky}{rain}",
    rain: ", বৃষ্টির সম্ভাবনা {n}%",
    tomorrowSaid: "{place}, কাল: {day}।",
    daySaid: "{place}, {when}: {day}।",
    weekSaid: "{place}, এই সপ্তাহ: {days}।",
    weekendSaid: "{place}, সপ্তাহান্ত: {days}।",
    nowPart: "এখন {temperature}, {sky}{wind}",
    windPart: ", বাতাস {n} {unit}",
    todayPart: "আজ {day}",
    nowSaid: "{place}: {parts}।",
    dayAfter: "পরশু",
    ms: "মি/সে", kmh: "কিমি/ঘণ্টা", mph: "মাইল/ঘণ্টা",
  },
  hi: {
    noPlace: "मौसम के लिए कोई जगह तय नहीं है। सेटिंग्स → कनेक्शन → मौसम में तय करें।",
    notFound: "यह जगह नहीं मिली: {place}।",
    wind: "हवा {n} {unit}",
    tomorrow: "कल",
    d0: "रविवार", d1: "सोमवार", d2: "मंगलवार", d3: "बुधवार", d4: "गुरुवार", d5: "शुक्रवार", d6: "शनिवार",
    c0: "आसमान साफ़", c1: "ज़्यादातर साफ़", c2: "कुछ बादल", c3: "घने बादल", c45: "कोहरा", c51: "बूंदाबांदी",
    c56: "बर्फ़ीली बूंदाबांदी", c61: "हल्की बारिश", c63: "बारिश", c65: "तेज़ बारिश", c66: "बर्फ़ीली बारिश",
    c71: "हल्की बर्फ़बारी", c73: "बर्फ़बारी", c75: "भारी बर्फ़बारी", c77: "बर्फ़ के दाने", c80: "बौछारें",
    c82: "तेज़ बौछारें", c85: "बर्फ़ की बौछारें", c95: "आंधी-तूफ़ान", c96: "ओलों के साथ तूफ़ान", cNone: "कोई विवरण नहीं",
    late: "Open-Meteo ने समय पर जवाब नहीं दिया",
    geocoderFailed: "Open-Meteo जियोकोडर: जवाब {status}",
    forecastFailed: "Open-Meteo: जवाब {status}",
    here: "यहाँ",
    noCity: "पता नहीं किस शहर का मौसम बताऊँ।",
    noPlaceTool: "मौसम के लिए कोई जगह तय नहीं है।",
    day: "{min} से {max}, {sky}{rain}",
    rain: ", बारिश की संभावना {n}%",
    tomorrowSaid: "{place}, कल: {day}।",
    daySaid: "{place}, {when}: {day}।",
    weekSaid: "{place}, इस हफ़्ते: {days}।",
    weekendSaid: "{place}, वीकेंड: {days}।",
    nowPart: "अभी {temperature}, {sky}{wind}",
    windPart: ", हवा {n} {unit}",
    todayPart: "आज {day}",
    nowSaid: "{place}: {parts}।",
    dayAfter: "परसों",
    ms: "मी/से", kmh: "किमी/घंटा", mph: "मील/घंटा",
  },
  id: {
    noPlace: "Belum ada tempat untuk cuaca. Atur di Pengaturan → Koneksi → Cuaca.",
    notFound: "Tempat itu tidak ketemu: {place}.",
    wind: "angin {n} {unit}",
    tomorrow: "besok",
    d0: "Minggu", d1: "Senin", d2: "Selasa", d3: "Rabu", d4: "Kamis", d5: "Jumat", d6: "Sabtu",
    c0: "cerah", c1: "sebagian besar cerah", c2: "berawan sebagian", c3: "mendung", c45: "kabut", c51: "gerimis",
    c56: "gerimis beku", c61: "hujan ringan", c63: "hujan", c65: "hujan lebat", c66: "hujan beku", c71: "salju ringan",
    c73: "salju", c75: "salju lebat", c77: "butiran salju", c80: "hujan lokal", c82: "hujan lokal lebat",
    c85: "hujan salju", c95: "badai petir", c96: "badai petir disertai hujan es", cNone: "tanpa keterangan",
    late: "Open-Meteo tidak menjawab tepat waktu",
    geocoderFailed: "geocoder Open-Meteo: jawaban {status}",
    forecastFailed: "Open-Meteo: jawaban {status}",
    here: "Di sini",
    noCity: "Saya tidak tahu cuaca kota mana yang harus dicek.",
    noPlaceTool: "Belum ada tempat untuk cuaca.",
    day: "dari {min} sampai {max}, {sky}{rain}",
    rain: ", peluang hujan {n}%",
    tomorrowSaid: "{place}, besok: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, minggu ini: {days}.",
    weekendSaid: "{place}, akhir pekan: {days}.",
    nowPart: "sekarang {temperature}, {sky}{wind}",
    windPart: ", angin {n} {unit}",
    todayPart: "hari ini {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "lusa",
    ms: "m/d", kmh: "km/jam", mph: "mil/jam",
  },
  tl: {
    noPlace: "Wala pang lugar para sa panahon. Itakda ito sa Settings → Connections → Weather.",
    notFound: "Hindi ko mahanap ang lugar na iyan: {place}.",
    wind: "hangin {n} {unit}",
    tomorrow: "bukas",
    d0: "Linggo", d1: "Lunes", d2: "Martes", d3: "Miyerkules", d4: "Huwebes", d5: "Biyernes", d6: "Sabado",
    c0: "maaliwalas", c1: "halos maaliwalas", c2: "bahagyang maulap", c3: "makulimlim", c45: "hamog", c51: "ambon",
    c56: "nagyeyelong ambon", c61: "mahinang ulan", c63: "ulan", c65: "malakas na ulan", c66: "nagyeyelong ulan",
    c71: "mahinang niyebe", c73: "niyebe", c75: "makapal na niyebe", c77: "butil ng niyebe", c80: "pag-ulan",
    c82: "malakas na pag-ulan", c85: "pag-ulan ng niyebe", c95: "bagyong may kulog", c96: "bagyong may kulog at yelo",
    cNone: "walang paglalarawan",
    late: "Hindi sumagot sa oras ang Open-Meteo",
    geocoderFailed: "geocoder ng Open-Meteo: sagot {status}",
    forecastFailed: "Open-Meteo: sagot {status}",
    here: "Dito",
    noCity: "Hindi ko alam kung saang lungsod titingnan ang panahon.",
    noPlaceTool: "Wala pang lugar para sa panahon.",
    day: "mula {min} hanggang {max}, {sky}{rain}",
    rain: ", {n}% tsansa ng ulan",
    tomorrowSaid: "{place}, bukas: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, ngayong linggo: {days}.",
    weekendSaid: "{place}, sa weekend: {days}.",
    nowPart: "ngayon {temperature}, {sky}{wind}",
    windPart: ", hangin {n} {unit}",
    todayPart: "ngayong araw {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "sa makalawa",
    ms: "m/s", kmh: "km/h", mph: "mph",
  },
  ur: {
    noPlace: "موسم کے لیے کوئی جگہ طے نہیں۔ سیٹنگز → کنکشنز → موسم میں طے کریں۔",
    notFound: "یہ جگہ نہیں ملی: {place}۔",
    wind: "ہوا {n} {unit}",
    tomorrow: "کل",
    d0: "اتوار", d1: "پیر", d2: "منگل", d3: "بدھ", d4: "جمعرات", d5: "جمعہ", d6: "ہفتہ",
    c0: "صاف", c1: "زیادہ تر صاف", c2: "کچھ بادل", c3: "ابر آلود", c45: "دھند", c51: "بوندا باندی",
    c56: "جمتی بوندا باندی", c61: "ہلکی بارش", c63: "بارش", c65: "تیز بارش", c66: "جمتی بارش", c71: "ہلکی برفباری",
    c73: "برفباری", c75: "شدید برفباری", c77: "برف کے دانے", c80: "بوچھاڑ", c82: "تیز بوچھاڑ", c85: "برف کی بوچھاڑ",
    c95: "گرج چمک کے ساتھ طوفان", c96: "اولوں کے ساتھ طوفان", cNone: "کوئی تفصیل نہیں",
    late: "Open-Meteo نے وقت پر جواب نہیں دیا",
    geocoderFailed: "Open-Meteo جیوکوڈر: جواب {status}",
    forecastFailed: "Open-Meteo: جواب {status}",
    here: "یہاں",
    noCity: "معلوم نہیں کس شہر کا موسم بتاؤں۔",
    noPlaceTool: "موسم کے لیے کوئی جگہ طے نہیں۔",
    day: "{min} سے {max} تک، {sky}{rain}",
    rain: "، بارش کا امکان {n}%",
    tomorrowSaid: "{place}، کل: {day}۔",
    daySaid: "{place}، {when}: {day}۔",
    weekSaid: "{place}، اس ہفتے: {days}۔",
    weekendSaid: "{place}، ویک اینڈ: {days}۔",
    nowPart: "ابھی {temperature}، {sky}{wind}",
    windPart: "، ہوا {n} {unit}",
    todayPart: "آج {day}",
    nowSaid: "{place}: {parts}۔",
    dayAfter: "پرسوں",
    ms: "میٹر/سیکنڈ", kmh: "کلومیٹر/گھنٹہ", mph: "میل/گھنٹہ",
  },
  vi: {
    noPlace: "Chưa chọn nơi xem thời tiết. Hãy chọn trong Cài đặt → Kết nối → Thời tiết.",
    notFound: "Không tìm thấy nơi này: {place}.",
    wind: "gió {n} {unit}",
    tomorrow: "ngày mai",
    d0: "Chủ nhật", d1: "Thứ hai", d2: "Thứ ba", d3: "Thứ tư", d4: "Thứ năm", d5: "Thứ sáu", d6: "Thứ bảy",
    c0: "trời quang", c1: "khá quang", c2: "có mây rải rác", c3: "nhiều mây", c45: "sương mù", c51: "mưa phùn",
    c56: "mưa phùn băng giá", c61: "mưa nhỏ", c63: "mưa", c65: "mưa to", c66: "mưa băng giá", c71: "tuyết nhẹ",
    c73: "tuyết", c75: "tuyết dày", c77: "tuyết hạt", c80: "mưa rào", c82: "mưa rào to", c85: "mưa tuyết",
    c95: "dông", c96: "dông kèm mưa đá", cNone: "không có mô tả",
    late: "Open-Meteo không trả lời kịp",
    geocoderFailed: "bộ định vị Open-Meteo: phản hồi {status}",
    forecastFailed: "Open-Meteo: phản hồi {status}",
    here: "Ở đây",
    noCity: "Tôi không biết cần xem thời tiết ở thành phố nào.",
    noPlaceTool: "Chưa chọn nơi xem thời tiết.",
    day: "từ {min} đến {max}, {sky}{rain}",
    rain: ", khả năng mưa {n}%",
    tomorrowSaid: "{place}, ngày mai: {day}.",
    daySaid: "{place}, {when}: {day}.",
    weekSaid: "{place}, tuần này: {days}.",
    weekendSaid: "{place}, cuối tuần: {days}.",
    nowPart: "bây giờ {temperature}, {sky}{wind}",
    windPart: ", gió {n} {unit}",
    todayPart: "hôm nay {day}",
    nowSaid: "{place}: {parts}.",
    dayAfter: "ngày kia",
    ms: "m/s", kmh: "km/h", mph: "dặm/giờ",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);
// The home's language without its region: «pt» for «pt-BR».
const home = () => String(host.i18n.locale ?? "ru").split(/[-_]/)[0].toLowerCase();

const CODE_KEYS = [
  [[0], "c0"], [[1], "c1"], [[2], "c2"], [[3], "c3"], [[45, 48], "c45"], [[51, 53, 55], "c51"], [[56, 57], "c56"],
  [[61], "c61"], [[63], "c63"], [[65], "c65"], [[66, 67], "c66"], [[71], "c71"], [[73], "c73"], [[75], "c75"],
  [[77], "c77"], [[80, 81], "c80"], [[82], "c82"], [[85, 86], "c85"], [[95], "c95"], [[96, 99], "c96"],
];
// A weather code in the home's language.
function codeText(code) {
  const found = CODE_KEYS.find(([codes]) => codes.includes(code));
  return t(found ? found[1] : "cNone");
}


function signed(value) {
  const rounded = Math.round(Number(value));
  return `${rounded > 0 ? "+" : ""}${rounded}`;
}

function normalize(text) {
  return String(text ?? "").normalize("NFC").toLowerCase().replace(/ё/g, "е").replace(/[^\p{L}\p{M}\p{N}\s,.-]+/gu, " ").replace(/\s+/g, " ").trim();
}

// ---- The place in a question ------------------------------------------------------------------------------------

// Words that start a place: «в Москве», «для Москвы», «под Москвой».
const PREPOSITIONS = new Set(["в", "во", "для", "около", "возле", "под"]);
// Words that end a place: they tell when, not where («в Москве завтра», «в эту пятницу», «в ноябре»). «на» before
// one of them is about time too («на неделю»); before anything else it is part of a name («Ростов-на-Дону»).
const NOT_PLACE = new Set([
  "сегодня", "завтра", "послезавтра", "сейчас", "утром", "днем", "вечером", "ночью", "обед", "полдень", "неделю",
  "неделе", "недели", "выходные", "выходных", "понедельник", "вторник", "среду", "четверг", "пятницу", "субботу",
  "воскресенье", "эту", "этой", "этот", "следующую", "следующей", "следующий", "ближайшие", "ближайшую",
  "ближайшее", "течение", "целом", "общем", "январе", "феврале", "марте", "апреле", "мае", "июне", "июле",
  "августе", "сентябре", "октябре", "ноябре", "декабре", "будет", "ли", "и", "или", "а", "погода", "погоду",
]);
const PLACE_WORDS = 4;

// The words of a place from `start` on, up to the first word that is not one.
function phraseAt(words, start) {
  const taken = [];
  let at = start;
  for (; at < words.length && taken.length < PLACE_WORDS; at += 1) {
    const word = words[at];
    if (NOT_PLACE.has(word) || word === "в" || word === "во" || /\d/.test(word)) break;
    if (word === "на" && (at + 1 >= words.length || NOT_PLACE.has(words[at + 1]))) break;
    taken.push(word);
  }
  return { words: taken, end: at };
}

// «… в москве», «завтра в нижнем новгороде», «в париже во франции»: the place as heard (still in its case), the
// country if one is named after it, and the words to repeat when the place is not found.
function placeIn(text) {
  const words = normalize(text).replace(/[,.]/g, " ").split(" ").filter(Boolean);
  for (let index = 0; index < words.length; index += 1) {
    if (!PREPOSITIONS.has(words[index])) continue;
    const place = phraseAt(words, index + 1);
    if (place.words.length === 0) continue;
    let country = null;
    if (words[place.end] === "в" || words[place.end] === "во") {
      const named = phraseAt(words, place.end + 1);
      if (named.words.length > 0) country = named.words.join(" ");
    }
    return { place: place.words.join(" "), country, shown: `${words[index]} ${place.words.join(" ")}` };
  }
  return null;
}

// The same in English: «in London», «for New York», «in Paris, France», «in Paris in France». The words that end a
// place tell when («in London tomorrow», «in the morning», «on Friday»).
const EN_PREPOSITIONS = new Set(["in", "for"]);
const EN_NOT_PLACE = new Set([
  "today", "tomorrow", "tonight", "now", "right", "currently", "later", "this", "next", "coming", "on", "at", "during",
  "over", "week", "weekend", "morning", "afternoon", "evening", "night", "day", "days", "after", "a", "an", "hour",
  "hours", "few", "couple", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "will",
  "it", "be", "is", "going", "like", "rain", "snow", "weather", "and", "or", "please", "outside", "in",
]);

function englishPhraseAt(words, start) {
  const taken = [];
  let at = start;
  for (; at < words.length && taken.length < PLACE_WORDS; at += 1) {
    const word = words[at];
    if (EN_NOT_PLACE.has(word) || word === "," || /\d/.test(word)) break;
    taken.push(word);
  }
  return { words: taken, end: at };
}

function englishPlaceIn(text) {
  const words = normalize(text).replace(/\./g, " ").replace(/,/g, " , ").split(" ").filter(Boolean);
  for (let index = 0; index < words.length; index += 1) {
    if (!EN_PREPOSITIONS.has(words[index])) continue;
    const start = words[index + 1] === "the" ? index + 2 : index + 1;
    const place = englishPhraseAt(words, start);
    if (place.words.length === 0) continue;
    let country = null;
    if (words[place.end] === "," || words[place.end] === "in") {
      const named = englishPhraseAt(words, place.end + 1 + (words[place.end + 1] === "the" ? 1 : 0));
      if (named.words.length > 0) country = named.words.join(" ");
    }
    return { place: place.words.join(" "), country, shown: words.slice(index, place.end).join(" ") };
  }
  return null;
}

// ---- The place in other languages -------------------------------------------------------------------------------

// The other languages read the place from the slot as it was said: the words that are not a place (when, «weather»,
// «will it rain») and the prepositions or postpositions around it go, what stays is the place. `prep` are the
// words that start (or, in hi, ur, bn, end) a place; `skip` the words that are never one. A word with a space is a
// phrase. The day and weekday words below are skipped in every language.
const PLACE_WORDS_BY_LANGUAGE = {
  de: {
    prep: "in im für bei nach",
    skip: "wetter wetterbericht wettervorhersage vorhersage wie ist wird es das der die den dem regnen regnet schneien schnee temperatur grad draußen jetzt gerade heute morgens vormittags mittags nachmittags abends nachts am um diese dieser diesem diese nächste nächsten nächster kommende kommenden bitte und oder sag mir zeig was gibt's gibt aktuell aktuelle",
  },
  es: {
    prep: "en para",
    skip: "el la los las tiempo clima qué que cómo como hace hará va a llover nevar lloverá nevará llueve temperatura grados afuera fuera pronóstico ahora hoy por favor y o este esta próximo próxima que viene dime cuál cual hay hará será",
  },
  fr: {
    prep: "à a au aux en pour dans",
    skip: "le la les l' météo temps quel quelle quels fait fera va il est pleuvoir neiger pleut neige température degrés dehors prévisions maintenant ce cette prochain prochaine s'il plaît et ou dis-moi comment y aura matin soir",
  },
  pt: {
    prep: "em no na nos nas para",
    skip: "o a os as tempo clima previsão como está vai fazer chover nevar chuva temperatura graus lá fora agora este esta próximo próxima por favor e ou qual me diga diz",
  },
  uk: {
    prep: "в у для біля під на",
    skip: "погода погоду погоди яка який яку буде чи дощ сніг температура температуру градусів надворі зараз прогноз цей цю цього цієї наступний наступного наступну і або скажи вранці ввечері вночі вдень",
  },
  tr: {
    prep: "de da te ta için",
    skip: "hava havası hava durumu durumu nasıl ne nedir yağmur kar yağacak mı mi mu mü sıcaklık derece dışarıda şimdi tahmin bu gelecek ve veya söyle sabah akşam gece olacak",
  },
  bn: {
    prep: "এ তে এর",
    skip: "আবহাওয়া কেমন কী কি হবে বৃষ্টি তুষার তাপমাত্রা ডিগ্রি বাইরে এখন পূর্বাভাস এই আগামী আর বা বলো বলুন থাকবে আছে সকালে রাতে",
  },
  hi: {
    prep: "में पर का की के लिए",
    skip: "मौसम कैसा कैसी कैसे है रहेगा रहेगी होगा होगी क्या बारिश बर्फ़ बर्फ तापमान डिग्री बाहर अभी पूर्वानुमान इस अगले अगला और या बताओ बताइए बताएं सुबह शाम रात",
  },
  ur: {
    prep: "میں پر کا کی کے لیے",
    skip: "موسم کیسا کیسی ہے رہے گا گی کیا بارش برف درجہ حرارت ڈگری باہر ابھی پیشگوئی اس اگلے اور یا بتاؤ بتائیں ہوگا ہوگی صبح شام رات",
  },
  id: {
    prep: "di ke untuk kota",
    skip: "cuaca bagaimana gimana apa akan hujan salju suhu derajat luar sekarang prakiraan ramalan ini depan dan atau tolong pagi sore malam nanti",
  },
  tl: {
    prep: "sa",
    skip: "panahon ang ano kumusta lagay ng uulan ba umuulan niyebe temperatura digri labas ngayon taya susunod at o pakisabi umaga gabi mamaya",
  },
  vi: {
    prep: "ở|tại|thành phố|tp",
    skip: "thời tiết|thế nào|ra sao|như thế nào|có mưa không|có mưa|mưa không|nhiệt độ|bao nhiêu độ|bên ngoài|bây giờ|hiện tại|dự báo|cho tôi biết|buổi sáng|buổi chiều|buổi tối|có|không|mưa|tuyết|này|tới|và|hoặc|sáng|chiều|tối|độ",
  },
};

// When, in every language: what people say for a day forecast. Phrases are compared word by word.
const WEEKEND_WORDS = [
  "weekend", "the weekend", "wochenende", "fin de semana", "finde", "week-end", "fin de semaine", "fim de semana",
  "вихідні", "вихідних", "hafta sonu", "সপ্তাহান্ত", "সপ্তাহান্তে", "ছুটির দিন", "सप्ताहांत", "वीकेंड", "वीकएंड",
  "akhir pekan", "akhir minggu", "katapusan ng linggo", "ویک اینڈ", "ہفتے کے آخر", "cuối tuần",
];
const WEEK_WORDS = [
  "week", "woche", "semana", "semaine", "тиждень", "тижня", "тижні", "hafta", "haftaya", "সপ্তাহ", "সপ্তাহে",
  "हफ़्ते", "हफ्ते", "हफ़्ता", "हफ्ता", "सप्ताह", "minggu ini", "seminggu", "pekan ini", "sepekan", "satu minggu",
  "minggu depan", "ngayong linggo", "buong linggo", "isang linggo", "linggong ito", "اس ہفتے", "پورے ہفتے",
  "ہفتے بھر", "اگلے ہفتے", "tuần này", "tuần tới", "cả tuần",
];
const AFTER_TOMORROW_WORDS = [
  "послезавтра", "day after tomorrow", "übermorgen", "pasado mañana", "après-demain", "après demain",
  "depois de amanhã", "depois de amanha", "післязавтра", "після завтра", "öbür gün", "ertesi gün", "পরশু", "परसों",
  "lusa", "besok lusa", "makalawa", "sa makalawa", "پرسوں", "ngày mốt", "ngày kia",
];
const TOMORROW_WORDS = [
  "завтра", "tomorrow", "morgen", "mañana", "manana", "demain", "amanhã", "amanha", "yarın", "yarin", "কাল",
  "আগামীকাল", "कल", "besok", "bukas", "کل", "ngày mai",
];
const TODAY_WORDS = [
  "сегодня", "сейчас", "today", "now", "heute", "jetzt", "hoy", "ahora", "aujourd'hui", "maintenant", "hoje", "agora",
  "сьогодні", "зараз", "bugün", "şimdi", "আজ", "এখন", "आज", "अभी", "hari ini", "sekarang", "ngayon", "ngayong araw",
  "آج", "ابھی", "hôm nay", "bây giờ",
];
// Weekdays from Sunday. A Turkish or Bengali word may carry a suffix («cumaya», «শুক্রবারে»): those match as a prefix.
const WEEKDAY_WORDS = [
  ["воскресенье", "sunday", "sonntag", "domingo", "dimanche", "неділю", "неділя", "pazar", "রবিবার", "रविवार", "इतवार",
    "hari minggu", "ahad", "linggo", "اتوار", "chủ nhật"],
  ["понедельник", "monday", "montag", "lunes", "lundi", "segunda", "segunda-feira", "понеділок", "pazartesi", "সোমবার",
    "सोमवार", "senin", "پیر", "thứ hai"],
  ["вторник", "tuesday", "dienstag", "martes", "mardi", "terça", "terça-feira", "terca", "вівторок", "salı", "sali",
    "মঙ্গলবার", "मंगलवार", "selasa", "منگل", "thứ ba"],
  ["среду", "среда", "wednesday", "mittwoch", "miércoles", "miercoles", "mercredi", "quarta", "quarta-feira", "середу",
    "середа", "çarşamba", "carsamba", "বুধবার", "बुधवार", "rabu", "miyerkules", "بدھ", "thứ tư"],
  ["четверг", "thursday", "donnerstag", "jueves", "jeudi", "quinta", "quinta-feira", "четвер", "perşembe", "persembe",
    "বৃহস্পতিবার", "गुरुवार", "बृहस्पतिवार", "kamis", "huwebes", "جمعرات", "thứ năm"],
  ["пятницу", "пятница", "friday", "freitag", "viernes", "vendredi", "sexta", "sexta-feira", "п'ятницю", "п'ятниця",
    "пятницю", "cuma", "শুক্রবার", "शुक्रवार", "jumat", "jum'at", "biyernes", "جمعہ", "thứ sáu"],
  ["субботу", "суббота", "saturday", "samstag", "sonnabend", "sábado", "sabado", "samedi", "суботу", "субота",
    "cumartesi", "শনিবার", "शनिवार", "sabtu", "ہفتہ", "ہفتے کو", "thứ bảy"],
];
const PREFIX_WEEKDAYS = /^[a-zçğıöşü]+$|[ঀ-৿]/;
// Words before which a weekday is part of a name: «Santo Domingo».
const NAME_STARTS = new Set(["santo", "san", "são", "sao", "saint", "st"]);

// The text as these lists compare it: lower case, NFC, one kind of apostrophe, punctuation as spaces; marks stay
// (Devanagari, Bengali and Vietnamese need them). Turkish «İ» loses its dot.
function said(text, language) {
  let clean = String(text ?? "").normalize("NFC").replace(/İ/g, "I").toLowerCase().replace(/̇/g, "")
    .replace(/[’`´]/g, "'").replace(/[^\p{L}\p{M}\p{N}\s,'-]+/gu, " ");
  if (language === "tr") clean = clean.replace(/'/g, " ");
  return clean.replace(/,/g, " , ").replace(/\s+/g, " ").trim();
}

let wordSets = null;
function wordsOf(language) {
  if (!wordSets) wordSets = {};
  if (wordSets[language]) return wordSets[language];
  const own = PLACE_WORDS_BY_LANGUAGE[language] ?? { prep: "", skip: "" };
  // vi words are syllables: its lists are split by «|», so a phrase («thời tiết») goes whole and «Hà Nội» stays.
  const split = (line) => (line.includes("|") ? line.split("|") : line.split(" ")).map((word) => said(word, language)).filter(Boolean);
  const phrases = [];
  const skip = new Set([...EN_NOT_PLACE, "the", "what", "what's", "whats", "how", "weather", "forecast", "temperature",
    "degrees", "tell", "me", "for"]);
  const prep = new Set();
  const addAll = (list, into = skip) => {
    for (const words of list) {
      if (words.includes(" ")) phrases.push(words);
      else if (words) into.add(words);
    }
  };
  addAll(split(own.skip));
  addAll(split(own.prep), prep);
  const common = (list) => list.map((entry) => said(entry, language));
  addAll(common(WEEKEND_WORDS));
  addAll(common(WEEK_WORDS));
  addAll(common(AFTER_TOMORROW_WORDS));
  addAll(common(TOMORROW_WORDS));
  addAll(common(TODAY_WORDS));
  for (const day of WEEKDAY_WORDS) addAll(common(day));
  phrases.sort((a, b) => b.length - a.length);
  wordSets[language] = { prep, skip, phrases };
  return wordSets[language];
}

// A place's last word without the case ending the language glues on: Turkish «Berlin'de» → «berlin», Bengali
// «লন্ডনে» → «লন্ডন», «ঢাকায়» → «ঢাকা». The geocoder finds a name by its start, so a cut that was not an ending still
// finds it.
function withoutSuffix(word, language) {
  if (language === "tr" && word.length >= 5) return word.replace(/(?:n?d[ae]|n?t[ae])$/, "");
  if (language === "bn") {
    for (const ending of ["তে", "য়", "য়", "য", "ে"]) {
      const end = ending.normalize("NFC");
      if (word.endsWith(end) && word.length - end.length >= 2) return word.slice(0, -end.length);
    }
  }
  return word;
}

// The place in a phrase of another language: the first run of words that are neither when nor «weather», next to
// a preposition if one is; a run after a comma is the country. Null when no word is left.
function otherPlaceIn(text, language) {
  const { prep, skip, phrases } = wordsOf(language);
  let line = ` ${said(text, language)} `;
  for (const phrase of phrases) line = line.split(` ${phrase} `).join(" | ");
  const words = line.trim().split(" ").filter(Boolean);
  const runs = [];
  let run = null;
  for (let index = 0; index < words.length; index += 1) {
    const word = words[index];
    const weekdayInName = run && NAME_STARTS.has(words[index - 1]) && WEEKDAY_WORDS.some((day) => day.includes(word));
    const boundary = !weekdayInName && (word === "|" || word === "," || skip.has(word) || prep.has(word) || /\d/.test(word));
    if (boundary) {
      if (run) {
        run.after = words[index];
        runs.push(run);
        run = null;
      }
      continue;
    }
    if (!run) run = { words: [], before: words[index - 1] };
    if (run.words.length < PLACE_WORDS) run.words.push(word);
  }
  if (run) runs.push(run);
  if (runs.length === 0) return null;
  const chosen = runs.find((one) => prep.has(one.before) || prep.has(one.after)) ?? runs[0];
  const next = runs[runs.indexOf(chosen) + 1];
  const country = chosen.after === "," && next ? next.words.join(" ") : null;
  const placeWords = [...chosen.words];
  placeWords[placeWords.length - 1] = withoutSuffix(placeWords[placeWords.length - 1], language);
  return { place: placeWords.join(" "), country, shown: chosen.words.join(" "), language };
}

// Ukrainian names in the locative: «Києві» → «Київ», «Львові» → «Львів», «Одесі» → «Одес» (found by its start).
function ukrainianForm(word) {
  if (/єві$/.test(word)) return word.replace(/єві$/, "їв");
  if (/[оеє]ві$/.test(word)) return word.replace(/[оеє]ві$/, "ів");
  if (word.length >= 4 && /[іуюїа]$/.test(word)) return word.slice(0, -1);
  return word;
}

// A place as settings or a tool give it: «Москва», «Париж, Франция», «в Нижнем Новгороде», «55.75, 37.62»,
// «in London».
function givenPlace(text) {
  const raw = String(text ?? "").trim();
  const coordinates = raw.match(/^\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*$/);
  if (coordinates) return { coordinates: { name: t("here"), latitude: Number(coordinates[1]), longitude: Number(coordinates[2]) } };
  const clean = normalize(raw);
  if (PREPOSITIONS.has(clean.split(" ")[0])) {
    const heard = placeIn(clean);
    if (heard) return heard;
  }
  if (EN_PREPOSITIONS.has(clean.split(" ")[0])) {
    const heard = englishPlaceIn(clean);
    if (heard) return heard;
  }
  const language = home();
  if (PLACE_WORDS_BY_LANGUAGE[language] && wordsOf(language).prep.has(said(raw, language).split(" ")[0])) {
    const heard = otherPlaceIn(raw, language);
    if (heard) return heard;
  }
  const [place, country] = clean.split(",").map((part) => part.replace(/\./g, " ").trim());
  return { place, country: country || null, shown: raw };
}

// ---- A name's dictionary forms ----------------------------------------------------------------------------------

// Case endings of a noun and the dictionary endings each may come from, most likely first; the longest ending that
// fits is the one taken. «Москве» → «Москва», «Новосибирске» → «Новосибирск», «Казани» → «Казань».
const NOUN_ENDINGS = [
  ["ями", ["и", "я"]], ["ами", ["ы", "и", "а"]], ["ах", ["ы", "и", "а"]], ["ях", ["и", "я"]],
  ["ии", ["ия"]], ["ье", ["ья", "ия", "ь"]], ["ьи", ["ья", "ия", "ь"]], ["ью", ["ь", "ья", "ия"]],
  ["ой", ["а"]], ["ей", ["я", "ь"]], ["ом", ["", "о"]], ["ем", ["ь", "й", "е"]],
  ["е", ["", "а", "ь", "о", "я", "й"]], ["и", ["ь", "а", "я"]], ["ы", ["а"]],
  ["у", ["", "а", "о"]], ["ю", ["ь", "я"]], ["а", ["", "о"]], ["я", ["ь", "й"]],
];
// The same for an adjective in a name: «Нижнем» → «Нижний», «Великих» → «Великие», «Старой» → «Старая».
const ADJECTIVE_ENDINGS = [
  ["ыми", ["ые"]], ["ими", ["ие"]], ["ого", ["ый", "ой", "ое"]], ["его", ["ий", "ее"]],
  ["ому", ["ый", "ой", "ое"]], ["ему", ["ий", "ее"]], ["ых", ["ые"]], ["их", ["ие"]], ["ым", ["ый", "ые"]],
  ["им", ["ий", "ие"]], ["ом", ["ый", "ой", "ое"]], ["ем", ["ий", "ее"]], ["ой", ["ая", "ой", "ый"]],
  ["ей", ["яя", "ий"]], ["ую", ["ая"]], ["юю", ["яя"]],
];

function endingOf(word, table, shortest) {
  const found = table.find(([ending]) => word.endsWith(ending) && word.length - ending.length >= shortest);
  return found ? { stem: word.slice(0, -found[0].length), ending: found[0], into: found[1] } : null;
}

// A word's possible dictionary forms (most likely first, the word itself last: «Сочи», «Баку» and «Кемерово» do not
// change) and its stem, the word without its case ending. A word before the last one needs a longer stem to be taken
// for an inflected one («Нью» in «Нью-Йорке» is not), and an adjective already in its dictionary form stays
// («Великие Луки» as the settings give it).
function wordForms(word, shortest) {
  if (shortest > 2 && /(ый|ий|ая|яя|ое|ее|ые|ие)$/.test(word)) return { stem: word, forms: [word] };
  const noun = endingOf(word, NOUN_ENDINGS, shortest);
  const adjective = endingOf(word, ADJECTIVE_ENDINGS, shortest);
  const forms = [];
  const add = (form) => form && !forms.includes(form) && forms.push(form);
  if (adjective) {
    const velar = /[гкхжшчщ]$/.test(adjective.stem);
    // «Сергиевом Посаде» → «Сергиев Посад»: a possessive adjective has no ending of its own.
    if (/(ов|ев|ин|ын)$/.test(adjective.stem) && ["ого", "ому", "ым", "ом"].includes(adjective.ending)) add(adjective.stem);
    for (const into of adjective.into) add(adjective.stem + (velar ? into.replace(/^ы/, "и") : into));
  }
  if (noun) for (const into of noun.into) add(noun.stem + into);
  add(word);
  const stems = [noun?.stem, adjective?.stem].filter(Boolean);
  const stem = stems.length > 0 ? stems.reduce((a, b) => (b.length < a.length ? b : a)) : word;
  return { stem, forms };
}

// Every reading of a name's words with its rank (the sum of its forms' ranks), the likeliest first, at most `limit`.
function combine(lists, limit) {
  let combos = [{ parts: [], rank: 0 }];
  for (const list of lists) {
    const next = [];
    for (const combo of combos) list.forEach((form, rank) => next.push({ parts: [...combo.parts, form], rank: combo.rank + rank }));
    next.sort((a, b) => a.rank - b.rank);
    combos = next.slice(0, limit);
  }
  return combos;
}

// A name as compared with the geocoder's: lower case, ё as е, a hyphen as a space.
function plain(text) {
  return String(text ?? "").toLowerCase().replace(/ё/g, "е").replace(/[\s-]+/g, " ").trim();
}

// What people call a city and what the geocoder calls it: «в Питере» is no village named Питер, «Петербург» alone
// finds only American towns.
const ALIASES = {
  "питер": "санкт-петербург", "петербург": "санкт-петербург", "спб": "санкт-петербург", "ленинград": "санкт-петербург",
  "мск": "москва", "екб": "екатеринбург", "нск": "новосибирск", "нижний": "нижний новгород",
  "новгород": "великий новгород",
};
const COUNTRY_ALIASES = {
  "америка": "сша", "штаты": "сша", "англия": "британия", "великобритания": "британия", "белоруссия": "беларусь",
};
// At most this many names in the set a found place must match, and this many geocoder queries for one place.
const MAX_NAMES = 64;
const MAX_QUERIES = 3;

// What to ask the geocoder for a place (in any case) — `first`, and `then` only if that finds nothing — and the
// names an answer may carry, each with its rank (0 the likeliest). The geocoder matches a query as a prefix of a
// name, so the last word goes as its stem: «нижний новгород» for «нижнем новгороде», «москв» for «москве» — one
// query finds «Москва» whatever the ending.
function candidates(place) {
  const text = normalize(place).replace(/[,.]/g, " ").trim();
  if (!/[а-я]/.test(text) || /[іїєґ]/.test(text) || home() === "uk") {
    // Not Russian: one query, any populated place it finds counts. A Ukrainian name loses its case ending first.
    const words = text.split(" ");
    if (/[а-яіїєґ]/.test(text)) words[words.length - 1] = ukrainianForm(words[words.length - 1]);
    const query = words.join(" ");
    return { first: query ? [query] : [], then: query !== text && text ? [text] : [], names: new Map(), latin: true };
  }
  const parts = text.split(/([\s-]+)/);
  const words = parts.filter((_, index) => index % 2 === 0);
  const joints = parts.filter((_, index) => index % 2 === 1).map((joint) => (joint.includes("-") ? "-" : " "));
  const join = (list) => list.map((word, index) => (index === 0 ? word : joints[index - 1] + word)).join("");
  // «Ростов-на-Дону», «Комсомольске-на-Амуре»: what follows «на» does not change.
  const at = words.indexOf("на", 1);
  const tail = at > 0 ? words.slice(at) : [];
  const changing = at > 0 ? words.slice(0, at) : words;
  const forms = changing.map((word, index) => wordForms(word, index === changing.length - 1 ? 2 : 3));
  const readings = combine(forms.map((word) => word.forms), MAX_NAMES);
  const names = new Map();
  for (const { parts: reading, rank } of readings) {
    const name = plain(join([...reading, ...tail]));
    if (!names.has(name)) names.set(name, rank);
  }
  for (const name of names.keys()) {
    if (ALIASES[name]) return { first: [ALIASES[name]], then: [], names: new Map([[plain(ALIASES[name]), 0]]), latin: false };
  }
  const last = forms[forms.length - 1];
  // A stem of one or two letters finds only names of exactly those letters («уф» for «Уфе»): the forms go instead,
  // the longer ones first.
  let queries = forms.length === 1 && last.stem.length < 3
    ? [...last.forms.filter((form) => form.length >= 3), ...last.forms.filter((form) => form.length === 2)]
    : combine(forms.slice(0, -1).map((word) => word.forms), MAX_QUERIES).map(({ parts: head }) => join([...head, last.stem]));
  // The likeliest whole name with its unchanging end first; the stem alone finds it among its prefixes too.
  if (tail.length > 0) queries.unshift(join([...readings[0].parts, ...tail]));
  queries = [...new Set(queries)].slice(0, MAX_QUERIES);
  // The likeliest query goes alone; the others only when it finds nothing.
  const first = queries.slice(0, 1);
  // «в Орле» → «Орёл», «в Ельце» → «Елец»: the vowel the case drops is not in the stem, so no prefix finds it — and
  // the stem's prefixes may hold a hamlet «Орла». Both go at once.
  if (forms.length === 1 && tail.length === 0 && last.stem.length <= 4 && /[^аеиоуыэюяь]л$|ьц$/.test(last.stem)) {
    const full = `${last.stem.slice(0, -1).replace(/ь$/, "")}е${last.stem.slice(-1)}`;
    first.push(full);
    names.set(full, 0);
  }
  return { first, then: queries.slice(1), names, latin: false };
}

// ---- Choosing among the geocoder's answers ----------------------------------------------------------------------

// How big a place is: its population, or a guess from its kind where GeoNames has none.
const KIND_SIZE = { PPLC: 100000, PPLA: 50000, PPLA2: 10000, PPLA3: 2000, PPLA4: 1000 };
function size(place) {
  if (Number(place.population) > 0) return Number(place.population);
  const kind = String(place.feature_code ?? "");
  return KIND_SIZE[kind] ?? (kind.startsWith("PPL") ? 100 : 1);
}

// The place meant, or null when none of the answers is one. Only a name that is one of the forms (exactly, or as its
// first words: «Ростов-на-Дону» for «Ростове») counts: «Москверо», which the geocoder offers for «Москве», does not.
// Of those an exact name weighs three times its size (a little less for a less likely form: «в Пушкине» is Пушкин,
// not Пушкино) and a place in Russia ten times — unless a country is named: then only places in it count. So
// «в Париже» is Paris, not the village in the Chelyabinsk region, and «в Ростове» is Rostov-on-Don, not a Ukrainian
// hamlet called Ростов. A Latin name (the time zone's «Moscow») matches the geocoder's Russian names in no form: any
// populated place it offers counts.
function choose(results, names, latin, countries) {
  let best = null;
  for (const place of results) {
    const name = plain(place.name);
    const rank = names.get(name);
    const exact = rank !== undefined;
    let partial = false;
    if (!exact && !latin) for (const wanted of names.keys()) if (name.startsWith(`${wanted} `)) { partial = true; break; }
    if (latin ? !String(place.feature_code ?? "").startsWith("PPL") : !exact && !partial) continue;
    if (countries && !countries.has(plain(place.country)) && !countries.has(plain(place.country_code))) continue;
    const weight = size(place) * (exact ? 3 / (1 + rank / 10) : 1) * (!countries && place.country_code === "RU" ? 10 : 1);
    if (!best || weight > best.weight) best = { place, weight };
  }
  return best
    ? { name: best.place.name, latitude: best.place.latitude, longitude: best.place.longitude, country: best.place.country_code ?? null }
    : null;
}

// A named country's forms: «во Франции» → франция, «в Америке» → сша.
function countryForms(country) {
  if (!country) return null;
  const { names } = candidates(country);
  const forms = new Set();
  for (const name of names.keys()) {
    forms.add(name);
    if (COUNTRY_ALIASES[name]) forms.add(COUNTRY_ALIASES[name]);
  }
  forms.add(plain(country));
  return forms;
}

// ---- The geocoder and its cache ---------------------------------------------------------------------------------

// The places found, in kv under one key: the newest CACHE_SIZE of them. A place not found is asked again after a day.
// The version changes with the rules of choosing: a place chosen by older rules is looked up again. 1.1.1 kept each
// place under its own `place:` key, chosen by the geocoder's first answer («Москве» → «Москверо»): those go.
const CACHE_KEY = "geo";
// 3: a place keeps its country (the units go by it).
const CACHE_VERSION = 3;
const CACHE_SIZE = 50;
const MISS_MS = 24 * 60 * 60 * 1000;
// The geocoder's share of the call's time: the forecast needs the rest.
const GEOCODE_MS = 1000;
const GEOCODE_COUNT = 10;

let oldCacheGone = false;

function knownPlaces() {
  if (!oldCacheGone) {
    oldCacheGone = true;
    try {
      for (const key of host.kv.keys("place:")) host.kv.delete(key);
    } catch {
      // Tried again on the next lookup.
      oldCacheGone = false;
    }
  }
  const cache = host.kv.get(CACHE_KEY);
  return cache?.v === CACHE_VERSION && cache.places && typeof cache.places === "object" ? cache.places : {};
}

function remember(key, entry) {
  const places = { ...knownPlaces(), [key]: { ...entry, at: Date.now() } };
  const kept = Object.keys(places).sort((a, b) => places[b].at - places[a].at).slice(0, CACHE_SIZE);
  try {
    host.kv.set(CACHE_KEY, { v: CACHE_VERSION, places: Object.fromEntries(kept.map((name) => [name, places[name]])) });
  } catch {
    // A full store costs only the next lookup.
  }
}

async function geocode(name, until, language) {
  const url = `${GEOCODE}?name=${encodeURIComponent(name)}&count=${GEOCODE_COUNT}&language=${encodeURIComponent(language)}&format=json`;
  const answer = await host.http.fetch(url, { timeoutMs: left(until) });
  if (!answer.ok) throw new Error(t("geocoderFailed", { status: answer.status }));
  return (await answer.json())?.results ?? [];
}

// The place's name and coordinates, or null when it is not found. The geocoder unreachable and nothing found —
// an exception: on a phrase the gateway's built-in skill answers then.
// A Russian name is looked up in Russian whatever the home's language: its case forms are matched against the
// geocoder's Russian names. A Latin one — in the home's language, and remembered per language but Russian.
async function locate(target, until) {
  if (target.coordinates) return target.coordinates;
  const { first, then, names, latin } = candidates(target.place);
  const language = latin ? home() : "ru";
  const key = `${plain(target.place)}${target.country ? `|${plain(target.country)}` : ""}${language === "ru" ? "" : `#${language}`}`.slice(0, 120);
  const known = knownPlaces()[key];
  if (known?.none && Date.now() - known.at < MISS_MS) return null;
  if (known && !known.none) return { name: known.name, latitude: known.latitude, longitude: known.longitude, country: known.country ?? null };
  if (first.length === 0) return null;
  const by = Math.min(until, Date.now() + GEOCODE_MS);
  const countries = countryForms(target.country);
  let failed = null;
  const ask = async (queries) => {
    const answers = await Promise.all(queries.map((query) => geocode(query, by, language).catch((error) => ((failed = error), []))));
    return choose(answers.flat(), names, latin, countries);
  };
  let found = await ask(first);
  if (!found && then.length > 0) found = await ask(then);
  if (found) remember(key, found);
  else if (failed) throw failed;
  else remember(key, { none: true });
  return found;
}

// ---- Units ------------------------------------------------------------------------------------------------------

// Countries that read °F and mph (Open-Meteo gives Puerto Rico, Guam and the other territories their own codes).
const IMPERIAL = new Set(["US", "LR", "PR", "GU", "VI", "AS", "MP", "UM"]);
// Homes whose metric wind is in metres per second; the rest say km/h.
const WIND_MS = new Set(["ru", "uk", "be"]);

// «imperial» or «metric»: the `units` setting, else by the place's country.
function unitsFor(place) {
  const own = String(host.settings.get("units") ?? "auto").trim().toLowerCase();
  if (own === "metric" || own === "imperial") return own;
  return IMPERIAL.has(String(place?.country ?? "").toUpperCase()) ? "imperial" : "metric";
}

// The wind's unit as Open-Meteo names it (and as the dictionary's key, but «kmh»).
function windUnit(units) {
  if (units === "imperial") return "mph";
  return WIND_MS.has(home()) ? "ms" : "kmh";
}

function unitQuery(units) {
  const wind = windUnit(units);
  return `&temperature_unit=${units === "imperial" ? "fahrenheit" : "celsius"}&wind_speed_unit=${wind === "kmh" ? "kmh" : wind}`;
}

// A temperature as said: «+5» in °C (as always), «41°F» in °F.
function degrees(value, units) {
  return units === "imperial" ? `${Math.round(Number(value))}°F` : signed(value);
}

// ---- Answers ----------------------------------------------------------------------------------------------------

// The weekday of a forecast's date (0 — Sunday).
const weekdayOf = (date) => new Date(`${date}T12:00:00`).getDay();

// `days`: 0 — now and today, 1 — tomorrow, 2 — the day after, 7 — the week, "weekend", { weekday } — the next one.
function describe(forecast, name, days, units) {
  const daily = forecast.daily;
  const dates = daily?.time ?? [];
  const day = (index) => {
    if (!daily || index >= dates.length) return "";
    const rain = daily.precipitation_probability_max?.[index];
    return t("day", {
      min: degrees(daily.temperature_2m_min[index], units),
      max: degrees(daily.temperature_2m_max[index], units),
      sky: codeText(daily.weather_code[index]),
      rain: rain ? t("rain", { n: rain }) : "",
    });
  };
  if (days === 1) return t("tomorrowSaid", { place: name, day: day(1) });
  if (days === 2) return t("daySaid", { place: name, when: t("dayAfter"), day: day(2) });
  if (days === 7 && daily) {
    return t("weekSaid", { place: name, days: dates.slice(0, 7).map((date, index) => `${t(`d${weekdayOf(date)}`)}: ${day(index)}`).join("; ") });
  }
  if (days === "weekend" && daily) {
    const start = dates.slice(0, 7).findIndex((date) => [6, 0].includes(weekdayOf(date)));
    if (start >= 0) {
      const shown = weekdayOf(dates[start]) === 6 && start + 1 < dates.length ? [start, start + 1] : [start];
      return t("weekendSaid", { place: name, days: shown.map((index) => `${t(`d${weekdayOf(dates[index])}`)}: ${day(index)}`).join("; ") });
    }
  }
  if (typeof days === "object" && days !== null && daily) {
    const index = dates.slice(0, 7).findIndex((date) => weekdayOf(date) === days.weekday);
    if (index >= 0) return t("daySaid", { place: name, when: t(`d${days.weekday}`), day: day(index) });
  }
  const now = forecast.current;
  const parts = [];
  if (now) {
    const wind = now.wind_speed_10m !== undefined ? t("windPart", { n: Math.round(now.wind_speed_10m), unit: t(windUnit(units)) }) : "";
    parts.push(t("nowPart", { temperature: degrees(now.temperature_2m, units), sky: codeText(now.weather_code), wind }));
  }
  if (daily) parts.push(t("todayPart", { day: day(0) }));
  return t("nowSaid", { place: name, parts: parts.join("; ") });
}

// Прогноз Open-Meteo; ответ с ошибкой — исключение: на фразу тогда отвечает встроенный навык.
async function fetchForecast(url, until) {
  const answer = await host.http.fetch(url, { timeoutMs: left(until) });
  if (!answer.ok) throw new Error(t("forecastFailed", { status: answer.status }));
  return answer.json();
}

function notFound(target) {
  return t("notFound", { place: target.shown });
}

// `now` is the temperature for the station's display, always in °C.
async function lookup(target, days) {
  const until = Date.now() + TIMEOUT;
  const place = await locate(target, until);
  if (!place) return { text: notFound(target), failed: "not_found" };
  const units = unitsFor(place);
  const url = `${FORECAST}?latitude=${place.latitude}&longitude=${place.longitude}` +
    "&current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m" +
    "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max" +
    `&timezone=auto&forecast_days=7${unitQuery(units)}`;
  const forecast = await fetchForecast(url, until);
  const temperature = forecast.current?.temperature_2m;
  const celsius = temperature === undefined ? undefined : units === "imperial" ? ((temperature - 32) * 5) / 9 : temperature;
  return { text: describe(forecast, place.name, days, units), now: days === 0 ? celsius : undefined };
}

async function usualPlace(request) {
  const own = String(host.settings.get("place") ?? "").trim();
  if (own) return own;
  const panel = await host.bus.call("system/home", "weather-place").catch(() => null);
  if (panel) return panel;
  const zone = String(request?.timezone ?? "").split("/").pop();
  return zone ? zone.replace(/_/g, " ") : null;
}

// Whether the text holds one of the words: whole words, a phrase word by word; a Turkish or Bengali weekday also
// with its suffix («cumaya», «শুক্রবারে»).
function holds(line, words, prefixes = false) {
  return words.some((word) => {
    const wanted = said(word, null);
    if (line.includes(` ${wanted} `)) return true;
    return prefixes && !wanted.includes(" ") && wanted.length >= 4 && PREFIX_WEEKDAYS.test(wanted) &&
      line.split(" ").some((token) => token.startsWith(wanted) && token.length - wanted.length <= 4);
  });
}

// When, in any of the languages: «завтра», «на неделю», «в пятницу»; «tomorrow», «on the weekend», «on friday»;
// «morgen», «am Freitag»; «pasado mañana», «el sábado»…
function daysOf(when) {
  const text = normalize(when);
  const line = ` ${said(when, null)} `;
  if (text.includes("выходн") || holds(line, WEEKEND_WORDS)) return "weekend";
  if (text.includes("недел") || holds(line, WEEK_WORDS)) return 7;
  if (holds(line, AFTER_TOMORROW_WORDS)) return 2;
  if (holds(line, TOMORROW_WORDS)) return 1;
  // Longer names first: «pazartesi» before «pazar», «cumartesi» before «cuma».
  const named = WEEKDAY_WORDS.flatMap((words, weekday) => words.map((word) => [word, weekday]))
    .sort((a, b) => b[0].length - a[0].length);
  for (const [word, weekday] of named) if (holds(line, [word], true)) return { weekday };
  return 0;
}

// The place said in a phrase, in the home's language: Russian by its case endings, English after «in», the others
// from the slot without their prepositions and words of time.
function heardPlace(when) {
  const language = home();
  const text = when ?? "";
  if (language === "ru" || language === "en") return placeIn(text) ?? englishPlaceIn(text);
  if (language !== "uk" && /[а-яё]/i.test(text)) return placeIn(text);
  return otherPlaceIn(text, language);
}

// Фраза: «какая погода завтра в москве», «what's the weather in london tomorrow», «Wetter in Berlin morgen».
export async function forecast({ when, request }) {
  let target = heardPlace(when);
  if (!target) {
    const usual = await usualPlace(request);
    if (!usual) return t("noCity");
    target = givenPlace(usual);
  }
  const answer = await lookup(target, daysOf(when ?? ""));
  return answer.now === undefined ? answer.text : { say: answer.text, display: { temperature: answer.now } };
}

// Инструмент weather_now — «Мозгу» и утреннему шоу. A failure is `{ok: false, error, text}` (error: «no_place»,
// «not_found»), the same in every language; the network failing throws. A forecast is a string.
export async function weatherNow({ place, when, timezone }) {
  const name = String(place ?? "").trim() || (await usualPlace({ timezone }));
  if (!name) return { ok: false, error: "no_place", text: t("noPlaceTool") };
  const answer = await lookup(givenPlace(name), daysOf(when ?? "now"));
  if (answer.failed) return { ok: false, error: answer.failed, text: answer.text };
  return answer.text;
}

// Виджет «Погода» на столе пульта (panel.js, docs/plans/desk.md): сейчас и три дня вперёд — данными, не словами.
// Прогноз держится 10 минут: стол перечитывает его с каждой переменой на шлюзе. Кэш помнит своё место: сменили город
// в плагине или в «Настройки» → «Подключения» → «Погода» — виджет сразу берёт новый.
const PANEL_TTL_MS = 10 * 60 * 1000;

export async function panelWeather() {
  const { _err, ...data } = await panelData();
  return data;
}

// The same, with `_err` (a dictionary key and params) beside the error text: the card words it itself.
async function panelData() {
  const until = Date.now() + TIMEOUT;
  const name = await usualPlace({});
  if (!name) return { place: null, error: t("noPlace"), _err: { key: "noPlace" } };
  // The data holds words in the home's language and numbers in the chosen units: either changed — read anew.
  const lang = host.i18n.locale;
  const own = String(host.settings.get("units") ?? "auto");
  const cached = host.kv.get("panel:weather:3");
  if (cached && cached.name === name && cached.lang === lang && cached.own === own && Date.now() - cached.at < PANEL_TTL_MS) return cached.data;
  const place = await locate(givenPlace(name), until);
  if (!place) return { place: name, error: t("notFound", { place: name }), _err: { key: "notFound", params: { place: name } } };
  const units = unitsFor(place);
  const url = `${FORECAST}?latitude=${place.latitude}&longitude=${place.longitude}` +
    "&current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,is_day" +
    "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max" +
    `&timezone=auto&forecast_days=4${unitQuery(units)}`;
  const forecast = await fetchForecast(url, until);
  const now = forecast.current ?? {};
  const daily = forecast.daily ?? {};
  const days = (daily.time ?? []).slice(1, 4).map((date, index) => ({
    date,
    label: index === 0 ? t("tomorrow") : t(`d${weekdayOf(date)}`),
    max: Math.round(daily.temperature_2m_max[index + 1]),
    min: Math.round(daily.temperature_2m_min[index + 1]),
    text: codeText(daily.weather_code[index + 1]),
    code: daily.weather_code[index + 1],
    rain: daily.precipitation_probability_max?.[index + 1] ?? null,
  }));
  const data = {
    place: place.name,
    units: units === "imperial" ? { temperature: "°F", wind: "mph" } : { temperature: "°C", wind: windUnit(units) === "ms" ? "m/s" : "km/h" },
    now: {
      temperature: Math.round(now.temperature_2m),
      feels: now.apparent_temperature === undefined ? null : Math.round(now.apparent_temperature),
      text: codeText(now.weather_code),
      code: now.weather_code,
      isDay: now.is_day === undefined ? null : now.is_day === 1,
      wind: now.wind_speed_10m === undefined ? null : Math.round(now.wind_speed_10m),
    },
    days,
  };
  host.kv.set("panel:weather:3", { at: Date.now(), name, lang, own, data });
  return data;
}

const STORM = [95, 96, 99];
const SNOW = [71, 73, 75, 77, 85, 86];
const RAIN = [51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 80, 81, 82];
const FOG = [45, 48];

// Значок дня в плитке.
function iconOf(code) {
  if (STORM.includes(code)) return "⛈";
  if (SNOW.includes(code)) return "❄";
  if (RAIN.includes(code)) return "🌧";
  if (FOG.includes(code)) return "🌫";
  if (code === 0) return "☀";
  if (code === 1 || code === 2) return "⛅";
  return "☁";
}

// Вид карточки по небу (docs/plugins/cards.md, «Вид»): сцена — что за окном, цвета — день или ночь, жара или мороз.
function skyLook(now) {
  const code = now.code ?? 3;
  const day = now.isDay !== false;
  if (STORM.includes(code)) return { scene: "storm", colors: ["#141a26", "#2c3748", "#46546a"] };
  if (SNOW.includes(code)) return { scene: "snow", colors: day ? ["#5a86c9", "#93bde9", "#cfe4fa"] : ["#16233f", "#2f4a73"] };
  if (RAIN.includes(code)) return { scene: "rain", colors: day ? ["#2d3e55", "#4b6987", "#6a8aa9"] : ["#101827", "#24344b"] };
  if (FOG.includes(code)) return { scene: "fog", colors: day ? ["#66727f", "#9ea9b6"] : ["#272e38", "#46505d"] };
  if (!day) return code <= 1 ? { scene: "stars", colors: ["#060a26", "#1c1950", "#3a2a73"] } : { scene: "clouds", colors: ["#0d152e", "#27314e"] };
  if (code <= 1) {
    if (now.temperature >= 28) return { scene: "sun", colors: ["#f08a4b", "#f4b860", "#8cc8f0"] };
    if (now.temperature <= -10) return { scene: "sun", colors: ["#3f6fbf", "#8dbbea", "#e3f0fd"] };
    return { scene: "sun", colors: ["#1f6fd6", "#58aef5", "#a6d8ff"] };
  }
  return { scene: "clouds", colors: code === 2 ? ["#3a74c4", "#7aaee4"] : ["#56687d", "#8c9fb4"] };
}

// Карточка на столе пульта (docs/plugins/cards.md): сейчас крупно, три дня плитками со значками, фон — живое небо
// за окном. Рисует пульт.
export async function weatherCard() {
  // Без прогноза — спокойное облачное небо.
  const quiet = { scene: "clouds", colors: ["#3a74c4", "#7aaee4"] };
  let data;
  try {
    data = await panelData();
  } catch (error) {
    return { empty: String(error?.message ?? error), look: quiet };
  }
  if (data.error) return { empty: data._err ? t(data._err.key, data._err.params) : data.error, look: quiet };
  const now = data.now;
  const imperial = data.units?.temperature === "°F";
  const unit = imperial ? "mph" : data.units?.wind === "km/h" ? "kmh" : "ms";
  const shown = (value) => (imperial ? `${value}°` : `${signed(value)}°`);
  const line = [codeText(now.code), now.wind !== null ? t("wind", { n: now.wind, unit: t(unit) }) : null, data.place].filter(Boolean).join(" · ");
  return {
    big: imperial ? `${now.temperature}°F` : `${signed(now.temperature)}°`,
    cap: line,
    tiles: data.days.map((day, index) => ({ label: index === 0 ? t("tomorrow") : t(`d${weekdayOf(day.date)}`), value: `${iconOf(day.code)} ${shown(day.max)}` })),
    look: skyLook(imperial ? { ...now, temperature: ((now.temperature - 32) * 5) / 9 } : now),
    say: `${data.place}: ${imperial ? `${now.temperature}°F` : `${signed(now.temperature)}°`}, ${now.text}.`,
  };
}
