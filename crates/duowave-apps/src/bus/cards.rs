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

fn function_ok(value: &Value) -> bool {
    value.as_str().is_some_and(crate::plugins::manifest::identifier)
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

/// The functions a card's buttons, rows, field and switches call: each must be among the app's `panel.calls`.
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
    take(card.get("input").and_then(|input| input.get("submit")));
    take(card.get("choice").and_then(|choice| choice.get("tap")));
    take(card.get("toggle").and_then(|toggle| toggle.get("tap")));
    found
}

/// A card said aloud: its own `say`, or what it shows in a few sentences (the station without a screen, «что на
/// карточке»). Never longer than a short answer.
pub fn speech(title: &str, card: &Value) -> String {
    if let Some(say) = own_words(card) {
        return say.to_string();
    }
    shown(title, card, 5, 600)
}

/// A card for «Мозг» to answer from (its tool `app_card`, clean-path check 19.11: «какие новинки?» about an app was
/// answered «смотрите на столе»): its own phrase, when it has one, and what it shows — the number, the caption, up to
/// ten rows, the tiles —, so a question about the data is answered with the data.
pub fn for_model(title: &str, card: &Value) -> String {
    let data = shown(title, card, 10, 1500);
    match own_words(card) {
        Some(say) => format!("{say}\n{data}"),
        None => data,
    }
}

/// The card's own phrase for the voice (`say`), when it has one.
fn own_words(card: &Value) -> Option<&str> {
    card.get("say").and_then(Value::as_str).map(str::trim).filter(|say| !say.is_empty())
}

/// What a card shows, in sentences: the title with the number and its change, the caption, `rows` rows at most (or
/// what it says when it has none), the tiles; `max` characters at most.
fn shown(title: &str, card: &Value, rows: usize, max: usize) -> String {
    fn text(value: Option<&Value>) -> Option<&str> {
        value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
    }
    let mut parts: Vec<String> = Vec::new();
    let mut head = title.trim().to_string();
    if let Some(big) = text(card.get("big")) {
        head = format!("{head}: {big}");
    }
    if let Some(delta) = text(card.get("delta").and_then(|delta| delta.get("text"))) {
        head = format!("{head}, {delta}");
    }
    parts.push(head);
    if let Some(cap) = text(card.get("cap")) {
        parts.push(cap.to_string());
    }
    let rows: Vec<String> = card
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(rows)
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
    } else if let Some(empty) = text(card.get("empty")) {
        parts.push(empty.to_string());
    }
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
    let spoken = parts.join(". ");
    spoken.chars().take(max).collect()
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
}
