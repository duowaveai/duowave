//! Cards (docs/plans/bus.md, «Пульт»): a desk widget as data. An app's function returns a card — a number with its
//! change, a caption, rows, a line, tiles, a picture, a 3D model, clocks, countdown rings, shares, buttons, a field —
//! and the
//! panel draws it with its own parts. No code of the app runs in the panel, so a card is safe, light, and the same
//! card can be shown anywhere: the desk, a phone, a chat, or said aloud (`speech`).
//!
//! The parts are fixed: an app cannot invent one. A part a widget needs and the set lacks is either a window (its own
//! drawing) or a new part added here and in the panel (`panel/src/cards/`) once, for everyone.
//!
//! A card's `look` paints the whole widget: its colours as a gradient, a picture of its own behind, and a living scene
//! the panel draws — rain, snow, the sun, stars, waves. The scenes are the panel's too: an app names one, never draws it.
//!
//! Two parts came with the agents' cards (docs/plans/own-agent/result-cards.md, «New card parts»), for everyone: `items`,
//! the things found — films, goods, tickets — each a row with its picture, its link and one button, and `file`, a file
//! of the home's folders that the computer opens with its own program or that goes into «Документы» as a copy.
use serde_json::{Map, Value};

/// The parts a card may have, with what each is for: the workshop's agent reads this list.
pub const PARTS: &[(&str, &str)] = &[
    ("big", "крупное число или слово: «92,40 ₽», «+7°»"),
    ("delta", "изменение: {text, tone: up|down|flat}"),
    ("cap", "подпись под числом"),
    ("line", "линия: {points: [числа], area?: true} — до 200 точек"),
    ("bars", "столбики: {points: [числа], labels?: [строки]} — до 60"),
    ("tiles", "плитки: [{label, value}] — до 8, как дни погоды"),
    ("picture", "картинка: из своей папки {name} или из папки дома по связи {address: files/…}, caption?"),
    (
        "model3d",
        "3D-модель .glb, её крутят пальцем: из своей папки {name} или из папки дома {address: files/…}, poster?: \
{name} — картинка, пока модель грузится и где 3D нет, caption?",
    ),
    ("clocks", "часы: [{label, offset: минуты от UTC}] — до 6, тикают в пульте"),
    ("rings", "кольца с отсчётом: [{label, endsAt: время ISO, total?: секунды}] — до 6"),
    ("shares", "полоса долей: {parts: [{label, value}]} — до 6"),
    ("rows", "строки: [{text, value?, time?, delta?, mark?, tap?, with?}] — до 50"),
    (
        "items",
        "вещи с картинкой и ссылкой: [{title, sub?, value?, picture?: {name} или {address: files/…}, link?: https://…, \
button?: {text, tap: функция, with?}}] — до 10, как фильмы, товары, билеты",
    ),
    ("file", "файл из папок дома, его открывают на компьютере и кладут в «Документы»: {address: files/…, title?, size?: байты}"),
    ("progress", "полоска: {value: 0…1, text?}"),
    ("input", "поле: {placeholder, submit: функция, max?}"),
    ("buttons", "кнопки: [{text, tap: функция, with?, ink?}] — до 4"),
    ("choice", "выбор: {options: [{id, text}], selected, tap: функция}"),
    ("toggle", "переключатель: {text, on, tap: функция}"),
    ("empty", "что сказать, когда показывать нечего"),
    ("say", "своя фраза для голоса"),
    (
        "look",
        "вид всего виджета: {scene?: сцена ниже, colors?: [\"#rrggbb\"] — 1–3 цвета градиента фона, picture?: {name} или \
{address: files/…} — фото фоном, ink?: light|dark — светлый текст (по умолчанию) или тёмный на светлом фоне}",
    ),
];

/// The living scenes behind a card (`look.scene`), drawn by the panel, with what each suits.
pub const SCENES: &[(&str, &str)] = &[
    ("sun", "солнце с лучами и бликами — ясно, утро, лето, хорошие новости"),
    ("clouds", "плывущие облака — облачно, спокойно"),
    ("rain", "дождь"),
    ("storm", "гроза: ливень и вспышки молний"),
    ("snow", "снег"),
    ("fog", "туман"),
    ("stars", "мерцающие звёзды и падающая — ночь, вечер, сон"),
    ("aurora", "северное сияние — музыка, отдых, медитация"),
    ("waves", "волны — звук, радио, море, ровный поток"),
    ("bubbles", "всплывающие пузырьки — покупки, вода, лёгкие списки"),
    ("sparkles", "искры — деньги, награды, праздник"),
    ("grid", "неоновая сетка и закат — ретро, аркада, техника; когда неон к месту"),
];

/// `#rgb` or `#rrggbb`.
fn color_ok(value: &Value) -> bool {
    value.as_str().is_some_and(|color| {
        let digits = color.strip_prefix('#').unwrap_or("");
        matches!(digits.len(), 3 | 6) && digits.chars().all(|c| c.is_ascii_hexdigit())
    })
}

/// How bright a colour is to the eye (WCAG): 0 — black, 1 — white.
fn luminance(color: &str) -> Option<f64> {
    let digits = color.strip_prefix('#')?;
    let full: String = if digits.len() == 3 { digits.chars().flat_map(|c| [c, c]).collect() } else { digits.into() };
    let channel = |at: usize| -> Option<f64> {
        let value = f64::from(u8::from_str_radix(full.get(at..at + 2)?, 16).ok()?) / 255.0;
        Some(if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

/// Whether the text of a look reads on all its colours: white text on a light edge, dark text on a dark one, or a
/// gradient from dark to very light (no one text colour fits both edges) does not. The panel shades such an edge, but
/// a look should not need it.
fn unreadable(look: &Map<String, Value>) -> bool {
    let levels: Vec<f64> = look
        .get("colors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(luminance)
        .collect();
    let (Some(low), Some(high)) = (levels.iter().copied().reduce(f64::min), levels.iter().copied().reduce(f64::max))
    else {
        return false;
    };
    match look.get("ink").and_then(Value::as_str) {
        Some("dark") => low < 0.18,
        Some(_) => high > 0.55,
        None => high > 0.7 && low < 0.25,
    }
}

/// What is wrong with a card's `look`, in words for the agent; None — the panel paints it.
fn look_problem(look: &Value) -> Option<String> {
    let Some(fields) = look.as_object() else {
        return Some(crate::tr!("look: объект {scene?, colors?, picture?, ink?}"));
    };
    for (name, value) in fields {
        let fine = match name.as_str() {
            "scene" => value.as_str().is_some_and(|scene| SCENES.iter().any(|(known, _)| *known == scene)),
            "colors" => {
                value.as_array().is_some_and(|colors| (1..=3).contains(&colors.len()) && colors.iter().all(color_ok))
            }
            "ink" => matches!(value.as_str(), Some("light" | "dark")),
            "picture" => picture_ok(value),
            _ => false,
        };
        if !fine {
            return Some(match name.as_str() {
                "scene" => crate::tr!(
                    "look.scene: одна из сцен — {scenes}",
                    scenes = SCENES.iter().map(|(scene, _)| *scene).collect::<Vec<_>>().join(", ")
                ),
                "colors" => crate::tr!("look.colors: 1–3 цвета \"#rrggbb\""),
                "ink" => crate::tr!("look.ink: light или dark"),
                "picture" => crate::tr!("look.picture: {name: имя файла в своей папке} или {address: files/…}"),
                other => crate::tr!("look: нет поля «{other}» — scene, colors, picture, ink", other = other),
            });
        }
    }
    unreadable(fields).then(|| {
        crate::tr!(
            "look.colors: на одном краю текст не прочтётся — возьмите цвета ближе по яркости; светлый фон — ink: dark"
        )
    })
}

/// A picture of the app's own folder (`name`) or of the home's folders by a link (`address: files/…`).
fn picture_ok(value: &Value) -> bool {
    let named = value.get("name").is_some_and(|name| text_ok(name, 200));
    let addressed = value
        .get("address")
        .and_then(Value::as_str)
        .is_some_and(|address| address.starts_with("files/") && crate::bus::Address::parse(address).is_ok());
    named || addressed
}

/// A 3D model (`model3d`): a `.glb` (glTF binary, the one format every 3D tool writes) found as a picture is, a
/// poster picture to show before it loads and where 3D cannot run, a caption. The size (up to 20 MB) is the panel's
/// to keep: a card names its file, it does not carry it.
fn model3d_ok(value: &Value) -> bool {
    let file = value.get("address").or_else(|| value.get("name")).and_then(Value::as_str).unwrap_or_default();
    let glb = file.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("glb"));
    let poster = value.get("poster").is_none_or(picture_ok);
    let caption = value.get("caption").is_none_or(|caption| text_ok(caption, 300));
    picture_ok(value) && glb && poster && caption
}

fn text_ok(value: &Value, max: usize) -> bool {
    value.as_str().is_some_and(|text| text.chars().count() <= max)
}

/// A string with words in it, `max` characters at most.
fn words_ok(value: &Value, max: usize) -> bool {
    value.as_str().is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= max)
}

fn function_ok(value: &Value) -> bool {
    value.as_str().is_some_and(crate::plugins::manifest::identifier)
}

/// The most things `items` lists: a few to choose from, not a catalogue.
const ITEMS_MOST: usize = 10;
/// The longest title of a thing, its line under it, its value and its button's words, in characters.
const THING_TITLE_MOST: usize = 120;
const THING_SUB_MOST: usize = 200;
const THING_VALUE_MOST: usize = 40;
const THING_BUTTON_MOST: usize = 40;
/// The longest link of a thing, in characters.
const LINK_MOST: usize = 2000;
/// The longest title of a `file`.
const FILE_TITLE_MOST: usize = 200;

/// A link a person may follow from a card: `https://` to a site, one line, 2000 characters at most. The panel opens it
/// in the person's own browser; no other scheme opens from a card.
fn link_ok(value: &Value) -> bool {
    value.as_str().is_some_and(|link| {
        link.starts_with("https://")
            && link.chars().count() <= LINK_MOST
            && !link.chars().any(|c| c.is_whitespace() || c.is_control())
            && url::Url::parse(link).is_ok_and(|url| url.host_str().is_some_and(|host| !host.is_empty()))
    })
}

/// What is wrong with one of `items`, the first thing found: the field and why (none: the item as a whole). One line an
/// item, as the other lists say it: «items[2].link: только https://».
fn thing_problem(item: &Value) -> Option<(Option<&'static str>, String)> {
    let Some(fields) = item.as_object() else {
        return Some((None, crate::tr!("{title, sub?, value?, picture?, link?, button?}")));
    };
    // A field left out or `null` is not given.
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    if !given("title").is_some_and(|title| words_ok(title, THING_TITLE_MOST)) {
        return Some((Some("title"), crate::tr!("нужна строка до {max} знаков", max = THING_TITLE_MOST)));
    }
    for (name, max) in [("sub", THING_SUB_MOST), ("value", THING_VALUE_MOST)] {
        if given(name).is_some_and(|text| !text_ok(text, max)) {
            return Some((Some(name), crate::tr!("строка до {max} знаков", max = max)));
        }
    }
    if given("picture").is_some_and(|picture| !picture_ok(picture)) {
        return Some((Some("picture"), crate::tr!("{name: имя файла в своей папке} или {address: files/…}")));
    }
    if given("link").is_some_and(|link| !link_ok(link)) {
        return Some((Some("link"), crate::tr!("только https://")));
    }
    let button_ok = |button: &Value| {
        button.get("text").is_some_and(|text| words_ok(text, THING_BUTTON_MOST))
            && button.get("tap").is_some_and(function_ok)
    };
    if given("button").is_some_and(|button| !button_ok(button)) {
        let why = crate::tr!("{text до {max} знаков, tap: функция, with?}", max = THING_BUTTON_MOST);
        return Some((Some("button"), why));
    }
    None
}

/// Whether an address is a file of the home's folders, `files/<place>/<folder>/…/<name>`, of no app's and no person's
/// own folder: a card's file is shown to the people of the chat and opened on the computer. Which places there are is
/// the files provider's to say (bus/providers/files/places.rs): a new one, as the works' `files/work/<id>`, passes as it
/// comes, and the routes that open and copy the file ask the provider again (client/files.rs).
fn home_file(address: &crate::bus::Address) -> bool {
    let parts: Vec<&str> = address.segments().collect();
    address.kind() == crate::bus::address::FILES && parts.len() >= 3 && !matches!(parts[0], "app" | "person")
}

/// What is wrong with a card's `file`, in words for the agent; None — the panel draws it.
fn file_problem(file: &Value) -> Option<String> {
    let shape = || crate::tr!("file: {address: files/…/имя файла, title?, size?: байты}");
    let Some(fields) = file.as_object() else { return Some(shape()) };
    let address = fields.get("address").and_then(Value::as_str).map(crate::bus::Address::parse);
    match address {
        Some(Ok(address)) if home_file(&address) => {}
        Some(Ok(_)) => {
            return Some(crate::tr!("file.address: файл из папок дома, не из папки приложения и не из личной"))
        }
        _ => return Some(shape()),
    }
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    if given("title").is_some_and(|title| !text_ok(title, FILE_TITLE_MOST)) {
        return Some(format!("file.title: {}", crate::tr!("строка до {max} знаков", max = FILE_TITLE_MOST)));
    }
    if given("size").is_some_and(|size| size.as_u64().is_none()) {
        return Some(crate::tr!("file.size: целое число байт"));
    }
    None
}

/// Checks a card part by part; every problem in words for the agent and the author. Empty: a card the panel draws.
pub fn check(card: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(fields) = card.as_object() else {
        return vec![crate::tr!("карточка — объект")];
    };
    let mut problem = |text: String| problems.push(text);
    for (name, value) in fields {
        match name.as_str() {
            "big" | "cap" | "empty" => {
                if !text_ok(value, 300) {
                    problem(crate::tr!("{name}: строка до 300 знаков", name = name));
                }
            }
            "say" => {
                if !text_ok(value, 1000) {
                    problem(crate::tr!("say: строка до 1000 знаков"));
                }
            }
            "delta" => {
                let tone = value.get("tone").and_then(Value::as_str).unwrap_or("flat");
                if !value.get("text").is_some_and(|text| text_ok(text, 80)) || !matches!(tone, "up" | "down" | "flat") {
                    problem(crate::tr!("delta: {text, tone: up|down|flat}"));
                }
            }
            "line" | "bars" => {
                let max = if name == "line" { 200 } else { 60 };
                let points = value.get("points").and_then(Value::as_array);
                if !points.is_some_and(|points| points.len() <= max && points.iter().all(Value::is_number)) {
                    problem(crate::tr!("{name}: points — до {max} чисел", name = name, max = max));
                }
            }
            "tiles" | "clocks" | "rings" | "rows" | "buttons" => {
                let max = match name.as_str() {
                    "tiles" => 8,
                    "clocks" | "rings" => 6,
                    "rows" => 50,
                    _ => 4,
                };
                match value.as_array() {
                    Some(items) if items.len() <= max => {
                        for (index, item) in items.iter().enumerate() {
                            if let Some(why) = item_problem(name, item) {
                                problem(format!("{name}[{index}]: {why}"));
                            }
                        }
                    }
                    _ => problem(crate::tr!("{name}: список до {max}", name = name, max = max)),
                }
            }
            "items" => match value.as_array() {
                Some(items) if items.len() <= ITEMS_MOST => {
                    for (index, item) in items.iter().enumerate() {
                        if let Some((field, why)) = thing_problem(item) {
                            problem(match field {
                                Some(field) => format!("items[{index}].{field}: {why}"),
                                None => format!("items[{index}]: {why}"),
                            });
                        }
                    }
                }
                _ => problem(crate::tr!("{name}: список до {max}", name = name, max = ITEMS_MOST)),
            },
            "file" => {
                if let Some(why) = file_problem(value) {
                    problem(why);
                }
            }
            "picture" => {
                if !picture_ok(value) {
                    problem(crate::tr!("picture: {name: имя файла в своей папке} или {address: files/…}, caption?"));
                }
            }
            "model3d" => {
                if !model3d_ok(value) {
                    problem(crate::tr!(
                        "model3d: {name: файл .glb в своей папке} или {address: files/….glb}, poster?: {name}, caption?"
                    ));
                }
            }
            "look" => {
                if let Some(why) = look_problem(value) {
                    problem(why);
                }
            }
            "shares" => {
                let parts = value.get("parts").and_then(Value::as_array);
                let fine = parts.is_some_and(|parts| {
                    parts.len() <= 6
                        && parts.iter().all(|part| {
                            part.get("label").is_some_and(|label| text_ok(label, 40))
                                && part.get("value").is_some_and(Value::is_number)
                        })
                });
                if !fine {
                    problem(crate::tr!("shares: {parts: [{label, value}]} — до 6"));
                }
            }
            "progress" => {
                let fine = value.get("value").and_then(Value::as_f64).is_some_and(|share| (0.0..=1.0).contains(&share));
                if !fine {
                    problem(crate::tr!("progress: {value: 0…1, text?}"));
                }
            }
            "input" => {
                if !value.get("submit").is_some_and(function_ok) {
                    problem(crate::tr!("input: {placeholder, submit: имя функции}"));
                }
            }
            "choice" => {
                let options = value.get("options").and_then(Value::as_array);
                let fine = options.is_some_and(|options| {
                    options.len() <= 8
                        && options.iter().all(|option| option.get("id").is_some() && option.get("text").is_some())
                });
                if !fine || !value.get("tap").is_some_and(function_ok) {
                    problem(crate::tr!("choice: {options: [{id, text}] до 8, selected, tap: функция}"));
                }
            }
            "toggle" => {
                if !value.get("on").is_some_and(Value::is_boolean) || !value.get("tap").is_some_and(function_ok) {
                    problem(crate::tr!("toggle: {text, on: да/нет, tap: функция}"));
                }
            }
            other => problem(crate::tr!(
                "нет такой детали: «{other}» — детали карточки: {parts}; своё рисование — окошко",
                other = other,
                parts = PARTS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
            )),
        }
    }
    problems
}

fn item_problem(part: &str, item: &Value) -> Option<String> {
    let fields = item.as_object()?;
    let tap = fields.get("tap");
    if tap.is_some_and(|tap| !function_ok(tap)) {
        return Some(crate::tr!("tap — имя функции"));
    }
    match part {
        "tiles" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("value").is_some_and(|text| text_ok(text, 40)))
        .then(|| crate::tr!("{label, value}")),
        "clocks" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("offset").and_then(Value::as_i64).is_some_and(|offset| offset.abs() <= 14 * 60))
        .then(|| crate::tr!("{label, offset: минуты от UTC}")),
        "rings" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("endsAt").is_some_and(Value::is_string))
        .then(|| crate::tr!("{label, endsAt: время ISO}")),
        "rows" => (!fields.get("text").is_some_and(|text| text_ok(text, 200)))
            .then(|| crate::tr!("{text, value?, time?, mark?, tap?}")),
        "buttons" => (!fields.get("text").is_some_and(|text| text_ok(text, 40)) || tap.is_none())
            .then(|| crate::tr!("{text, tap: функция}")),
        _ => None,
    }
}

/// The functions a card's buttons, rows, things, field and switches call: each must be among the app's `panel.calls`.
pub fn functions(card: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let mut take = |value: Option<&Value>| {
        if let Some(name) = value.and_then(Value::as_str) {
            if !found.iter().any(|known: &String| known == name) {
                found.push(name.to_string());
            }
        }
    };
    for list in ["rows", "buttons"] {
        for item in card.get(list).and_then(Value::as_array).into_iter().flatten() {
            take(item.get("tap"));
        }
    }
    for item in card.get("items").and_then(Value::as_array).into_iter().flatten() {
        take(item.get("button").and_then(|button| button.get("tap")));
    }
    take(card.get("input").and_then(|input| input.get("submit")));
    take(card.get("choice").and_then(|choice| choice.get("tap")));
    take(card.get("toggle").and_then(|toggle| toggle.get("tap")));
    found
}

/// A card said aloud: its own `say`, or what it shows in a few sentences (the station without a screen, «что на
/// карточке»): up to five rows and five things by their titles. Never longer than a short answer.
pub fn speech(title: &str, card: &Value) -> String {
    if let Some(say) = own_words(card) {
        return say.to_string();
    }
    shown(title, card, Reader::Voice)
}

/// A card for «Мозг» to answer from (its tool `app_card`, clean-path check 19.11: «какие новинки?» about an app was
/// answered «смотрите на столе»): its own phrase, when it has one, and what it shows — the number, the caption, up to
/// ten rows, up to ten things with their lines, values and links, the tiles, the file —, so a question about the data
/// is answered with the data, and «дай ссылки» with the links.
pub fn for_model(title: &str, card: &Value) -> String {
    let data = shown(title, card, Reader::Model);
    match own_words(card) {
        Some(say) => format!("{say}\n{data}"),
        None => data,
    }
}

/// The card's own phrase for the voice (`say`), when it has one.
fn own_words(card: &Value) -> Option<&str> {
    card.get("say").and_then(Value::as_str).map(str::trim).filter(|say| !say.is_empty())
}

/// Who a card is read to: the voice says a few things short, «Мозг» takes up to ten with what each of them has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reader {
    Voice,
    Model,
}

impl Reader {
    /// Rows and things read, at most.
    fn things(self) -> usize {
        match self {
            Reader::Voice => 5,
            Reader::Model => 10,
        }
    }

    /// Characters, at most: a short answer aloud; for the model, room for ten things with their links.
    fn most(self) -> usize {
        match self {
            Reader::Voice => 600,
            Reader::Model => 4000,
        }
    }
}

/// A text of a card, trimmed; none when it is empty.
fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// Names in a row as one says them: «A», «B» и «C»; past those read, «A», «B» и ещё 3.
fn in_a_row(names: &[String], more: usize) -> String {
    match names {
        [] => String::new(),
        [one] if more == 0 => one.clone(),
        [first @ .., last] if more == 0 => crate::tr!("{list} и {last}", list = first.join(", "), last = last),
        all => crate::tr!("{list} и ещё {more}", list = all.join(", "), more = more),
    }
}

/// The card's things (`items`) in words: for the voice their titles as one names them, five at most and how many more
/// there are; for the model each with its line, its value and its link.
fn things_said(card: &Value, reader: Reader) -> Option<String> {
    // The things with a title, each title without quotes of its own: the words put them around it.
    let things: Vec<(&Value, &str)> = card
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let title = text(item.get("title"))?.trim_matches(['«', '»', '"', '“', '”']).trim();
            (!title.is_empty()).then_some((item, title))
        })
        .collect();
    let read: Vec<String> = things
        .iter()
        .take(reader.things())
        .map(|(item, title)| {
            let title = crate::tr!("«{title}»", title = title);
            match reader {
                Reader::Voice => title,
                Reader::Model => std::iter::once(title)
                    .chain(
                        ["sub", "value", "link"]
                            .into_iter()
                            .filter_map(|field| text(item.get(field)).map(String::from)),
                    )
                    .collect::<Vec<_>>()
                    .join(" — "),
            }
        })
        .collect();
    let more = things.len() - read.len();
    match reader {
        _ if read.is_empty() => None,
        Reader::Voice => Some(in_a_row(&read, more)),
        Reader::Model if more > 0 => Some(crate::tr!("{list} и ещё {more}", list = read.join("; "), more = more)),
        Reader::Model => Some(read.join("; ")),
    }
}

/// The card's file in words: «Файл «Фильмы на вечер»», by its title or else its name; for the model with its address,
/// so it can be named again.
fn file_said(card: &Value, reader: Reader) -> Option<String> {
    let file = card.get("file")?;
    let address = text(file.get("address"));
    let name = text(file.get("title"))
        .or_else(|| address.and_then(|address| address.rsplit('/').next()).filter(|name| !name.is_empty()))?;
    let said = crate::tr!("Файл «{title}»", title = name);
    Some(match (reader, address) {
        (Reader::Model, Some(address)) => format!("{said}: {address}"),
        _ => said,
    })
}

/// What a card shows, in sentences: the title with the number and its change, the caption, the rows (or what it says
/// when it shows nothing), the things, the tiles, the file; as many rows, things and characters as the reader takes.
/// The things follow the title when no number stands there, as one names them: «Фильмы на вечер: «Тихий берег»,
/// «Звёздный почтальон» и «Последний рейс»».
fn shown(title: &str, card: &Value, reader: Reader) -> String {
    let mut parts: Vec<String> = Vec::new();
    let big = text(card.get("big"));
    let delta = text(card.get("delta").and_then(|delta| delta.get("text")));
    let mut head = title.trim().to_string();
    if let Some(big) = big {
        head = format!("{head}: {big}");
    }
    if let Some(delta) = delta {
        head = format!("{head}, {delta}");
    }
    let mut things = things_said(card, reader);
    let listed = things.is_some();
    if big.is_none() && delta.is_none() {
        if let Some(said) = things.take() {
            head = if head.is_empty() { said } else { format!("{head}: {said}") };
        }
    }
    parts.push(head);
    if let Some(cap) = text(card.get("cap")) {
        parts.push(cap.to_string());
    }
    let file = file_said(card, reader);
    let rows: Vec<String> = card
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(reader.things())
        .filter_map(|row| {
            let words = text(row.get("text"))?;
            let mut line = match text(row.get("time")) {
                Some(time) => format!("{time} {words}"),
                None => words.to_string(),
            };
            if let Some(value) = text(row.get("value")) {
                line = format!("{line} — {value}");
            }
            // `mark: "done"` (docs/plugins/cards.md); `true` as the first cards had it.
            let mark = row.get("mark");
            if mark.and_then(Value::as_bool) == Some(true) || mark.and_then(Value::as_str) == Some("done") {
                line = format!("{line}, готово");
            }
            Some(line)
        })
        .collect();
    if !rows.is_empty() {
        parts.push(rows.join("; "));
    } else if let Some(empty) = text(card.get("empty")).filter(|_| !listed && file.is_none()) {
        parts.push(empty.to_string());
    }
    parts.extend(things);
    let tiles: Vec<String> = card
        .get("tiles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(4)
        .filter_map(|tile| Some(format!("{} {}", text(tile.get("label"))?, text(tile.get("value"))?)))
        .collect();
    if !tiles.is_empty() {
        parts.push(tiles.join(", "));
    }
    parts.extend(file);
    let spoken = parts.join(". ");
    spoken.chars().take(reader.most()).collect()
}

/// A card as the panel takes it: an object, or `{card: …}` around one.
pub fn unwrap(answer: Value) -> Value {
    match answer {
        Value::Object(mut fields) if fields.len() == 1 && fields.contains_key("card") => {
            fields.remove("card").unwrap_or(Value::Object(Map::new()))
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_card_of_known_parts_passes_and_an_unknown_part_is_named() {
        let card = json!({
            "big": "92,40 ₽",
            "delta": {"text": "+2,4% за сутки", "tone": "up"},
            "cap": "Доллар",
            "line": {"points": [1, 2, 3], "area": true},
            "rows": [{"text": "Молоко", "mark": false, "tap": "remove", "with": {"id": 1}}],
            "input": {"placeholder": "Добавить…", "submit": "add"},
            "buttons": [{"text": "Обновить", "tap": "refresh"}],
            "clocks": [{"label": "Москва", "offset": 180}],
            "rings": [{"label": "Чай", "endsAt": "2026-11-13T10:00:00Z", "total": 180}],
            "shares": {"parts": [{"label": "своё", "value": 20}]},
            "toggle": {"text": "Звук", "on": true, "tap": "sound"}
        });
        assert_eq!(check(&card), Vec::<String>::new());
        let problems =
            check(&json!({"canvas": {}, "rows": [{"value": "x"}], "buttons": [{"text": "Да", "tap": "do it"}]}));
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems
            .iter()
            .any(|problem| problem.contains("нет такой детали: «canvas»") && problem.contains("окошко")));
        assert_eq!(functions(&card), vec!["remove", "refresh", "add", "sound"]);
    }

    /// «3D-модели» (docs/plans/models-3d.md): a model of its own folder or of the home's, with a poster; a file that is
    /// no `.glb`, a poster without a file or a caption too long are named.
    #[test]
    fn a_3d_model_is_a_glb_with_a_poster_to_show_meanwhile() {
        for good in [
            json!({"name": "models/stand/model.glb", "poster": {"name": "models/stand/views.png"}, "caption": "Подставка"}),
            json!({"address": "files/home/Models/кружка.GLB"}),
        ] {
            assert_eq!(check(&json!({"model3d": good})), Vec::<String>::new(), "{good}");
        }
        for bad in [
            json!({"name": "stand.stl"}),
            json!({"name": "stand.glb", "poster": {}}),
            json!({"name": "stand.glb", "caption": "x".repeat(301)}),
            json!({"address": "https://example.com/a.glb"}),
            json!({}),
        ] {
            let problems = check(&json!({"model3d": bad}));
            assert!(problems.len() == 1 && problems[0].starts_with("model3d:"), "{bad}: {problems:?}");
        }
    }

    #[test]
    fn a_look_must_keep_its_text_readable_on_every_colour() {
        let readable = [
            json!({"colors": ["#2d3e55", "#4b6987", "#6a8aa9"]}),
            json!({"colors": ["#fdf6e3", "#f2e8cf"], "ink": "dark"}),
            json!({"colors": ["#fdf6e3", "#f2e8cf"]}),
            json!({"scene": "rain"}),
        ];
        for look in readable {
            assert_eq!(check(&json!({"big": "1", "look": look})), Vec::<String>::new(), "{look}");
        }
        // The draft «Что приготовить» (14.11): dark green to cream under white text.
        for look in [
            json!({"colors": ["#1f6f54", "#7fb069", "#f2e8cf"]}),
            json!({"colors": ["#ffffff", "#7fb069"], "ink": "light"}),
            json!({"colors": ["#0b1030", "#24124d"], "ink": "dark"}),
        ] {
            let problems = check(&json!({"big": "1", "look": look}));
            assert!(problems.len() == 1 && problems[0].contains("не прочтётся"), "{look}: {problems:?}");
        }
        assert!((luminance("#ffffff").unwrap() - 1.0).abs() < 1e-9 && luminance("#000").unwrap() < 1e-9);
    }

    #[test]
    fn a_look_names_a_scene_of_the_panels_and_colours_it_can_paint() {
        let painted = json!({
            "big": "+7°",
            "look": {"scene": "rain", "colors": ["#36475d", "#5d7894"], "ink": "light", "picture": {"name": "sky.jpg"}}
        });
        assert_eq!(check(&painted), Vec::<String>::new());
        assert_eq!(check(&json!({"big": "1", "look": {"colors": ["#fff"]}})), Vec::<String>::new());
        for (look, about) in [
            (json!({"scene": "lava"}), "look.scene: одна из сцен"),
            (json!({"colors": ["red"]}), "look.colors"),
            (json!({"colors": ["#111", "#222", "#333", "#444"]}), "look.colors"),
            (json!({"ink": "white"}), "look.ink"),
            (json!({"picture": {}}), "look.picture"),
            (json!({"blur": 3}), "нет поля «blur»"),
            (json!("rain"), "look: объект"),
        ] {
            let problems = check(&json!({"big": "1", "look": look}));
            assert!(problems.len() == 1 && problems[0].contains(about), "{look}: {problems:?}");
        }
    }

    #[test]
    fn a_card_reads_aloud_in_a_few_sentences() {
        let card = json!({
            "big": "+7°",
            "cap": "Сейчас облачно",
            "rows": [{"text": "Вечером", "value": "+5°"}, {"time": "10:00", "text": "Позвонить", "mark": true}],
            "tiles": [{"label": "завтра", "value": "+4°"}]
        });
        assert_eq!(
            speech("Погода", &card),
            "Погода: +7°. Сейчас облачно. Вечером — +5°; 10:00 Позвонить, готово. завтра +4°"
        );
        assert_eq!(speech("Список", &json!({"empty": "Пусто", "rows": []})), "Список. Пусто");
        assert_eq!(
            speech("Курс", &json!({"say": "Доллар стоит девяносто два рубля"})),
            "Доллар стоит девяносто два рубля"
        );
        assert_eq!(unwrap(json!({"card": {"big": "1"}})), json!({"big": "1"}));
    }

    /// «Мозг» answers from a card (clean-path check 19.11): the app's own phrase and what the card shows, up to ten
    /// rows — a question about the data gets the data, not «look at the desk». A row marked `done`, as the guide says,
    /// is read as done.
    #[test]
    fn a_card_for_the_model_keeps_its_own_words_and_its_data() {
        let rows: Vec<Value> = (1..=12).map(|n| json!({"text": format!("Трек {n}")})).collect();
        let card = json!({"big": "12", "cap": "новых треков", "rows": rows, "say": "Двенадцать новых треков."});
        let read = for_model("Fresh Hip-Hop & Rap", &card);
        assert!(
            read.starts_with("Двенадцать новых треков.\nFresh Hip-Hop & Rap: 12. новых треков. Трек 1; "),
            "{read}"
        );
        assert!(read.contains("Трек 10") && !read.contains("Трек 11"), "ten rows at most: {read}");
        assert_eq!(speech("Fresh Hip-Hop & Rap", &card), "Двенадцать новых треков.", "aloud: its own words");
        let empty = json!({"big": "0", "cap": "recent tracks", "empty": "Новинок пока нет"});
        assert_eq!(for_model("Fresh Hip-Hop & Rap", &empty), "Fresh Hip-Hop & Rap: 0. recent tracks. Новинок пока нет");
        let done = json!({"rows": [{"text": "Позвонить", "mark": "done"}, {"text": "Купить хлеб", "mark": "on"}]});
        assert_eq!(speech("Дела", &done), "Дела. Позвонить, готово; Купить хлеб");
    }

    /// «Вещи» (docs/plans/own-agent/result-cards.md, «New card parts»): up to ten, each with a title, and what it has
    /// besides checked; one line a bad thing names its field, as the agent reads it.
    #[test]
    fn things_are_checked_one_line_a_thing_and_their_buttons_are_functions() {
        let films = json!({"items": [
            {
                "title": "Тихий берег",
                "sub": "драма, 2024",
                "value": "8,1",
                "picture": {"address": "files/work/17/poster.jpg"},
                "link": "https://www.kinopoisk.ru/film/1/",
                "button": {"text": "Сеансы", "tap": "reply", "with": {"item": 0}}
            },
            {"title": "Звёздный почтальон", "picture": {"name": "posters/2.png"}, "sub": null}
        ]});
        assert_eq!(check(&films), Vec::<String>::new());
        let long_link = format!("https://example.com/{}", "a".repeat(2000));
        let wrong = json!({"items": [
            {"title": "Без шифрования", "link": "http://example.com"},
            {"title": "x".repeat(121)},
            {"title": "Кнопка", "button": {"text": "Купить"}},
            {"title": "Цена", "value": 299},
            "строка",
            {"title": "Картинка", "picture": {"address": "https://example.com/a.jpg"}},
            {"title": "Скрипт", "link": "javascript:alert(1)"},
            {"title": "Длинная", "link": long_link},
            {"sub": "без названия", "link": "ftp://example.com"},
            {"title": "Пробел", "link": "https://example.com/a b"}
        ]});
        assert_eq!(
            check(&wrong),
            vec![
                "items[0].link: только https://",
                "items[1].title: нужна строка до 120 знаков",
                "items[2].button: {text до 40 знаков, tap: функция, with?}",
                "items[3].value: строка до 40 знаков",
                "items[4]: {title, sub?, value?, picture?, link?, button?}",
                "items[5].picture: {name: имя файла в своей папке} или {address: files/…}",
                "items[6].link: только https://",
                "items[7].link: только https://",
                "items[8].title: нужна строка до 120 знаков",
                "items[9].link: только https://",
            ]
        );
        let eleven: Vec<Value> = (0..11).map(|n| json!({"title": format!("Вещь {n}")})).collect();
        assert_eq!(check(&json!({"items": eleven})), vec!["items: список до 10"]);
        assert_eq!(check(&json!({"items": {"title": "одна"}})), vec!["items: список до 10"]);
        let tapped = json!({
            "rows": [{"text": "Строка", "tap": "open"}],
            "items": [{"title": "А", "button": {"text": "Да", "tap": "reply"}}, {"title": "Б", "button": {"text": "Ещё", "tap": "open"}}]
        });
        assert_eq!(functions(&tapped), vec!["open", "reply"]);
    }

    /// «Файл»: a file of the home's folders by its address, a new place among them too (the works' `files/work/<id>`);
    /// an app's or a person's own file, a folder, an address of the internet are not one.
    #[test]
    fn a_file_is_a_file_of_the_homes_folders_with_its_title_and_size() {
        for good in [
            json!({"address": "files/work/17/films.pdf", "title": "Фильмы на вечер", "size": 48213}),
            json!({"address": "files/home/Agent/отчёт.xlsx"}),
            json!({"address": "files/project/p1/смета.csv", "size": 0, "title": null}),
        ] {
            assert_eq!(check(&json!({"file": good})), Vec::<String>::new(), "{good}");
        }
        for (wrong, about) in [
            (json!({"address": "files/app/p-1/a.pdf"}), "file.address: файл из папок дома"),
            (json!({"address": "files/person/u1/дневник.txt"}), "file.address: файл из папок дома"),
            (json!({"address": "files/home/Documents"}), "file.address: файл из папок дома"),
            (json!({"address": "app/p-1/a.pdf"}), "file.address: файл из папок дома"),
            (json!({"address": "https://example.com/a.pdf"}), "file: {address"),
            (json!({"address": "files/home/../x.pdf"}), "file: {address"),
            (json!({"title": "Без адреса"}), "file: {address"),
            (json!("files/home/Documents/a.pdf"), "file: {address"),
            (json!({"address": "files/home/Documents/a.pdf", "size": -1}), "file.size"),
            (json!({"address": "files/home/Documents/a.pdf", "size": 1.5}), "file.size"),
            (json!({"address": "files/home/Documents/a.pdf", "size": "1 МБ"}), "file.size"),
            (json!({"address": "files/home/Documents/a.pdf", "title": "x".repeat(201)}), "file.title: строка до 200"),
        ] {
            let problems = check(&json!({"file": wrong}));
            assert!(problems.len() == 1 && problems[0].starts_with(about), "{wrong}: {problems:?}");
        }
    }

    /// Things are said by their titles, five at most and how many more; the model gets ten with their lines, values and
    /// links («дай ссылки»). A file is said by its title, or else its name.
    #[test]
    fn things_and_a_file_are_said_by_their_titles() {
        let films = json!({"items": [
            {"title": "Тихий берег", "sub": "драма", "value": "8,1", "link": "https://www.kinopoisk.ru/film/1/"},
            {"title": "«Звёздный почтальон»", "value": "7,4"},
            {"title": "Последний рейс", "link": "https://www.kinopoisk.ru/film/3/"}
        ]});
        assert_eq!(
            speech("Фильмы на вечер", &films),
            "Фильмы на вечер: «Тихий берег», «Звёздный почтальон» и «Последний рейс»"
        );
        assert_eq!(
            for_model("Фильмы на вечер", &films),
            "Фильмы на вечер: «Тихий берег» — драма — 8,1 — https://www.kinopoisk.ru/film/1/; «Звёздный почтальон» — \
7,4; «Последний рейс» — https://www.kinopoisk.ru/film/3/"
        );
        let seven: Vec<Value> = (1..=7).map(|n| json!({"title": format!("Билет {n}")})).collect();
        let tickets = json!({"items": seven});
        assert_eq!(speech("Билеты", &tickets), "Билеты: «Билет 1», «Билет 2», «Билет 3», «Билет 4», «Билет 5» и ещё 2");
        assert!(for_model("Билеты", &tickets).ends_with("«Билет 6»; «Билет 7»"), "all seven for the model");
        assert_eq!(speech("Одна", &json!({"items": [{"title": "Вещь"}], "empty": "Пусто"})), "Одна: «Вещь»");
        assert_eq!(speech("Курс", &json!({"big": "92 ₽", "items": [{"title": "Банк"}]})), "Курс: 92 ₽. «Банк»");
        let file = json!({"file": {"address": "files/work/17/films.pdf", "title": "Фильмы на вечер", "size": 48213}});
        assert_eq!(speech("Сделай PDF", &file), "Сделай PDF. Файл «Фильмы на вечер»");
        assert_eq!(for_model("Сделай PDF", &file), "Сделай PDF. Файл «Фильмы на вечер»: files/work/17/films.pdf");
        let untitled = json!({"file": {"address": "files/home/Agent/отчёт.xlsx"}, "empty": "Пусто"});
        assert_eq!(speech("Отчёт", &untitled), "Отчёт. Файл «отчёт.xlsx»");
    }
}
