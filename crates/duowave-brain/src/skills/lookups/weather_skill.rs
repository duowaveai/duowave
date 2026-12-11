//! The weather from an open API (Open-Meteo: no key): now, tomorrow or the week, for the place asked, the panel's
//! usual place («Дом» → «Коннекторы» → «Погода»), or the city of the station's time zone. The model puts the data into a short answer; the temperature
//! now goes to the display, as Yandex shows it.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use chrono::Datelike;
use futures::future::BoxFuture;
use regex::Regex;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::http::{get_json, Http, HttpGet};
use crate::config::WeatherConfig;
use crate::ear::Command;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::js;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};
use crate::skills::text::normalize;

/// WMO weather codes, as Open-Meteo gives them, and the ids of their words (`weather.sky.*` of the command packs).
const CODES: &[(&[i64], &str)] = &[
    (&[0], "clear"),
    (&[1], "mostly_clear"),
    (&[2], "partly_cloudy"),
    (&[3], "overcast"),
    (&[45, 48], "fog"),
    (&[51, 53, 55], "drizzle"),
    (&[56, 57], "freezing_drizzle"),
    (&[61], "light_rain"),
    (&[63], "rain"),
    (&[65], "heavy_rain"),
    (&[66, 67], "freezing_rain"),
    (&[71], "light_snow"),
    (&[73], "snow"),
    (&[75], "heavy_snow"),
    (&[77], "snow_grains"),
    (&[80, 81], "showers"),
    (&[82], "heavy_showers"),
    (&[85, 86], "snow_showers"),
    (&[95], "thunderstorm"),
    (&[96, 99], "thunderstorm_hail"),
];

/// The sky of a weather code in a language: «пасмурно», «overcast»; a code not known is `weather.sky.unknown`.
pub fn describe_code(code: f64, language: &str) -> String {
    let id = CODES
        .iter()
        .find(|(codes, _)| codes.iter().any(|known| *known as f64 == code))
        .map_or("unknown", |(_, id)| *id);
    commands::say(language, &format!("weather.sky.{id}"), &[])
}

/// `+12`, `-3`, `0`: a temperature as said.
fn signed(value: f64) -> String {
    format!("{}{}", if value > 0.0 { "+" } else { "" }, js::number_text(js::round(value)))
}

/// A number of the forecast: null reads as 0, a missing one as NaN, as the TS's arithmetic read them.
fn number(value: Option<&Value>) -> f64 {
    js::to_number(value)
}

/// A weather code as `includes` looks it up, without coercion: anything but a number (null where Open-Meteo has no
/// data, a string) is no code at all, not 0, «ясно».
fn code(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

#[derive(Debug, Clone, PartialEq)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
}

static COORDINATES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)\s*$").expect("a valid pattern")
});

/// The place said last in a question, by the words of its language: «в москве» → «москве», «in new york» → «new
/// york»; as its word may stand there.
pub fn place_in(text: Option<&str>, language: &str) -> Option<String> {
    commands::pack_or_english(language).words.place_in(&normalize(text.unwrap_or("")))
}

/// The usual place now: the panel's («Дом» → «Коннекторы» → «Погода»), read on every question; None: the city of the
/// station's time zone.
pub type PlaceSource = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// The household's language, else Russian: the usual place is looked up in it ahead of any question.
fn household() -> String {
    crate::locale::of_phrase(None, None, "")
}

pub struct WeatherSkill {
    config: WeatherConfig,
    place: PlaceSource,
    get: Arc<dyn HttpGet>,
    /// Places found, by the language their name is said in and the name asked: a city does not move, and its lookup
    /// is half the wait (~0,8 s of ~1,7 s).
    places: Mutex<HashMap<(String, String), Place>>,
}

impl WeatherSkill {
    /// By the station's time zone until `with_place` gives a usual place.
    pub fn new(config: WeatherConfig, get: Option<Arc<dyn HttpGet>>) -> WeatherSkill {
        WeatherSkill {
            config,
            place: Arc::new(|| None),
            get: get.unwrap_or_else(|| Arc::new(Http)),
            places: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_place(mut self, place: PlaceSource) -> WeatherSkill {
        self.place = place;
        self
    }

    /// Looks the usual place up ahead (the panel's place or the city of the station's time zone), in the household's
    /// language, so the first question after a restart waits for the forecast alone. Live (02.11): the lookup and the
    /// forecast took 2 s and the temperature missed the response. The lookup's task, when one started.
    pub fn prepare(self: &Arc<Self>, timezone: Option<&str>) -> Option<tokio::task::JoinHandle<()>> {
        let place = self.usual_place(timezone).filter(|place| !place.is_empty())?;
        let language = household();
        if self.places.lock().unwrap().contains_key(&(language.clone(), place.clone())) {
            return None;
        }
        tokio::runtime::Handle::try_current().ok()?;
        let weather = self.clone();
        Some(tokio::spawn(async move {
            let cancel = CancellationToken::new();
            let _ = tokio::time::timeout(Duration::from_secs(10), weather.locate(&place, &language, &cancel)).await;
        }))
    }

    async fn forecast(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let language = context.language.as_str();
        let param = |key: &str| intent.params.get(key).filter(|value| !value.is_null());
        let when = normalize(&param("when").or(param("day")).map(js::string_of).unwrap_or_default());
        let asked = match js::string_param(&intent.params, "place") {
            Some(place) => Some(place.to_string()),
            None => place_in(Some(&param("when").map(js::string_of).unwrap_or_default()), language),
        };
        let Some(place_name) =
            asked.or_else(|| self.usual_place(context.timezone.as_deref())).filter(|w| !w.is_empty())
        else {
            return Ok(Outcome::speech(commands::say(language, "weather.no_place", &[])));
        };
        let Some(place) = self.locate(&place_name, language, &context.cancel).await? else {
            return Ok(Outcome::speech(commands::say(language, "weather.not_found", &[("place", &place_name)])));
        };
        let url = format!(
            "{}?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m\
             &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
             &timezone=auto&forecast_days=7&wind_speed_unit=ms",
            self.config.forecast_url,
            js::number_text(place.latitude),
            js::number_text(place.longitude)
        );
        let forecast = get_json(self.get.as_ref(), &url, &context.cancel, Vec::new()).await?;
        let days = asked_days(&when, js::string_param(&intent.params, "day"), language);
        let text = describe(&forecast, &place.name, days, language);
        let current = forecast.get("current").filter(|current| js::truthy(Some(current)));
        let shown =
            current.filter(|_| days == 0).map(|now| Command::ShowTemperature(number(now.get("temperature_2m"))));
        let card = card_of(&forecast, &place.name, days, language, &text);
        Ok(Outcome {
            data: Some(text.clone()),
            speech: Some(text),
            commands: shown.into_iter().collect(),
            card,
            ..Outcome::default()
        })
    }

    fn usual_place(&self, timezone: Option<&str>) -> Option<String> {
        if let Some(location) = (self.place)() {
            return Some(location);
        }
        let city = timezone?.split('/').next_back()?;
        Some(city.replace('_', " "))
    }

    /// "lat,lon" as is, «Здесь» in the language asked; a name through geocoding, its name in that language, with the
    /// case endings of "в Москве" tried off.
    async fn locate(&self, place: &str, language: &str, cancel: &CancellationToken) -> anyhow::Result<Option<Place>> {
        if let Some(found) = COORDINATES.captures(place) {
            return Ok(Some(Place {
                name: commands::say(language, "weather.here", &[]),
                latitude: js::string_to_number(&found[1]),
                longitude: js::string_to_number(&found[2]),
            }));
        }
        let key = (language.to_string(), place.to_string());
        if let Some(known) = self.places.lock().unwrap().get(&key) {
            return Ok(Some(known.clone()));
        }
        let mut variants: Vec<String> = Vec::new();
        let ends = |end: char, with: &str| match place.strip_suffix(end) {
            Some(stem) => format!("{stem}{with}"),
            None => place.to_string(),
        };
        for variant in [place.to_string(), ends('е', "а"), ends('е', ""), ends('и', "ь")] {
            if !variants.contains(&variant) {
                variants.push(variant);
            }
        }
        for name in variants {
            let url = format!(
                "{}?name={}&count=1&language={}&format=json",
                self.config.geocode_url,
                js::encode_uri_component(&name),
                js::encode_uri_component(language)
            );
            let found = get_json(self.get.as_ref(), &url, cancel, Vec::new()).await?;
            if let Some(first) = found.get("results").and_then(Value::as_array).and_then(|results| results.first()) {
                let located = Place {
                    name: first.get("name").map(js::string_of).unwrap_or_else(|| "undefined".into()),
                    latitude: number(first.get("latitude")),
                    longitude: number(first.get("longitude")),
                };
                self.places.lock().unwrap().insert(key, located.clone());
                return Ok(Some(located));
            }
        }
        Ok(None)
    }
}

/// How many days are asked, by the words of the phrase's language or the tool's `day`: 7 the week; 1 tomorrow, and
/// the day after it too; 0 today.
fn asked_days(when: &str, day: Option<&str>, language: &str) -> usize {
    let words = &commands::pack_or_english(language).words;
    let said: Vec<&str> = when.split(' ').filter(|word| !word.is_empty()).collect();
    if words.says_week(when) || day == Some("week") {
        7
    } else if words.day_in(&said).is_some_and(|shift| shift >= 1) || day == Some("tomorrow") {
        1
    } else {
        0
    }
}

/// The forecast as a card of the kit's parts (docs/architecture/cards.md, «The sources and their doors»: a built-in
/// skill's `Outcome.card`): the temperature now (tomorrow's top for tomorrow), the place and the sky, then the next
/// three days as tiles. `say` is the forecast as said. None when the forecast has nothing to show.
fn card_of(forecast: &Value, name: &str, days: usize, language: &str, said: &str) -> Option<Value> {
    let daily = forecast.get("daily").filter(|daily| js::truthy(Some(daily)));
    let times: Vec<Value> =
        daily.and_then(|daily| daily.get("time")).and_then(Value::as_array).cloned().unwrap_or_default();
    let series = |key: &str, index: usize| daily.and_then(|daily| daily.get(key)).and_then(|values| values.get(index));
    let degrees = |value: f64| value.is_finite().then(|| format!("{}°", signed(value)));
    let current = forecast.get("current").filter(|current| js::truthy(Some(current)));
    let first = usize::from(days == 1);
    let (big, sky) = match current.filter(|_| days == 0) {
        Some(now) => (degrees(number(now.get("temperature_2m"))), code(now.get("weather_code"))),
        None => (degrees(number(series("temperature_2m_max", first))), code(series("weather_code", first))),
    };
    let big = big?;
    let sky = describe_code(sky, language);
    let weekdays = commands::list(language, "clock.weekdays");
    let weekday = |date: &Value| -> Option<String> {
        let date = chrono::NaiveDate::parse_from_str(&js::string_of(date), "%Y-%m-%d").ok()?;
        let name = weekdays.get(date.weekday().num_days_from_monday() as usize)?;
        let mut letters = name.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect())
    };
    let tiles: Vec<Value> = times
        .iter()
        .enumerate()
        .skip(first + 1)
        .take(3)
        .filter_map(|(index, date)| {
            let value = degrees(number(series("temperature_2m_max", index)))?;
            Some(json!({ "label": weekday(date)?, "value": value }))
        })
        .collect();
    let cap: String = if sky.is_empty() { name.to_string() } else { format!("{name} · {sky}") };
    let mut card = json!({ "big": big, "cap": cap.chars().take(120).collect::<String>(), "say": said });
    if !tiles.is_empty() {
        card["tiles"] = Value::Array(tiles);
    }
    Some(card)
}

/// The forecast as said, the place first: now and today, tomorrow, or the week.
fn describe(forecast: &Value, name: &str, days: usize, language: &str) -> String {
    let say = |id: &str, slots: &[(&str, &str)]| commands::say(language, id, slots);
    let daily = forecast.get("daily").filter(|daily| js::truthy(Some(daily)));
    let times: Vec<Value> =
        daily.and_then(|daily| daily.get("time")).and_then(Value::as_array).cloned().unwrap_or_default();
    let series = |key: &str, index: usize| daily.and_then(|daily| daily.get(key)).and_then(|values| values.get(index));
    let day = |index: usize| -> Option<String> {
        if daily.is_none() || index >= times.len() {
            return None;
        }
        let min = signed(number(series("temperature_2m_min", index)));
        let max = signed(number(series("temperature_2m_max", index)));
        let sky = describe_code(code(series("weather_code", index)), language);
        let rain = series("precipitation_probability_max", index);
        Some(if js::truthy(rain) {
            let rain = rain.map(js::string_of).unwrap_or_default();
            say("weather.day_rain", &[("min", &min), ("max", &max), ("sky", &sky), ("rain", &rain)])
        } else {
            say("weather.day", &[("min", &min), ("max", &max), ("sky", &sky)])
        })
    };
    if days == 1 {
        return match day(1) {
            Some(day) => say("weather.tomorrow", &[("place", name), ("day", &day)]),
            None => say("weather.no_forecast", &[("place", name)]),
        };
    }
    if days == 7 && daily.is_some() {
        let week: Vec<String> = times
            .iter()
            .take(7)
            .enumerate()
            .filter_map(|(index, date)| {
                day(index).map(|day| say("weather.week_day", &[("date", &js::string_of(date)), ("day", &day)]))
            })
            .collect();
        if week.is_empty() {
            return say("weather.no_forecast", &[("place", name)]);
        }
        return say("weather.week", &[("place", name), ("days", &week.join(" "))]);
    }
    let now = forecast.get("current").filter(|current| js::truthy(Some(current))).map(|now| {
        let temperature = signed(number(now.get("temperature_2m")));
        let sky = describe_code(code(now.get("weather_code")), language);
        let wind = now
            .get("wind_speed_10m")
            .map(|wind| js::round(number(Some(wind))))
            .filter(|wind| wind.is_finite() && *wind >= 0.0);
        match wind {
            Some(wind) => {
                let wind = commands::count(language, "weather.wind", wind as u64);
                say(
                    "weather.now_wind",
                    &[("place", name), ("temperature", &temperature), ("sky", &sky), ("wind", &wind)],
                )
            }
            None => say("weather.now", &[("place", name), ("temperature", &temperature), ("sky", &sky)]),
        }
    });
    match (now, day(0)) {
        (Some(now), Some(today)) => format!("{now} {}", say("weather.then_today", &[("day", &today)])),
        (Some(now), None) => now,
        (None, Some(today)) => say("weather.today", &[("place", name), ("day", &today)]),
        (None, None) => say("weather.no_forecast", &[("place", name)]),
    }
}

impl OwnSkill for WeatherSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Weather
    }

    fn verified(&self, _intent: &Intent) -> bool {
        true
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(self.forecast(intent, context))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::lookups::http::HttpText;
    use serde_json::json;

    /// Open-Meteo as far as the skill asks it: Москва by either name, named in the language asked; one forecast for
    /// everything.
    #[derive(Default)]
    struct OpenMeteo {
        asked: Mutex<Vec<String>>,
        /// Another forecast than the usual one.
        forecast: Option<Value>,
    }

    impl HttpGet for OpenMeteo {
        fn get(
            &self,
            url: String,
            _: Vec<(String, String)>,
            _: CancellationToken,
        ) -> BoxFuture<'static, anyhow::Result<HttpText>> {
            self.asked.lock().unwrap().push(url.clone());
            let text = if url.contains("geocoding") {
                let parsed = url::Url::parse(&url).unwrap();
                let query = |name: &str| {
                    parsed.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.to_lowercase())
                };
                if matches!(query("name").as_deref(), Some("москва" | "moscow")) {
                    let name = if query("language").as_deref() == Some("en") { "Moscow" } else { "Москва" };
                    json!({"results": [{"name": name, "latitude": 55.75, "longitude": 37.62}]})
                } else {
                    json!({})
                }
            } else {
                self.forecast.clone().unwrap_or_else(|| {
                    json!({
                        "current": {"temperature_2m": 12.4, "weather_code": 3, "wind_speed_10m": 3.2},
                        "daily": {
                            "time": ["2026-11-01", "2026-11-02"],
                            "weather_code": [3, 61],
                            "temperature_2m_max": [14, 9],
                            "temperature_2m_min": [6, 4],
                            "precipitation_probability_max": [10, 80],
                        },
                    })
                })
            };
            Box::pin(async move { Ok(HttpText { status: 200, text: text.to_string() }) })
        }
    }

    fn config() -> WeatherConfig {
        WeatherConfig {
            forecast_url: "https://api.example/forecast".into(),
            geocode_url: "https://geocoding.example/search".into(),
        }
    }

    fn context() -> ExecutionContext {
        let mut context = ExecutionContext::new("h:test", "2026-11-01T10:00:00Z".parse().unwrap());
        context.timezone = Some("Asia/Dubai".into());
        context.language = "ru".into();
        context
    }

    fn english() -> ExecutionContext {
        ExecutionContext { language: "en".into(), ..context() }
    }

    fn forecast(params: Value) -> Intent {
        Intent {
            capability: CapabilityName::Weather,
            action: "forecast".into(),
            params: params.as_object().cloned().unwrap(),
        }
    }

    #[tokio::test]
    async fn tells_the_weather_now_for_the_place_asked_its_case_ending_tried_off() {
        let skill = WeatherSkill::new(config(), Some(Arc::new(OpenMeteo::default())));
        assert_eq!(place_in(Some("завтра в москве"), "ru").as_deref(), Some("москве"));
        let outcome = skill.execute(&forecast(json!({"when": "в москве"})), &context()).await.unwrap();
        assert_eq!(
            outcome.data.as_deref(),
            Some("Москва: сейчас +12, пасмурно, ветер 3 м/с. Сегодня от +6 до +14, пасмурно, вероятность осадков 10%.")
        );
        // The temperature now on the display, as Yandex shows it.
        assert_eq!(outcome.commands.iter().map(Command::name).collect::<Vec<_>>(), ["show_temperature"]);
        // The chat's card (docs/plans/landing-chat-tasks.md §4.3): now large, the place and the sky, the next days.
        let card = outcome.card.unwrap();
        assert_eq!((card["big"].as_str(), card["cap"].as_str()), (Some("+12°"), Some("Москва · пасмурно")));
        assert_eq!(card["tiles"], json!([{ "label": "Понедельник", "value": "+9°" }]));
        assert_eq!(card["say"].as_str(), outcome.speech.as_deref());
    }

    #[tokio::test]
    async fn looks_a_place_up_once() {
        let get = Arc::new(OpenMeteo::default());
        let skill = WeatherSkill::new(config(), Some(get.clone()));
        skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        let asked = get.asked.lock().unwrap();
        assert!(asked.iter().filter(|url| url.contains("geocoding")).count() <= 1);
        assert_eq!(asked.iter().filter(|url| url.contains("forecast")).count(), 2);
    }

    #[tokio::test]
    async fn looks_the_usual_place_up_when_the_station_connects_so_the_first_question_waits_for_the_forecast_alone() {
        let get = Arc::new(OpenMeteo::default());
        let usual =
            Arc::new(WeatherSkill::new(config(), Some(get.clone())).with_place(Arc::new(|| Some("Москва".into()))));
        usual.prepare(Some("Asia/Bangkok")).unwrap().await.unwrap();
        get.asked.lock().unwrap().clear();
        let outcome = usual.execute(&forecast(json!({})), &context()).await.unwrap();
        assert!(outcome.data.unwrap().starts_with("Москва: сейчас +12"));
        let hosts: Vec<String> = get
            .asked
            .lock()
            .unwrap()
            .iter()
            .map(|url| url::Url::parse(url).unwrap().host_str().unwrap().to_string())
            .collect();
        assert_eq!(hosts, ["api.example"]);
        assert!(usual.prepare(Some("Asia/Bangkok")).is_none(), "known already");
    }

    #[tokio::test]
    async fn tells_tomorrow() {
        let skill = WeatherSkill::new(config(), Some(Arc::new(OpenMeteo::default())));
        let outcome =
            skill.execute(&forecast(json!({"place": "Москва", "day": "tomorrow"})), &context()).await.unwrap();
        assert_eq!(
            outcome.data.as_deref(),
            Some("Москва, завтра: от +4 до +9, небольшой дождь, вероятность осадков 80%.")
        );
        assert!(outcome.commands.is_empty());
        // A day word said: tomorrow, and the day after it too, as before.
        for when in ["завтра в москве", "послезавтра в москве"] {
            let said = skill.execute(&forecast(json!({"when": when})), &context()).await.unwrap();
            assert!(said.data.unwrap().starts_with("Москва, завтра: от +4 до +9"), "{when}");
        }
    }

    #[tokio::test]
    async fn tells_the_week_and_where_it_cannot_look() {
        let skill = WeatherSkill::new(config(), Some(Arc::new(OpenMeteo::default())));
        let week = skill.execute(&forecast(json!({"when": "на неделю в москве"})), &context()).await.unwrap();
        assert_eq!(
            week.data.as_deref(),
            Some("Москва, неделя: 2026-11-01: от +6 до +14, пасмурно, вероятность осадков 10%. 2026-11-02: от +4 до +9, небольшой дождь, вероятность осадков 80%.")
        );
        let here = skill.execute(&forecast(json!({"place": "55.7, 37.6"})), &context()).await.unwrap();
        assert!(here.data.unwrap().starts_with("Здесь: сейчас +12"));
        let nowhere = skill.execute(&forecast(json!({"place": "Нигде"})), &context()).await.unwrap();
        assert_eq!(nowhere.speech.as_deref(), Some("Города «Нигде» не нашлось."));
        let mut no_zone = context();
        no_zone.timezone = None;
        let unknown = skill.execute(&forecast(json!({})), &no_zone).await.unwrap();
        assert_eq!(unknown.speech.as_deref(), Some("Не знаю, для какого города узнать погоду."));
        assert_eq!(describe_code(99.0, "ru"), "гроза с градом");
        assert_eq!(describe_code(f64::NAN, "ru"), "погода без описания");
    }

    #[tokio::test]
    async fn answers_in_english_to_english() {
        let skill = WeatherSkill::new(config(), Some(Arc::new(OpenMeteo::default())));
        assert_eq!(place_in(Some("tomorrow in new york"), "en").as_deref(), Some("new york"));
        let now = skill.execute(&forecast(json!({"when": "in moscow"})), &english()).await.unwrap();
        assert_eq!(
            now.data.as_deref(),
            Some("Moscow: now +12, overcast, wind 3 meters per second. Today from +6 to +14, overcast, 10% chance of precipitation.")
        );
        assert_eq!(now.speech, now.data);
        for when in ["tomorrow in moscow", "the day after tomorrow in moscow"] {
            let tomorrow = skill.execute(&forecast(json!({"when": when})), &english()).await.unwrap();
            assert_eq!(
                tomorrow.data.as_deref(),
                Some("Moscow, tomorrow: from +4 to +9, light rain, 80% chance of precipitation."),
                "{when}"
            );
        }
        let week = skill.execute(&forecast(json!({"when": "this week in moscow"})), &english()).await.unwrap();
        assert_eq!(
            week.data.as_deref(),
            Some("Moscow, this week: 2026-11-01: from +6 to +14, overcast, 10% chance of precipitation. 2026-11-02: from +4 to +9, light rain, 80% chance of precipitation.")
        );
        // The place's name in the language asked: the same place, looked up for each language.
        let russian = skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        assert!(russian.data.unwrap().starts_with("Москва: сейчас +12"));
        let english_name = skill.execute(&forecast(json!({"place": "Москва"})), &english()).await.unwrap();
        assert!(english_name.data.unwrap().starts_with("Moscow: now +12"));
        let here = skill.execute(&forecast(json!({"place": "55.7, 37.6"})), &english()).await.unwrap();
        assert!(here.data.unwrap().starts_with("Here: now +12"));
        let nowhere = skill.execute(&forecast(json!({"place": "Nowhere"})), &english()).await.unwrap();
        assert_eq!(nowhere.speech.as_deref(), Some("I couldn't find a city called Nowhere."));
        let mut no_zone = english();
        no_zone.timezone = None;
        let unknown = skill.execute(&forecast(json!({})), &no_zone).await.unwrap();
        assert_eq!(unknown.speech.as_deref(), Some("I don't know which city to check the weather for."));
        assert_eq!(describe_code(99.0, "en"), "thunderstorm with hail");
        assert_eq!(describe_code(f64::NAN, "en"), "conditions unknown");
    }

    #[tokio::test]
    async fn says_the_wind_in_the_plural_form_of_its_number() {
        let calm = json!({"current": {"temperature_2m": -2.6, "weather_code": 0, "wind_speed_10m": 0.6}});
        let skill =
            WeatherSkill::new(config(), Some(Arc::new(OpenMeteo { forecast: Some(calm), ..OpenMeteo::default() })));
        let one = skill.execute(&forecast(json!({"place": "Москва"})), &english()).await.unwrap();
        assert_eq!(one.data.as_deref(), Some("Moscow: now -3, clear, wind 1 meter per second."));
        let one = skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        assert_eq!(one.data.as_deref(), Some("Москва: сейчас -3, ясно, ветер 1 м/с."));
    }

    #[test]
    fn every_reply_and_sky_word_is_in_both_packs() {
        let lines = [
            "no_place",
            "not_found",
            "here",
            "now",
            "now_wind",
            "then_today",
            "today",
            "tomorrow",
            "week",
            "week_day",
            "no_forecast",
            "day",
            "day_rain",
        ];
        let skies = CODES.iter().map(|(_, id)| *id).chain(["unknown"]).map(|id| format!("sky.{id}"));
        for id in lines.map(str::to_string).into_iter().chain(skies) {
            for language in ["ru", "en"] {
                let pack = commands::pack(language).unwrap();
                assert!(pack.say.line(&format!("weather.{id}")).is_some(), "{language}: weather.{id}");
            }
        }
        for language in ["ru", "en"] {
            assert!(commands::pack(language).unwrap().say.plural("weather.wind", language, 5).is_some(), "{language}");
        }
        assert_eq!(commands::count("ru", "weather.wind", 5), "5 м/с");
        assert_eq!(commands::count("en", "weather.wind", 5), "5 meters per second");
    }

    #[tokio::test]
    async fn says_today_alone_without_the_weather_now_and_nothing_made_up_without_a_forecast() {
        let today = json!({
            "daily": {"time": ["2026-11-01"], "weather_code": [0], "temperature_2m_max": [3], "temperature_2m_min": [-1]},
        });
        let get = Arc::new(OpenMeteo { forecast: Some(today), ..OpenMeteo::default() });
        let skill = WeatherSkill::new(config(), Some(get));
        let said = skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        assert_eq!(said.data.as_deref(), Some("Москва: сегодня от -1 до +3, ясно."));
        let tomorrow = skill.execute(&forecast(json!({"place": "Москва", "day": "tomorrow"})), &english()).await;
        assert_eq!(tomorrow.unwrap().data.as_deref(), Some("There's no forecast for Moscow."));
        let empty = json!({"daily": {"time": []}});
        let get = Arc::new(OpenMeteo { forecast: Some(empty), ..OpenMeteo::default() });
        let skill = WeatherSkill::new(config(), Some(get));
        let week = skill.execute(&forecast(json!({"place": "Москва", "day": "week"})), &context()).await;
        assert_eq!(week.unwrap().data.as_deref(), Some("Москва: прогноза нет."));
    }

    #[tokio::test]
    async fn says_a_weather_code_open_meteo_has_no_data_for_as_none_not_as_clear() {
        let gaps = json!({
            "current": {"temperature_2m": 5, "weather_code": null},
            "daily": {
                "time": ["2026-11-01", "2026-11-02"],
                "weather_code": [3, null],
                "temperature_2m_max": [9, 9],
                "temperature_2m_min": [4, 4],
            },
        });
        let get = Arc::new(OpenMeteo { forecast: Some(gaps), ..OpenMeteo::default() });
        let skill = WeatherSkill::new(config(), Some(get));
        let tomorrow =
            skill.execute(&forecast(json!({"place": "Москва", "day": "tomorrow"})), &context()).await.unwrap();
        assert_eq!(tomorrow.data.as_deref(), Some("Москва, завтра: от +4 до +9, погода без описания."));
        let today = skill.execute(&forecast(json!({"place": "Москва"})), &context()).await.unwrap();
        assert_eq!(
            today.data.as_deref(),
            Some("Москва: сейчас +5, погода без описания. Сегодня от +4 до +9, пасмурно.")
        );
        // `includes` does not coerce: a code in a string is none either.
        assert_eq!(describe_code(code(Some(&json!("3"))), "ru"), "погода без описания");
        assert_eq!(describe_code(code(Some(&json!(3))), "ru"), "пасмурно");
    }
}
