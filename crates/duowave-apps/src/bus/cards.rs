//! Cards (docs/plans/bus.md, «Пульт»): a desk widget as data. An app's function returns a card — a number with its
//! change, a caption, rows, a line, tiles, a picture, a 3D model, clocks, countdown rings, shares, buttons, a field —
//! and the
//! panel draws it with its own parts. No code of the app runs in the panel, so a card is safe, light, and the same
//! card can be shown anywhere: the desk, a phone, a chat, or said aloud (`speech`).
//!
//! The parts are fixed: an app cannot invent one. A part a widget needs and the set lacks is either a window (its own
//! drawing) or a new part added here and in the panel (`panel/src/cards/`) once, for everyone.
//!
//! A card's `look` names its background: a scene the panel draws, a picture, colours of its own. The scenes are the
//! panel's too: an app names one, never draws it. On the desk the colour comes from meaning (docs/plans/desk-widgets.md,
//! decision 7): the panel draws only a sky ([`SKIES`]), still and in its own sky colours by day or night, or a picture
//! of the content (a cover, a photo, a poster, a map) under a veil so the text reads. `look.colors` and the decorative
//! scenes are not drawn on the desk; a card in a chat still wears them. The check here keeps accepting them, so the
//! installed apps keep working; the Workshop holds new work to the desk's rule (workshop/sandbox.rs, `desk_rule`).
//!
//! Two parts came with the agents' cards (docs/plans/own-agent/result-cards.md, «New card parts»), for everyone: `items`,
//! the things found — films, goods, tickets — each a row with its picture (or its site's small mark), its link and one
//! button, and `file`, a file of the home's folders that the computer opens with its own program or that goes into
//! «Документы» as a copy.
//!
//! Kit 2 (docs/plans/widgets-apps.md, §1) took the landing's desks apart: `series` (named series over time with the
//! previous period, in tabs), `donut` (shares in a ring), `feed` (who said what, when), rows with a person's initial,
//! two actions or a switch, things with progress and two buttons, and a `tone` on `line` and `bars`. A tone is a
//! meaning (`up` good, `down` bad, `flat` neutral), never a colour: the colours are the theme's.
//!
//! A field that is no part is what a builder asked of the kit and did not find (`missing`): the Workshop writes each as
//! the event `kit.missing`, and the parts asked for most join the kit.
use std::ops::RangeInclusive;

use serde_json::{Map, Value};

/// The parts a card may have, with what each is for: the workshop's agent reads this list.
pub const PARTS: &[(&str, &str)] = &[
    ("big", "крупное число или слово: «92,40 ₽», «+7°»"),
    ("delta", "изменение: {text, tone: up|down|flat}"),
    ("cap", "подпись под числом"),
    (
        "line",
        "линия: {points: [числа], area?: true, tone?: up|down|flat} — до 200 точек; цвет из темы, tone — только когда \
цвет что-то значит",
    ),
    ("bars", "столбики: {points: [числа], labels?: [строки], tone?: up|down|flat} — до 60"),
    (
        "series",
        "ряды во времени: {kind?: line|bars|stacked, unit?: «₽», labels?: [строки], lines: [{name, points: [числа], \
previous?: [числа] — прошлый период пунктиром, tone?: up|down|flat}] — 1–4} или вместо labels и lines tabs: [{name, \
labels?, lines}] — 2–3 вкладки; точек до 200 у line, до 60 у bars и stacked; у stacked нет previous; значение \
видно под пальцем",
    ),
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
    ("donut", "кольцо долей: {parts: [{label, value: число от 0, tone?}] — 1–6, value?: крупно в середине, text?: подпись под ним}"),
    (
        "rows",
        "строки: [{text, value?, time?, delta?, mark?, who?: имя — кружок с первой буквой, actions?: [{text, tap: \
функция, with?, tone?: main|danger}] — до 2 кнопок в конце строки, или toggle?: {on, tap: функция, with?} — \
переключатель, tap?, with?}] — до 50",
    ),
    (
        "feed",
        "лента: [{who, text, time?, picture?: {name} или {address: files/…}, count?: целое от 0, tap?: функция, with?}] — \
до 20, как новости команды",
    ),
    (
        "items",
        "вещи с картинкой и ссылкой: [{title, sub?, value?, picture?: {name} или {address: files/…}, mark?: значок \
сайта вместо картинки, маленький, как picture, link?: https://…, progress?: 0…1, picked?: true — выбранная, одна на \
список, button?: {text, tap: функция, with?} или buttons?: [{text, tap, with?}] — до 2}] — до 10, как фильмы, товары, \
билеты, заказы",
    ),
    (
        "table",
        "таблица для сравнения: {head: [строки] — до 6 столбцов, rows: [[строки]] — до 12 строк по столько же ячеек, \
picked?: номер выбранной строки с нуля}, как пылесосы по шуму, заряду и цене",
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
        "фон карточки, только когда он что-то значит: {scene?: небо из сцен ниже, когда карточка про погоду или время \
суток, picture?: {name} или {address: files/…} — картинка содержимого (обложка, фото, афиша, карта), ink?: light|dark}. \
На столе пульт рисует только небо (в своих цветах, днём и ночью) или картинку под вуалью, текст на них светлый. \
colors (цвета градиента) и сцены-украшения стол не рисует, их видно только в чате. Без look карточка в материале стола",
    ),
];

/// The living scenes behind a card (`look.scene`), drawn by the panel, each with what it shows. A hint says what is
/// drawn, never which topic a scene suits: the look starts from the task (docs/plans/widgets-apps.md, §2). On the desk
/// only the skies are drawn ([`SKIES`]); the rest are decoration, drawn in a chat and in a theme's backdrop.
pub const SCENES: &[(&str, &str)] = &[
    ("sun", "небо: солнце с лучами"),
    ("clouds", "небо: облака"),
    ("rain", "небо: дождь"),
    ("storm", "небо: ливень и молнии"),
    ("snow", "небо: снег"),
    ("fog", "небо: туман"),
    ("stars", "небо: ночь со звёздами"),
    ("aurora", "украшение: переливы северного сияния, на столе не рисуется"),
    ("waves", "украшение: бегущие волны, на столе не рисуется"),
    ("bubbles", "украшение: всплывающие пузырьки, на столе не рисуется"),
    ("sparkles", "украшение: вспыхивающие искры, на столе не рисуется"),
    ("grid", "украшение: неоновая сетка и закат, на столе не рисуется"),
];

/// What a card shows at each of the desk's four sizes (docs/plans/desk-widgets.md, «Grid and sizes» and stage 3): the
/// panel takes the parts in the card's order, so the most important goes first. The workshop's agent reads it with the
/// parts; the sizes are the manifest's (`plugins::manifest::TileSize`).
pub const BY_SIZE: &[(&str, &str)] = &[
    ("small", "2×2 клетки, 168 × 168 точек: шапка (big, delta, cap) и первая часть"),
    ("wide", "4×2 клетки, 352 × 168 точек: шапка и первые две части рядом"),
    ("tall", "2×4 клетки, 168 × 352 точек: шапка, первая часть и список под ней"),
    ("large", "4×4 клетки, 352 × 352 точек: все части"),
];

/// The scenes the desk draws: the sky, by the weather and the time of day (docs/plans/desk-widgets.md, decision 7).
pub const SKIES: &[&str] = &["sun", "clouds", "rain", "storm", "snow", "fog", "stars"];

/// Whether the desk draws this scene: a sky.
pub fn is_sky(scene: &str) -> bool {
    SKIES.contains(&scene)
}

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
        return Some(crate::tr!(plugins::look_object_scene));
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
                    plugins::look_scene_one,
                    scenes = SCENES.iter().map(|(scene, _)| *scene).collect::<Vec<_>>().join(", ")
                ),
                "colors" => crate::tr!(plugins::look_colors_1),
                "ink" => crate::tr!(plugins::look_ink_light),
                "picture" => crate::tr!(plugins::look_picture_name),
                other => crate::tr!(plugins::look_no_field, other = other),
            });
        }
    }
    unreadable(fields).then(|| crate::tr!(plugins::look_colors_text))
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

/// A meaning of data, drawn in the theme's colours: good (`up`), bad (`down`), neutral (`flat`).
fn tone_ok(value: &Value) -> bool {
    matches!(value.as_str(), Some("up" | "down" | "flat"))
}

fn tones_said() -> String {
    crate::tr!(plugins::up_down_or)
}

/// A list of `most` numbers at most.
fn numbers_ok(value: &Value, most: usize) -> bool {
    value.as_array().is_some_and(|numbers| numbers.len() <= most && numbers.iter().all(Value::is_number))
}

/// The labels under a chart: `most` at most, each a short string.
fn labels_ok(value: &Value, most: usize) -> bool {
    value
        .as_array()
        .is_some_and(|labels| labels.len() <= most && labels.iter().all(|label| text_ok(label, SERIES_LABEL_MOST)))
}

fn labels_said(most: usize) -> String {
    crate::tr!(plugins::up_to_max, max = most, chars = SERIES_LABEL_MOST)
}

/// A switch: `{on, tap, with?}`; the tap gets `{on, ...with}`.
fn switch_ok(value: &Value) -> bool {
    value.get("on").is_some_and(Value::is_boolean) && value.get("tap").is_some_and(function_ok)
}

/// The most points of a line (`line`, `series` of kind line) and of bars (`bars`, `series` of kind bars or stacked).
const LINE_POINTS_MOST: usize = 200;
const BARS_POINTS_MOST: usize = 60;
/// How many named series one set of `series` has, and how many sets its tabs switch.
const SERIES_LINES: RangeInclusive<usize> = 1..=4;
const SERIES_TABS: RangeInclusive<usize> = 2..=3;
/// The longest name of a series, of a tab, of an x label and of the unit, in characters.
const SERIES_NAME_MOST: usize = 40;
const SERIES_TAB_MOST: usize = 20;
const SERIES_LABEL_MOST: usize = 20;
const SERIES_UNIT_MOST: usize = 12;

/// What is wrong with a card's `series`, the first thing found, in words for the builder; None — the panel draws it.
fn series_problem(series: &Value) -> Option<String> {
    let Some(fields) = series.as_object() else {
        return Some(crate::tr!(plugins::series_kind_unit));
    };
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    let kind = given("kind").map_or(Some("line"), Value::as_str);
    let most = match kind {
        Some("line") => LINE_POINTS_MOST,
        Some("bars" | "stacked") => BARS_POINTS_MOST,
        _ => return Some(crate::tr!(plugins::series_kind_line)),
    };
    let stacked = kind == Some("stacked");
    if given("unit").is_some_and(|unit| !text_ok(unit, SERIES_UNIT_MOST)) {
        return Some(format!("series.unit: {}", crate::tr!(plugins::string_up_to, max = SERIES_UNIT_MOST)));
    }
    match (given("lines"), given("tabs")) {
        (Some(lines), None) => {
            if given("labels").is_some_and(|labels| !labels_ok(labels, most)) {
                return Some(format!("series.labels: {}", labels_said(most)));
            }
            lines_problem(lines, most, stacked).map(|why| format!("series.lines{why}"))
        }
        (None, Some(tabs)) => {
            // The labels belong to a set: with tabs, each tab has its own.
            if given("labels").is_some() {
                return Some(crate::tr!(plugins::series_labels_tabs));
            }
            let Some(tabs) = tabs.as_array().filter(|tabs| SERIES_TABS.contains(&tabs.len())) else {
                return Some(crate::tr!(plugins::series_tabs_2));
            };
            tabs.iter().enumerate().find_map(|(index, tab)| {
                let given = |name: &str| tab.get(name).filter(|value| !value.is_null());
                if !given("name").is_some_and(|name| words_ok(name, SERIES_TAB_MOST)) {
                    let why = crate::tr!(plugins::string_up_to_max, max = SERIES_TAB_MOST);
                    return Some(format!("series.tabs[{index}].name: {why}"));
                }
                if given("labels").is_some_and(|labels| !labels_ok(labels, most)) {
                    return Some(format!("series.tabs[{index}].labels: {}", labels_said(most)));
                }
                match given("lines") {
                    Some(lines) => {
                        lines_problem(lines, most, stacked).map(|why| format!("series.tabs[{index}].lines{why}"))
                    }
                    None => Some(format!("series.tabs[{index}].lines: {}", lines_said())),
                }
            })
        }
        _ => Some(crate::tr!(plugins::series_lines_or)),
    }
}

fn lines_said() -> String {
    crate::tr!(plugins::n_1_4_series)
}

/// What is wrong with the named series of one set: the place after `lines` and why («[1].points: до 60 чисел»).
fn lines_problem(lines: &Value, most: usize, stacked: bool) -> Option<String> {
    let Some(lines) = lines.as_array().filter(|lines| SERIES_LINES.contains(&lines.len())) else {
        return Some(format!(": {}", lines_said()));
    };
    lines.iter().enumerate().find_map(|(index, line)| {
        if !line.is_object() {
            return Some(format!("[{index}]: {}", lines_said()));
        }
        let given = |name: &str| line.get(name).filter(|value| !value.is_null());
        let numbers = || crate::tr!(plugins::up_to_max_numbers, max = most);
        if !given("name").is_some_and(|name| words_ok(name, SERIES_NAME_MOST)) {
            return Some(format!("[{index}].name: {}", crate::tr!(plugins::string_up_to_max, max = SERIES_NAME_MOST)));
        }
        if !given("points").is_some_and(|points| numbers_ok(points, most)) {
            return Some(format!("[{index}].points: {}", numbers()));
        }
        match given("previous") {
            Some(_) if stacked => return Some(format!("[{index}].previous: {}", crate::tr!(plugins::stacked_has_no))),
            Some(previous) if !numbers_ok(previous, most) => return Some(format!("[{index}].previous: {}", numbers())),
            _ => {}
        }
        given("tone").filter(|tone| !tone_ok(tone)).map(|_| format!("[{index}].tone: {}", tones_said()))
    })
}

/// How many parts a `donut` has, and the longest texts in its middle.
const DONUT_PARTS: RangeInclusive<usize> = 1..=6;
const DONUT_LABEL_MOST: usize = 40;
const DONUT_VALUE_MOST: usize = 20;
const DONUT_TEXT_MOST: usize = 40;

/// What is wrong with a card's `donut`, the first thing found; None — the panel draws it.
fn donut_problem(donut: &Value) -> Option<String> {
    let shape = || crate::tr!(plugins::donut_parts_label);
    let Some(fields) = donut.as_object() else { return Some(shape()) };
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    let Some(parts) = given("parts").and_then(Value::as_array).filter(|parts| DONUT_PARTS.contains(&parts.len()))
    else {
        return Some(shape());
    };
    for (index, part) in parts.iter().enumerate() {
        let fine = part.get("label").is_some_and(|label| text_ok(label, DONUT_LABEL_MOST))
            && part.get("value").and_then(Value::as_f64).is_some_and(|value| value >= 0.0);
        if !fine {
            return Some(format!("donut.parts[{index}]: {}", crate::tr!(plugins::label_value_number)));
        }
        if part.get("tone").filter(|tone| !tone.is_null()).is_some_and(|tone| !tone_ok(tone)) {
            return Some(format!("donut.parts[{index}].tone: {}", tones_said()));
        }
    }
    for (name, max) in [("value", DONUT_VALUE_MOST), ("text", DONUT_TEXT_MOST)] {
        if given(name).is_some_and(|text| !text_ok(text, max)) {
            return Some(format!("donut.{name}: {}", crate::tr!(plugins::string_up_to, max = max)));
        }
    }
    None
}

/// The most entries of a `feed`, and the longest who, text and time of one.
const FEED_MOST: usize = 20;
const FEED_WHO_MOST: usize = 60;
const FEED_TEXT_MOST: usize = 300;
const TIME_MOST: usize = 40;

/// What is wrong with one entry of a `feed`, the first thing found: the field (none: the entry as a whole) and why.
fn entry_problem(entry: &Value) -> Option<(Option<&'static str>, String)> {
    let Some(fields) = entry.as_object() else {
        return Some((None, crate::tr!(plugins::who_text_time)));
    };
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    for (name, max) in [("who", FEED_WHO_MOST), ("text", FEED_TEXT_MOST)] {
        if !given(name).is_some_and(|text| words_ok(text, max)) {
            return Some((Some(name), crate::tr!(plugins::string_up_to_max, max = max)));
        }
    }
    if given("time").is_some_and(|time| !text_ok(time, TIME_MOST)) {
        return Some((Some("time"), crate::tr!(plugins::string_up_to, max = TIME_MOST)));
    }
    if given("picture").is_some_and(|picture| !picture_ok(picture)) {
        return Some((Some("picture"), crate::tr!(plugins::name_file_name)));
    }
    if given("count").is_some_and(|count| count.as_u64().is_none()) {
        return Some((Some("count"), crate::tr!(plugins::whole_number_from)));
    }
    if given("tap").is_some_and(|tap| !function_ok(tap)) {
        return Some((Some("tap"), crate::tr!(plugins::function_name)));
    }
    None
}

/// The most rows, the most actions at the end of one, the longest words of an action and of a row's `who`.
const ROWS_MOST: usize = 50;
const ROW_ACTIONS_MOST: usize = 2;
const ROW_ACTION_MOST: usize = 24;
const ROW_WHO_MOST: usize = 60;

/// What is wrong with one of `rows`, the first thing found: the place in the row (none: the row as a whole) and why.
/// A row that is no object is left as it was before Kit 2: the panel skips it.
fn row_problem(row: &Value) -> Option<(Option<String>, String)> {
    let fields = row.as_object()?;
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    if fields.get("tap").is_some_and(|tap| !function_ok(tap)) {
        return Some((None, crate::tr!(plugins::tap_is_function)));
    }
    if !fields.get("text").is_some_and(|text| text_ok(text, 200)) {
        return Some((None, crate::tr!(plugins::text_value_time)));
    }
    if given("who").is_some_and(|who| !words_ok(who, ROW_WHO_MOST)) {
        return Some((Some("who".into()), crate::tr!(plugins::string_up_to_max, max = ROW_WHO_MOST)));
    }
    match (given("actions"), given("toggle")) {
        (Some(_), Some(_)) => Some((None, crate::tr!(plugins::actions_or_toggle))),
        (Some(actions), None) => match actions.as_array() {
            Some(actions) if actions.len() <= ROW_ACTIONS_MOST => {
                actions.iter().enumerate().find_map(|(index, action)| {
                    let tone = action.get("tone").filter(|tone| !tone.is_null());
                    let fine = action.get("text").is_some_and(|text| words_ok(text, ROW_ACTION_MOST))
                        && action.get("tap").is_some_and(function_ok)
                        && tone.is_none_or(|tone| matches!(tone.as_str(), Some("main" | "danger")));
                    (!fine).then(|| {
                        let why = crate::tr!(plugins::text_up_to, max = ROW_ACTION_MOST);
                        (Some(format!("actions[{index}]")), why)
                    })
                })
            }
            _ => Some((Some("actions".into()), crate::tr!(plugins::list_of_up, max = ROW_ACTIONS_MOST))),
        },
        (None, Some(toggle)) => {
            (!switch_ok(toggle)).then(|| (Some("toggle".into()), crate::tr!(plugins::on_true_false)))
        }
        (None, None) => None,
    }
}

/// The most things `items` lists: a few to choose from, not a catalogue.
const ITEMS_MOST: usize = 10;
/// The most buttons of one thing (`buttons`).
const THING_BUTTONS_MOST: usize = 2;
/// The longest title of a thing, its line under it, its value and its button's words, in characters.
const THING_TITLE_MOST: usize = 120;
const THING_SUB_MOST: usize = 200;
const THING_VALUE_MOST: usize = 40;
const THING_BUTTON_MOST: usize = 40;
/// A table's columns, rows and a cell's words (docs/plans/projects-board.md, §8).
const TABLE_COLUMNS_MOST: usize = 6;
const TABLE_ROWS_MOST: usize = 12;
const TABLE_CELL_MOST: usize = 60;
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
fn thing_problem(item: &Value) -> Option<(Option<String>, String)> {
    let Some(fields) = item.as_object() else {
        return Some((None, crate::tr!(plugins::title_sub_value)));
    };
    // A field left out or `null` is not given.
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    if !given("title").is_some_and(|title| words_ok(title, THING_TITLE_MOST)) {
        return Some((Some("title".into()), crate::tr!(plugins::string_up_to_max, max = THING_TITLE_MOST)));
    }
    for (name, max) in [("sub", THING_SUB_MOST), ("value", THING_VALUE_MOST)] {
        if given(name).is_some_and(|text| !text_ok(text, max)) {
            return Some((Some(name.into()), crate::tr!(plugins::string_up_to, max = max)));
        }
    }
    // `mark`: the site's own icon, drawn small where a picture of the thing is not (mcp/link_pictures.rs).
    for name in ["picture", "mark"] {
        if given(name).is_some_and(|picture| !picture_ok(picture)) {
            return Some((Some(name.into()), crate::tr!(plugins::name_file_name)));
        }
    }
    if given("link").is_some_and(|link| !link_ok(link)) {
        return Some((Some("link".into()), crate::tr!(plugins::https_only)));
    }
    if given("progress").is_some_and(|progress| !progress.as_f64().is_some_and(|share| (0.0..=1.0).contains(&share))) {
        return Some((Some("progress".into()), crate::tr!(plugins::number_from_0)));
    }
    if given("picked").is_some_and(|picked| !picked.is_boolean()) {
        return Some((Some("picked".into()), crate::tr!(plugins::true_or_false)));
    }
    let button_ok = |button: &Value| {
        button.get("text").is_some_and(|text| words_ok(text, THING_BUTTON_MOST))
            && button.get("tap").is_some_and(function_ok)
    };
    let button_said = || crate::tr!(plugins::text_up_to_max, max = THING_BUTTON_MOST);
    match (given("button"), given("buttons")) {
        (Some(_), Some(_)) => Some((None, crate::tr!(plugins::button_or_buttons))),
        (Some(button), None) => (!button_ok(button)).then(|| (Some("button".into()), button_said())),
        (None, Some(buttons)) => match buttons.as_array() {
            Some(buttons) if buttons.len() <= THING_BUTTONS_MOST => {
                buttons.iter().enumerate().find_map(|(index, button)| {
                    (!button_ok(button)).then(|| (Some(format!("buttons[{index}]")), button_said()))
                })
            }
            _ => Some((Some("buttons".into()), crate::tr!(plugins::list_of_up, max = THING_BUTTONS_MOST))),
        },
        (None, None) => None,
    }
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
    let shape = || crate::tr!(plugins::file_address_files);
    let Some(fields) = file.as_object() else { return Some(shape()) };
    let address = fields.get("address").and_then(Value::as_str).map(crate::bus::Address::parse);
    match address {
        Some(Ok(address)) if home_file(&address) => {}
        Some(Ok(_)) => return Some(crate::tr!(plugins::file_address_file)),
        _ => return Some(shape()),
    }
    let given = |name: &str| fields.get(name).filter(|value| !value.is_null());
    if given("title").is_some_and(|title| !text_ok(title, FILE_TITLE_MOST)) {
        return Some(format!("file.title: {}", crate::tr!(plugins::string_up_to, max = FILE_TITLE_MOST)));
    }
    if given("size").is_some_and(|size| size.as_u64().is_none()) {
        return Some(crate::tr!(plugins::file_size_whole));
    }
    None
}

/// Checks a card part by part; every problem in words for the agent and the author. Empty: a card the panel draws.
pub fn check(card: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(fields) = card.as_object() else {
        return vec![crate::tr!(plugins::card_is_object)];
    };
    let mut problem = |text: String| problems.push(text);
    for (name, value) in fields {
        match name.as_str() {
            "big" | "cap" | "empty" => {
                if !text_ok(value, 300) {
                    problem(crate::tr!(plugins::name_string_up, name = name));
                }
            }
            "say" => {
                if !text_ok(value, 1000) {
                    problem(crate::tr!(plugins::say_string_up));
                }
            }
            "delta" => {
                let tone = value.get("tone").and_then(Value::as_str).unwrap_or("flat");
                if !value.get("text").is_some_and(|text| text_ok(text, 80)) || !matches!(tone, "up" | "down" | "flat") {
                    problem(crate::tr!(plugins::delta_text_tone));
                }
            }
            "line" | "bars" => {
                let max = if name == "line" { LINE_POINTS_MOST } else { BARS_POINTS_MOST };
                if !value.get("points").is_some_and(|points| numbers_ok(points, max)) {
                    problem(crate::tr!(plugins::name_points_up, name = name, max = max));
                }
                if value.get("tone").filter(|tone| !tone.is_null()).is_some_and(|tone| !tone_ok(tone)) {
                    problem(format!("{name}.tone: {}", tones_said()));
                }
            }
            "series" => {
                if let Some(why) = series_problem(value) {
                    problem(why);
                }
            }
            "donut" => {
                if let Some(why) = donut_problem(value) {
                    problem(why);
                }
            }
            "feed" => match value.as_array() {
                Some(entries) if entries.len() <= FEED_MOST => {
                    for (index, entry) in entries.iter().enumerate() {
                        if let Some((field, why)) = entry_problem(entry) {
                            problem(match field {
                                Some(field) => format!("feed[{index}].{field}: {why}"),
                                None => format!("feed[{index}]: {why}"),
                            });
                        }
                    }
                }
                _ => problem(crate::tr!(plugins::name_list_of, name = name, max = FEED_MOST)),
            },
            "rows" => match value.as_array() {
                Some(rows) if rows.len() <= ROWS_MOST => {
                    for (index, row) in rows.iter().enumerate() {
                        if let Some((place, why)) = row_problem(row) {
                            problem(match place {
                                Some(place) => format!("rows[{index}].{place}: {why}"),
                                None => format!("rows[{index}]: {why}"),
                            });
                        }
                    }
                }
                _ => problem(crate::tr!(plugins::name_list_of, name = name, max = ROWS_MOST)),
            },
            "tiles" | "clocks" | "rings" | "buttons" => {
                let max = match name.as_str() {
                    "tiles" => 8,
                    "clocks" | "rings" => 6,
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
                    _ => problem(crate::tr!(plugins::name_list_of, name = name, max = max)),
                }
            }
            "items" => match value.as_array() {
                Some(items) if items.iter().filter(|item| picked(item)).count() > 1 => {
                    problem(crate::tr!(plugins::items_only_one))
                }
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
                _ => problem(crate::tr!(plugins::name_list_of, name = name, max = ITEMS_MOST)),
            },
            "file" => {
                if let Some(why) = file_problem(value) {
                    problem(why);
                }
            }
            "table" => {
                if let Some(why) = table_problem(value) {
                    problem(why);
                }
            }
            "picture" => {
                if !picture_ok(value) {
                    problem(crate::tr!(plugins::picture_name_file));
                }
            }
            "model3d" => {
                if !model3d_ok(value) {
                    problem(crate::tr!(plugins::model3d_name_glb));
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
                    problem(crate::tr!(plugins::shares_parts_label));
                }
            }
            "progress" => {
                let fine = value.get("value").and_then(Value::as_f64).is_some_and(|share| (0.0..=1.0).contains(&share));
                if !fine {
                    problem(crate::tr!(plugins::progress_value_0));
                }
            }
            "input" => {
                if !value.get("submit").is_some_and(function_ok) {
                    problem(crate::tr!(plugins::input_placeholder_submit));
                }
            }
            "choice" => {
                let options = value.get("options").and_then(Value::as_array);
                let fine = options.is_some_and(|options| {
                    options.len() <= 8
                        && options.iter().all(|option| option.get("id").is_some() && option.get("text").is_some())
                });
                if !fine || !value.get("tap").is_some_and(function_ok) {
                    problem(crate::tr!(plugins::choice_options_id));
                }
            }
            "toggle" => {
                if !value.get("on").is_some_and(Value::is_boolean) || !value.get("tap").is_some_and(function_ok) {
                    problem(crate::tr!(plugins::toggle_text_on));
                }
            }
            other => problem(crate::tr!(
                plugins::no_such_part,
                other = other,
                parts = PARTS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
            )),
        }
    }
    problems
}

/// Whether a thing of `items` is the one picked.
fn picked(item: &Value) -> bool {
    item.get("picked").and_then(Value::as_bool) == Some(true)
}

/// What is wrong with a `table` (docs/plans/projects-board.md, §8): a head of up to 6 cells, up to 12 rows of as many
/// cells, a cell a short text, `picked` a row's index.
fn table_problem(value: &Value) -> Option<String> {
    let said = || {
        crate::tr!(
            plugins::table_head_strings,
            columns = TABLE_COLUMNS_MOST,
            rows = TABLE_ROWS_MOST,
            cell = TABLE_CELL_MOST
        )
    };
    let cells_ok = |cells: &Value, width: usize| {
        cells
            .as_array()
            .is_some_and(|cells| cells.len() == width && cells.iter().all(|cell| text_ok(cell, TABLE_CELL_MOST)))
    };
    let Some(width) = value.get("head").and_then(Value::as_array).map(Vec::len) else { return Some(said()) };
    if !(1..=TABLE_COLUMNS_MOST).contains(&width) || !cells_ok(&value["head"], width) {
        return Some(said());
    }
    let rows = value.get("rows").and_then(Value::as_array);
    let Some(rows) = rows.filter(|rows| rows.len() <= TABLE_ROWS_MOST && rows.iter().all(|row| cells_ok(row, width)))
    else {
        return Some(said());
    };
    match value.get("picked").filter(|picked| !picked.is_null()) {
        Some(picked) if !picked.as_u64().is_some_and(|at| (at as usize) < rows.len()) => {
            Some(crate::tr!(plugins::table_picked_row, rows = rows.len()))
        }
        _ => None,
    }
}

/// Whether a card's field is a part of the kit.
pub fn is_part(name: &str) -> bool {
    PARTS.iter().any(|(part, _)| *part == name)
}

/// The card's fields that are no parts of the kit, the ones `check` refuses as «нет такой детали»: what a builder asked
/// of the kit and did not find. The Workshop writes each as `kit.missing`.
pub fn missing(card: &Value) -> Vec<String> {
    card.as_object().into_iter().flat_map(Map::keys).filter(|name| !is_part(name)).cloned().collect()
}

fn item_problem(part: &str, item: &Value) -> Option<String> {
    let fields = item.as_object()?;
    let tap = fields.get("tap");
    if tap.is_some_and(|tap| !function_ok(tap)) {
        return Some(crate::tr!(plugins::tap_is_function));
    }
    match part {
        "tiles" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("value").is_some_and(|text| text_ok(text, 40)))
        .then(|| crate::tr!(plugins::label_value)),
        "clocks" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("offset").and_then(Value::as_i64).is_some_and(|offset| offset.abs() <= 14 * 60))
        .then(|| crate::tr!(plugins::label_offset_minutes)),
        "rings" => (!fields.get("label").is_some_and(|text| text_ok(text, 40))
            || !fields.get("endsAt").is_some_and(Value::is_string))
        .then(|| crate::tr!(plugins::label_endsat_iso)),
        "buttons" => (!fields.get("text").is_some_and(|text| text_ok(text, 40)) || tap.is_none())
            .then(|| crate::tr!(plugins::text_tap_function)),
        _ => None,
    }
}

/// The entries of a list field; none when it is no list.
fn list(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value.and_then(Value::as_array).into_iter().flatten()
}

/// The functions a card's buttons, rows (with their actions and switches), things (with their buttons), feed entries,
/// field and switches call: each must be among the app's `panel.calls`.
pub fn functions(card: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let mut take = |value: Option<&Value>| {
        if let Some(name) = value.and_then(Value::as_str) {
            if !found.iter().any(|known: &String| known == name) {
                found.push(name.to_string());
            }
        }
    };
    for row in list(card.get("rows")) {
        take(row.get("tap"));
        for action in list(row.get("actions")) {
            take(action.get("tap"));
        }
        take(row.get("toggle").and_then(|toggle| toggle.get("tap")));
    }
    for button in list(card.get("buttons")) {
        take(button.get("tap"));
    }
    for item in list(card.get("items")) {
        take(item.get("button").and_then(|button| button.get("tap")));
        for button in list(item.get("buttons")) {
            take(button.get("tap"));
        }
    }
    for entry in list(card.get("feed")) {
        take(entry.get("tap"));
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

    /// Entries of a feed read, at most: theirs are longer texts.
    fn entries(self) -> usize {
        match self {
            Reader::Voice => 3,
            Reader::Model => 10,
        }
    }
}

/// A number as a card's reader takes it: whole without a fraction, else two digits after the point at most; a comma
/// in Russian.
fn number_said(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let said = if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    };
    let russian = crate::locale::text::language_now().is_none_or(|code| code == crate::locale::SOURCE);
    if russian {
        said.replace('.', ",")
    } else {
        said
    }
}

/// The card's `series` in words: each named series with its last value and the unit; with tabs, those of the first
/// tab after its name: «Неделя: Выручка — 7 ₽, Расходы — 3 ₽».
fn series_said(card: &Value) -> Option<String> {
    let series = card.get("series")?;
    let unit = text(series.get("unit"));
    let (tab, lines) = match series.get("tabs").and_then(Value::as_array).and_then(|tabs| tabs.first()) {
        Some(tab) => (text(tab.get("name")), tab.get("lines")),
        None => (None, series.get("lines")),
    };
    let said: Vec<String> = list(lines)
        .filter_map(|line| {
            let name = text(line.get("name"))?;
            let last = number_said(line.get("points")?.as_array()?.last()?.as_f64()?);
            Some(match unit {
                Some(unit) => format!("{name} — {last} {unit}"),
                None => format!("{name} — {last}"),
            })
        })
        .collect();
    if said.is_empty() {
        return None;
    }
    let said = said.join(", ");
    Some(match tab {
        Some(tab) => format!("{tab}: {said}"),
        None => said,
    })
}

/// The card's `donut` in words: each part with its share in percent, «Дома — 72 %, Облако — 28 %». Nothing to share
/// (all zero) — nothing said.
fn donut_said(card: &Value) -> Option<String> {
    let parts: Vec<(&str, f64)> = list(card.get("donut").and_then(|donut| donut.get("parts")))
        .filter_map(|part| Some((text(part.get("label"))?, part.get("value")?.as_f64()?.max(0.0))))
        .collect();
    let total: f64 = parts.iter().map(|(_, value)| value).sum();
    if total <= 0.0 {
        return None;
    }
    let said: Vec<String> = parts
        .iter()
        .map(|(label, value)| {
            crate::tr!(plugins::label_percent, label = label, percent = (value / total * 100.0).round() as i64)
        })
        .collect();
    Some(said.join(", "))
}

/// The parts the voice says nothing of (docs/plans/landing-chat-tasks.md, stage 1): the controls, which a voice
/// cannot press; the look; the card's own phrase and its empty words, said in their own place; a bare trend, whose
/// number stands in `big`. Every other part of `PARTS` has words (`shown`), and a test holds it.
pub const SILENT: &[&str] = &["input", "buttons", "choice", "look", "say", "empty", "line", "bars"];

/// The card's `rings` and `clocks` in words: «Чай — до 10:03», «Москва — 14:05», in the home's time.
fn time_said(card: &Value) -> Option<String> {
    let zone = crate::talk::chat::home_zone();
    let rings = list(card.get("rings")).filter_map(|ring| {
        let label = text(ring.get("label"))?;
        let ends = chrono::DateTime::parse_from_rfc3339(text(ring.get("endsAt"))?).ok()?;
        let time = ends.with_timezone(&zone).format("%H:%M");
        Some(crate::tr!(works::label_until_time, label = label, time = time))
    });
    let now = chrono::Utc::now();
    let clocks = list(card.get("clocks")).filter_map(|clock| {
        let label = text(clock.get("label"))?;
        let offset = chrono::FixedOffset::east_opt(i32::try_from(clock.get("offset")?.as_i64()?).ok()? * 60)?;
        Some(format!("{label} — {}", now.with_timezone(&offset).format("%H:%M")))
    });
    let said: Vec<String> = rings.chain(clocks).take(6).collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// The card's `shares` in words, as the donut's: «своё — 20 %, облако — 80 %».
fn shares_said(card: &Value) -> Option<String> {
    let shares = card.get("shares")?;
    donut_said(&serde_json::json!({ "donut": shares }))
}

/// The card's `progress` in words: its text, else the share done, «40 %».
fn progress_said(card: &Value) -> Option<String> {
    let progress = card.get("progress")?;
    if let Some(words) = text(progress.get("text")) {
        return Some(words.to_string());
    }
    let value = progress.get("value")?.as_f64()?.clamp(0.0, 1.0);
    Some(format!("{} %", (value * 100.0).round() as i64))
}

/// The captions of a card's picture and 3D model, and its switch with its state: what a voice can say of them.
fn captions_said(card: &Value) -> Option<String> {
    let mut said: Vec<String> = ["picture", "model3d"]
        .iter()
        .filter_map(|part| text(card.get(*part)?.get("caption")).map(str::to_string))
        .collect();
    if let Some(toggle) = card.get("toggle") {
        if let Some(words) = text(toggle.get("text")) {
            let state = if toggle.get("on").and_then(Value::as_bool) == Some(true) {
                crate::tr!(always_on::on)
            } else {
                crate::tr!(services::turned_off)
            };
            said.push(format!("{words}, {state}"));
        }
    }
    (!said.is_empty()).then(|| said.join(". "))
}

/// The card's `feed` in words: its first entries, who and what, «Бариста: Закрыла смену; Повар: …»; the model gets
/// their time too.
fn feed_said(card: &Value, reader: Reader) -> Option<String> {
    let entries: Vec<String> = list(card.get("feed"))
        .filter_map(|entry| {
            let who = text(entry.get("who"))?;
            let words = text(entry.get("text"))?;
            Some(match (reader, text(entry.get("time"))) {
                (Reader::Model, Some(time)) => format!("{time} {who}: {words}"),
                _ => format!("{who}: {words}"),
            })
        })
        .take(reader.entries())
        .collect();
    (!entries.is_empty()).then(|| entries.join("; "))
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
        [first @ .., last] if more == 0 => crate::tr!(plugins::list_and_last, list = first.join(", "), last = last),
        all => crate::tr!(plugins::list_and_more, list = all.join(", "), more = more),
    }
}

/// The card's things (`items`) in words: for the voice their titles as one names them, five at most and how many more
/// there are; for the model each with its line, its value and its link.
fn things_said(card: &Value, reader: Reader) -> Option<String> {
    // The picked one, for the voice (docs/plans/projects-board.md, §8): «Выбрано: TAP, 07:10, 424 €».
    if reader == Reader::Voice {
        let chosen = list(card.get("items")).find(|item| picked(item));
        if let Some(chosen) = chosen {
            let words: Vec<&str> =
                ["title", "sub", "value"].into_iter().filter_map(|field| text(chosen.get(field))).collect();
            if !words.is_empty() {
                return Some(crate::tr!(plugins::picked_words, words = words.join(", ")));
            }
        }
    }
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
            let title = crate::tr!(plugins::title, title = title);
            let progress = || {
                let share = item.get("progress")?.as_f64()?;
                Some(crate::tr!(plugins::percent_done, percent = (share * 100.0).round() as i64))
            };
            match reader {
                Reader::Voice => title,
                Reader::Model => std::iter::once(title)
                    .chain(["sub", "value"].into_iter().filter_map(|field| text(item.get(field)).map(String::from)))
                    .chain(progress())
                    .chain(picked(item).then(|| crate::tr!(plugins::picked)))
                    .chain(text(item.get("link")).map(String::from))
                    .collect::<Vec<_>>()
                    .join(" — "),
            }
        })
        .collect();
    let more = things.len() - read.len();
    match reader {
        _ if read.is_empty() => None,
        Reader::Voice => Some(in_a_row(&read, more)),
        Reader::Model if more > 0 => Some(crate::tr!(plugins::list_and_more, list = read.join("; "), more = more)),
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
    let said = crate::tr!(plugins::file_title, title = name);
    Some(match (reader, address) {
        (Reader::Model, Some(address)) => format!("{said}: {address}"),
        _ => said,
    })
}

/// What a card shows, in sentences: the title with the number and its change, the caption, the series and the ring of
/// shares, the rows (or what it says when it shows nothing), the feed, the things, the tiles, the file; as many rows,
/// entries, things and characters as the reader takes. The things follow the title when no number stands there, as one
/// names them: «Фильмы на вечер: «Тихий берег», «Звёздный почтальон» и «Последний рейс»».
fn shown(title: &str, card: &Value, reader: Reader) -> String {
    let mut parts: Vec<String> = Vec::new();
    let big = text(card.get("big"));
    let delta = text(card.get("delta").and_then(|delta| delta.get("text")));
    let mut head = title.trim().to_string();
    if let Some(big) = big {
        head = if head.is_empty() { big.to_string() } else { format!("{head}: {big}") };
    }
    if let Some(delta) = delta {
        head = if head.is_empty() { delta.to_string() } else { format!("{head}, {delta}") };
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
    let charts: Vec<String> = [series_said(card), donut_said(card)].into_iter().flatten().collect();
    let shows_charts = !charts.is_empty();
    parts.extend(charts);
    let file = file_said(card, reader);
    let feed = feed_said(card, reader);
    let rows: Vec<String> = list(card.get("rows"))
        .take(reader.things())
        .filter_map(|row| {
            let words = text(row.get("text"))?;
            let words = match text(row.get("who")) {
                Some(who) => format!("{who}: {words}"),
                None => words.to_string(),
            };
            let mut line = match text(row.get("time")) {
                Some(time) => format!("{time} {words}"),
                None => words,
            };
            if let Some(value) = text(row.get("value")) {
                line = format!("{line} — {value}");
            }
            // `mark: "done"` (docs/plugins/cards.md); `true` as the first cards had it.
            let mark = row.get("mark");
            if mark.and_then(Value::as_bool) == Some(true) || mark.and_then(Value::as_str) == Some("done") {
                line = format!("{line}, готово");
            }
            match row.get("toggle").and_then(|toggle| toggle.get("on")).and_then(Value::as_bool) {
                Some(true) => line = format!("{line}, {}", crate::tr!(always_on::on)),
                Some(false) => line = format!("{line}, {}", crate::tr!(services::turned_off)),
                None => {}
            }
            Some(line)
        })
        .collect();
    if !rows.is_empty() {
        parts.push(rows.join("; "));
    } else if let Some(empty) =
        text(card.get("empty")).filter(|_| !listed && file.is_none() && feed.is_none() && !shows_charts)
    {
        parts.push(empty.to_string());
    }
    parts.extend(feed);
    parts.extend(things);
    parts.extend(table_said(card, reader));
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
    parts.extend(time_said(card));
    parts.extend(shares_said(card));
    parts.extend(progress_said(card));
    parts.extend(captions_said(card));
    parts.extend(file);
    parts.retain(|part| !part.is_empty());
    let spoken = parts.join(". ");
    spoken.chars().take(reader.most()).collect()
}

/// A `table` in words (docs/plans/projects-board.md, §8): the picked row's cells with their heads, «Eufy X8: шум 55 дБ,
/// цена 389 $»; with none picked, the voice names the rows by their first cell, the model reads them all.
fn table_said(card: &Value, reader: Reader) -> Option<String> {
    let table = card.get("table")?;
    let head: Vec<&str> = list(table.get("head")).filter_map(|cell| text(Some(cell))).collect();
    let rows: Vec<Vec<&str>> =
        list(table.get("rows")).map(|row| list(Some(row)).filter_map(|cell| text(Some(cell))).collect()).collect();
    let row_said = |row: &[&str]| -> Option<String> {
        let (name, rest) = row.split_first()?;
        let cells: Vec<String> = rest
            .iter()
            .enumerate()
            .map(|(at, cell)| match head.get(at + 1).filter(|head| !head.trim().is_empty()) {
                Some(head) => format!("{} {cell}", head.to_lowercase()),
                None => cell.to_string(),
            })
            .collect();
        Some(if cells.is_empty() { name.to_string() } else { format!("{name}: {}", cells.join(", ")) })
    };
    let picked = table.get("picked").and_then(Value::as_u64).map(|at| at as usize).filter(|at| *at < rows.len());
    match reader {
        Reader::Voice => {
            if let Some(at) = picked {
                return row_said(&rows[at]).map(|said| crate::tr!(plugins::picked_said, said = said));
            }
            let names: Vec<String> =
                rows.iter().take(reader.things()).filter_map(|row| row.first().map(|name| name.to_string())).collect();
            (!names.is_empty()).then(|| in_a_row(&names, rows.len().saturating_sub(names.len())))
        }
        Reader::Model => {
            let all: Vec<String> = rows
                .iter()
                .enumerate()
                .filter_map(|(at, row)| {
                    let said = row_said(row)?;
                    Some(if picked == Some(at) { format!("{said} ({})", crate::tr!(plugins::picked)) } else { said })
                })
                .collect();
            (!all.is_empty()).then(|| all.join("; "))
        }
    }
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

    /// docs/plans/landing-chat-tasks.md, stage 1: every part of the kit has words for the voice, or is named silent
    /// (`SILENT`) — a new part comes with its words, or the station and the search would lose it.
    /// The cards the phones test their drawing on (docs/plans/phone-cards/samples/cards.json): each passes the check, and
    /// together they have every part of the kit.
    #[test]
    fn the_phones_sample_cards_are_cards_and_have_every_part() {
        let file = "../../docs/plans/phone-cards/samples/cards.json";
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        // The public tree has no plans.
        let Ok(samples) = std::fs::read_to_string(file) else { return };
        let samples: Vec<Value> = serde_json::from_str(&samples).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for sample in &samples {
            let card = &sample["card"];
            assert_eq!(check(card), Vec::<String>::new(), "{}", sample["name"]);
            seen.extend(card.as_object().unwrap().keys().cloned());
        }
        for (part, _) in PARTS {
            assert!(seen.contains(*part), "no sample has the part «{part}»");
        }
    }

    #[test]
    fn every_part_has_words_for_the_voice_or_is_named_silent() {
        let samples = json!({
            "big": "92,40 ₽",
            "delta": {"text": "+2%", "tone": "up"},
            "cap": "Доллар",
            "series": {"lines": [{"name": "Свет", "points": [1, 2]}]},
            "tiles": [{"label": "Чт", "value": "+9°"}],
            "picture": {"name": "a.jpg", "caption": "Кухня"},
            "model3d": {"name": "a.glb", "caption": "Стул"},
            "clocks": [{"label": "Москва", "offset": 180}],
            "rings": [{"label": "Чай", "endsAt": "2026-11-13T10:00:00Z", "total": 180}],
            "shares": {"parts": [{"label": "своё", "value": 20}]},
            "donut": {"parts": [{"label": "дома", "value": 3}]},
            "rows": [{"text": "Молоко"}],
            "feed": [{"who": "Повар", "text": "Готово"}],
            "items": [{"title": "Тихий берег"}],
            "table": {"head": ["Пылесос", "Цена"], "rows": [["Ровер", "380 $"]]},
            "file": {"address": "files/a.pdf", "title": "Список"},
            "progress": {"value": 0.4},
            "toggle": {"text": "Звук", "on": true, "tap": "sound"}
        });
        for (part, _) in PARTS {
            if SILENT.contains(part) {
                continue;
            }
            let sample =
                samples.get(*part).unwrap_or_else(|| panic!("no sample of «{part}»: give it one and its words"));
            let card = json!({ *part: sample });
            assert!(!speech("", &card).trim().is_empty(), "«{part}» has no words for the voice");
        }
        assert_eq!(speech("", &json!({ "progress": {"value": 0.4} })), "40 %");
        let euro = json!({ "big": "101,20 ₽", "delta": { "text": "+0,4%" }, "cap": "Евро" });
        assert_eq!(speech("", &euro), "101,20 ₽, +0,4%. Евро");
        assert!(speech("", &json!({ "rings": [{"label": "Чай", "endsAt": "2026-11-13T10:00:00Z"}] }))
            .starts_with("Чай — до "));
    }

    /// The landing's shapes (docs/plans/projects-board.md, §8): three vacuums by noise and price, one picked; three
    /// flights, one taken.
    #[test]
    fn a_table_and_a_picked_thing_are_checked_and_said() {
        let vacuums = json!({"table": {
            "head": ["Модель", "Шум", "Цена"],
            "rows": [["Eufy X8", "55 дБ", "389 $"], ["Roborock S8", "67 дБ", "499 $"], ["Dreame L10", "62 дБ", "349 $"]],
            "picked": 0
        }});
        assert!(check(&vacuums).is_empty(), "{:?}", check(&vacuums));
        assert_eq!(speech("Пылесосы", &vacuums), "Пылесосы. Выбрано: Eufy X8: шум 55 дБ, цена 389 $");
        assert!(for_model("Пылесосы", &vacuums).contains("Eufy X8: шум 55 дБ, цена 389 $ (выбрано); Roborock S8"));
        let ragged = json!({"table": {"head": ["А", "Б"], "rows": [["1"]]}});
        assert_eq!(check(&ragged).len(), 1, "a row of another width");
        let far = json!({"table": {"head": ["А"], "rows": [["1"]], "picked": 3}});
        assert_eq!(check(&far), vec!["table.picked: номер строки с нуля, меньше 1"]);
        let wide = json!({"table": {"head": ["1", "2", "3", "4", "5", "6", "7"], "rows": []}});
        assert_eq!(check(&wide).len(), 1, "seven columns");
        let flights = json!({"items": [
            {"title": "TAP", "sub": "07:10", "value": "424 €", "picked": true},
            {"title": "Iberia", "sub": "09:40", "value": "389 €"}
        ]});
        assert!(check(&flights).is_empty(), "{:?}", check(&flights));
        assert_eq!(speech("Рейсы", &flights), "Рейсы: Выбрано: TAP, 07:10, 424 €");
        let two = json!({"items": [{"title": "А", "picked": true}, {"title": "Б", "picked": true}]});
        assert_eq!(check(&two), vec!["items: выбранная вещь одна, picked у одной"]);
        let word = json!({"items": [{"title": "А", "picked": "да"}]});
        assert_eq!(check(&word), vec!["items[0].picked: да или нет"]);
    }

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
        // The desk draws only the skies (docs/plans/desk-widgets.md, decision 7), yet an installed app's decoration is
        // still a card: the desk leaves it out, the check does not refuse it.
        assert!(SKIES.iter().all(|sky| SCENES.iter().any(|(scene, _)| scene == sky)), "every sky is a scene");
        assert!(is_sky("rain") && is_sky("stars") && !is_sky("sparkles") && !is_sky("grid"));
        assert_eq!(check(&json!({"big": "1", "look": {"scene": "sparkles"}})), Vec::<String>::new());
        // What each size shows is told for the manifest's four sizes, in their order.
        let sizes: Vec<&str> = crate::plugins::manifest::TileSize::ALL.iter().map(|size| size.as_str()).collect();
        assert_eq!(BY_SIZE.iter().map(|(size, _)| *size).collect::<Vec<_>>(), sizes);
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
        // A site's mark (mcp/link_pictures.rs) is a picture's reference, as `picture` is.
        let marked = json!({"items": [{"title": "Чайник", "mark": {"address": "files/work/17/icon.png"}}]});
        assert_eq!(check(&marked), Vec::<String>::new());
        let marked = json!({"items": [{"title": "Чайник", "mark": {"address": "https://shop.test/icon.png"}}]});
        assert_eq!(check(&marked), vec!["items[0].mark: {name: имя файла в своей папке} или {address: files/…}"]);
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

    /// The one problem a card with this part has, or a failure that shows them all.
    fn one_problem(part: &str, value: Value) -> String {
        let problems = check(&json!({ part: value }));
        assert_eq!(problems.len(), 1, "{value}: {problems:?}");
        problems[0].clone()
    }

    /// Kit 2 `series` (docs/plans/widgets-apps.md, §1): one set of 1–4 named series or 2–3 tabs of sets; a line takes
    /// 200 points, bars 60; stacked bars have no previous period; the first thing wrong is named with its place.
    #[test]
    fn a_series_is_one_set_or_two_to_three_tabs_of_named_lines() {
        let week: Vec<i64> = (1..=7).collect();
        for good in [
            json!({"lines": [{"name": "Выручка", "points": week, "previous": [1, 1, 2], "tone": "up"}]}),
            json!({"kind": "bars", "unit": "₽", "labels": ["Пн", "Вт"], "lines": [
                {"name": "Выручка", "points": [5, 7]}, {"name": "Расходы", "points": [3, 2], "tone": null}
            ]}),
            json!({"kind": "stacked", "tabs": [
                {"name": "Неделя", "labels": ["Пн", "Вт"], "lines": [{"name": "Зал", "points": [5, 7]}]},
                {"name": "Месяц", "lines": [{"name": "Зал", "points": [30, 41]}, {"name": "Доставка", "points": [3, 4]}]}
            ]}),
            json!({"kind": "line", "lines": [{"name": "Пусто", "points": []}]}),
        ] {
            assert_eq!(check(&json!({"series": good})), Vec::<String>::new(), "{good}");
        }
        let line = |points: Value| json!({"name": "Выручка", "points": points});
        let sixty_one: Vec<i64> = (0..61).collect();
        let lines: Vec<Value> = (0..5).map(|n| line(json!([n]))).collect();
        let tab = |name: &str| json!({"name": name, "lines": [line(json!([1]))]});
        for (wrong, about) in [
            (json!([1, 2]), "series: {kind?"),
            (json!({"kind": "pie", "lines": [line(json!([1]))]}), "series.kind: line, bars или stacked"),
            (json!({"unit": "рублей в сутки", "lines": [line(json!([1]))]}), "series.unit: строка до 12 знаков"),
            (json!({"points": [1, 2]}), "series: нужно что-то одно, lines или tabs"),
            (json!({"lines": [line(json!([1]))], "tabs": [tab("А"), tab("Б")]}), "series: нужно что-то одно"),
            (json!({"lines": []}), "series.lines: 1–4 ряда"),
            (json!({"lines": lines}), "series.lines: 1–4 ряда"),
            (json!({"lines": ["Выручка"]}), "series.lines[0]: 1–4 ряда"),
            (json!({"lines": [{"points": [1]}]}), "series.lines[0].name: нужна строка до 40 знаков"),
            (json!({"lines": [line(json!(["1"]))]}), "series.lines[0].points: до 200 чисел"),
            (json!({"kind": "bars", "lines": [line(json!(sixty_one))]}), "series.lines[0].points: до 60 чисел"),
            (
                json!({"kind": "stacked", "lines": [{"name": "Зал", "points": [1], "previous": [1]}]}),
                "series.lines[0].previous: у stacked прошлого периода нет",
            ),
            (json!({"lines": [{"name": "Зал", "points": [1], "previous": "вчера"}]}), "series.lines[0].previous"),
            (json!({"lines": [{"name": "Зал", "points": [1], "tone": "green"}]}), "series.lines[0].tone: up, down"),
            (json!({"labels": ["x".repeat(21)], "lines": [line(json!([1]))]}), "series.labels: до 200 подписей"),
            (json!({"labels": ["Пн"], "tabs": [tab("А"), tab("Б")]}), "series.labels: у вкладок свои labels"),
            (json!({"tabs": [tab("А")]}), "series.tabs: 2–3 вкладки"),
            (json!({"tabs": [tab("А"), tab("Б"), tab("В"), tab("Г")]}), "series.tabs: 2–3 вкладки"),
            (json!({"tabs": [tab("А"), {"name": "", "lines": []}]}), "series.tabs[1].name: нужна строка до 20 знаков"),
            (json!({"tabs": [tab("А"), {"name": "Б"}]}), "series.tabs[1].lines: 1–4 ряда"),
            (
                json!({"kind": "bars", "tabs": [tab("А"), {"name": "Б", "lines": [line(json!(sixty_one))]}]}),
                "series.tabs[1].lines[0].points: до 60 чисел",
            ),
        ] {
            let problem = one_problem("series", wrong.clone());
            assert!(problem.starts_with(about), "{wrong}: {problem}");
        }
    }

    /// Kit 2 `donut`: 1–6 parts, each a label and a value not below zero, with a short value and text in the middle.
    #[test]
    fn a_donut_has_one_to_six_parts_of_values_not_below_zero() {
        let good = json!({"parts": [{"label": "Дома", "value": 72}, {"label": "Облако", "value": 28.5, "tone": "flat"}],
                          "value": "72 %", "text": "дома"});
        assert_eq!(check(&json!({"donut": good})), Vec::<String>::new());
        let part = |n: i64| json!({"label": format!("Часть {n}"), "value": n});
        let seven: Vec<Value> = (0..7).map(part).collect();
        for (wrong, about) in [
            (json!({"parts": []}), "donut: {parts"),
            (json!({"parts": seven}), "donut: {parts"),
            (json!([part(1)]), "donut: {parts"),
            (json!({"parts": [{"label": "Минус", "value": -1}]}), "donut.parts[0]: {label, value: число от 0"),
            (json!({"parts": [part(1), {"label": "x".repeat(41), "value": 1}]}), "donut.parts[1]: {label"),
            (json!({"parts": [{"label": "Да", "value": "72"}]}), "donut.parts[0]: {label"),
            (json!({"parts": [{"label": "Да", "value": 1, "tone": "red"}]}), "donut.parts[0].tone: up, down"),
            (json!({"parts": [part(1)], "value": "x".repeat(21)}), "donut.value: строка до 20 знаков"),
            (json!({"parts": [part(1)], "text": 5}), "donut.text: строка до 40 знаков"),
        ] {
            let problem = one_problem("donut", wrong.clone());
            assert!(problem.starts_with(about), "{wrong}: {problem}");
        }
    }

    /// Kit 2 `feed`: up to 20 entries, each who and what with words in them, a short time, a picture as elsewhere, a
    /// whole count and a function to tap.
    #[test]
    fn a_feed_lists_up_to_twenty_entries_of_who_and_what() {
        let good = json!([
            {"who": "Бариста", "text": "Закрыла смену", "time": "2026-12-07T10:05:00Z", "count": 3,
             "picture": {"name": "a.jpg"}, "tap": "open", "with": {"id": 1}},
            {"who": "Повар", "text": "Привезли молоко", "picture": {"address": "files/home/Photos/milk.jpg"}, "count": 0}
        ]);
        assert_eq!(check(&json!({"feed": good})), Vec::<String>::new());
        let entry = json!({"who": "Кассир", "text": "Касса открыта"});
        let many: Vec<Value> = (0..21).map(|_| entry.clone()).collect();
        assert_eq!(check(&json!({"feed": many})), vec!["feed: список до 20"]);
        assert_eq!(check(&json!({"feed": entry.clone()})), vec!["feed: список до 20"]);
        for (wrong, about) in [
            (json!("Кассир"), "feed[0]: {who, text"),
            (json!({"who": " ", "text": "Касса"}), "feed[0].who: нужна строка до 60 знаков"),
            (json!({"who": "Кассир"}), "feed[0].text: нужна строка до 300 знаков"),
            (json!({"who": "Кассир", "text": "x".repeat(301)}), "feed[0].text: нужна строка до 300 знаков"),
            (json!({"who": "Кассир", "text": "Касса", "time": 1700000000}), "feed[0].time: строка до 40 знаков"),
            (json!({"who": "Кассир", "text": "Касса", "picture": {}}), "feed[0].picture: {name"),
            (json!({"who": "Кассир", "text": "Касса", "count": -1}), "feed[0].count: целое число от 0"),
            (json!({"who": "Кассир", "text": "Касса", "count": 1.5}), "feed[0].count: целое число от 0"),
            (json!({"who": "Кассир", "text": "Касса", "tap": "open it"}), "feed[0].tap: имя функции"),
        ] {
            let problem = one_problem("feed", json!([wrong.clone()]));
            assert!(problem.starts_with(about), "{wrong}: {problem}");
        }
    }

    /// Kit 2 rows: a person's initial, up to two actions or one switch (never both), each tapping a function.
    #[test]
    fn a_row_has_two_actions_or_a_switch_and_a_round_initial() {
        let good = json!([
            {"text": "Счёт за молоко", "value": "4 200 ₽", "who": "Повар", "actions": [
                {"text": "Да", "tap": "approve", "with": {"id": 7}, "tone": "main"},
                {"text": "Нет", "tap": "decline", "tone": "danger"}
            ]},
            {"text": "Напоминать о смене", "toggle": {"on": true, "tap": "remind", "with": {"rule": 2}}, "tap": "open"},
            {"text": "Без кнопок", "actions": null, "toggle": null}
        ]);
        assert_eq!(check(&json!({"rows": good})), Vec::<String>::new());
        let action = json!({"text": "Да", "tap": "approve"});
        for (wrong, about) in [
            (json!({"text": "Счёт", "who": ""}), "rows[0].who: нужна строка до 60 знаков"),
            (json!({"text": "Счёт", "actions": [action, action, action]}), "rows[0].actions: список до 2"),
            (json!({"text": "Счёт", "actions": action}), "rows[0].actions: список до 2"),
            (
                json!({"text": "Счёт", "actions": [{"text": "Да", "tap": "approve", "tone": "green"}]}),
                "rows[0].actions[0]: {text",
            ),
            (
                json!({"text": "Счёт", "actions": [{"text": "Подтвердить и закрыть смену", "tap": "approve"}]}),
                "rows[0].actions[0]",
            ),
            (json!({"text": "Счёт", "actions": [{"text": "Да"}]}), "rows[0].actions[0]: {text до 24 знаков"),
            (json!({"text": "Счёт", "toggle": {"on": "да", "tap": "remind"}}), "rows[0].toggle: {on: да/нет"),
            (json!({"text": "Счёт", "toggle": {"on": true}}), "rows[0].toggle: {on: да/нет"),
            (
                json!({"text": "Счёт", "actions": [action], "toggle": {"on": true, "tap": "remind"}}),
                "rows[0]: нужно что-то одно, actions или toggle",
            ),
        ] {
            let problem = one_problem("rows", json!([wrong.clone()]));
            assert!(problem.starts_with(about), "{wrong}: {problem}");
        }
        let fifty_one: Vec<Value> = (0..51).map(|n| json!({"text": format!("Строка {n}")})).collect();
        assert_eq!(check(&json!({"rows": fifty_one})), vec!["rows: список до 50"]);
    }

    /// Kit 2 things: progress from 0 to 1 and up to two buttons, next to the old one button but never with it; a tone
    /// on `line` and `bars` is a meaning.
    #[test]
    fn a_thing_has_progress_and_two_buttons_and_a_line_has_a_tone() {
        let good = json!([
            {"title": "Заказ 12", "progress": 0.4, "buttons": [{"text": "Готово", "tap": "done"}, {"text": "Позже", "tap": "later"}]},
            {"title": "Заказ 13", "progress": 1, "button": {"text": "Открыть", "tap": "open"}}
        ]);
        assert_eq!(check(&json!({"items": good})), Vec::<String>::new());
        let button = json!({"text": "Да", "tap": "done"});
        for (wrong, about) in [
            (json!({"title": "Заказ", "progress": 1.5}), "items[0].progress: число от 0 до 1"),
            (json!({"title": "Заказ", "progress": "40%"}), "items[0].progress: число от 0 до 1"),
            (json!({"title": "Заказ", "buttons": [button, button, button]}), "items[0].buttons: список до 2"),
            (
                json!({"title": "Заказ", "buttons": [button, {"text": "Нет"}]}),
                "items[0].buttons[1]: {text до 40 знаков",
            ),
            (json!({"title": "Заказ", "button": button, "buttons": [button]}), "items[0]: нужно что-то одно, button"),
        ] {
            let problem = one_problem("items", json!([wrong.clone()]));
            assert!(problem.starts_with(about), "{wrong}: {problem}");
        }
        for part in ["line", "bars"] {
            assert_eq!(check(&json!({ part: {"points": [1, 2], "tone": "down"} })), Vec::<String>::new());
            assert_eq!(
                one_problem(part, json!({"points": [1], "tone": "#ff0000"})),
                format!("{part}.tone: up, down или flat")
            );
        }
    }

    /// Every new tap of Kit 2 is a function the app must have among its `panel.calls`.
    #[test]
    fn the_functions_of_kit_2_are_its_actions_switches_buttons_and_entries() {
        let card = json!({
            "rows": [
                {"text": "Счёт", "tap": "open", "actions": [{"text": "Да", "tap": "approve"}, {"text": "Нет", "tap": "decline"}]},
                {"text": "Правило", "toggle": {"on": false, "tap": "rule"}}
            ],
            "items": [{"title": "Заказ", "buttons": [{"text": "Готово", "tap": "done"}, {"text": "Открыть", "tap": "open"}]}],
            "feed": [{"who": "Бариста", "text": "Закрыла смену", "tap": "entry"}]
        });
        assert_eq!(check(&card), Vec::<String>::new());
        assert_eq!(functions(&card), vec!["open", "approve", "decline", "rule", "done", "entry"]);
    }

    /// Kit 2 said aloud: a series by its names and last values, a donut by its parts in percents, a feed by its first
    /// entries, a row with its person and its switch; the model hears a thing's progress too.
    #[test]
    fn kit_2_parts_are_said_by_their_names_values_and_entries() {
        let series = json!({"series": {"unit": "₽", "lines": [
            {"name": "Выручка", "points": [5, 7.25]}, {"name": "Расходы", "points": [3, 2]}
        ]}});
        assert_eq!(speech("Кафе", &series), "Кафе. Выручка — 7,25 ₽, Расходы — 2 ₽");
        let tabs = json!({"series": {"kind": "bars", "tabs": [
            {"name": "Неделя", "lines": [{"name": "Гости", "points": [40, 52]}]},
            {"name": "Месяц", "lines": [{"name": "Гости", "points": [900]}]}
        ]}, "empty": "Пусто"});
        assert_eq!(speech("Кафе", &tabs), "Кафе. Неделя: Гости — 52");
        let donut = json!({"donut": {"parts": [{"label": "Дома", "value": 72}, {"label": "Облако", "value": 28}], "value": "72 %"}});
        assert_eq!(speech("Где думает", &donut), "Где думает. Дома — 72 %, Облако — 28 %");
        let zero = json!({"donut": {"parts": [{"label": "Дома", "value": 0}]}, "empty": "Пока ничего"});
        assert_eq!(speech("Где думает", &zero), "Где думает. Пока ничего");
        let entries: Vec<Value> = ["Бариста", "Повар", "Кассир", "Администратор"]
            .iter()
            .map(|who| json!({"who": who, "text": "на месте", "time": "10:05"}))
            .collect();
        let feed = json!({"feed": entries});
        assert_eq!(speech("Команда", &feed), "Команда. Бариста: на месте; Повар: на месте; Кассир: на месте");
        assert!(
            for_model("Команда", &feed).ends_with("10:05 Администратор: на месте"),
            "{}",
            for_model("Команда", &feed)
        );
        let rows = json!({"rows": [
            {"text": "Счёт за молоко", "who": "Повар", "value": "4 200 ₽", "actions": [{"text": "Да", "tap": "approve"}]},
            {"text": "Напоминать о смене", "toggle": {"on": true, "tap": "remind"}},
            {"text": "Ночной режим", "toggle": {"on": false, "tap": "night"}}
        ]});
        assert_eq!(
            speech("Ждут ответа", &rows),
            "Ждут ответа. Повар: Счёт за молоко — 4 200 ₽; Напоминать о смене, включено; Ночной режим, выключено"
        );
        let things = json!({"items": [{"title": "Заказ 12", "value": "3 шт.", "progress": 0.4, "link": "https://example.com/12"}]});
        assert_eq!(
            for_model("Заказы", &things),
            "Заказы: «Заказ 12» — 3 шт. — готово на 40 % — https://example.com/12"
        );
    }

    /// `missing` names exactly the fields `check` refuses as no part: every part of `PARTS` is one, anything else is
    /// asked of the kit and not found.
    #[test]
    fn missing_names_the_fields_that_are_no_parts() {
        for (part, _) in PARTS {
            assert!(missing(&json!({ *part: null })).is_empty(), "{part}");
            let problems = check(&json!({ *part: null }));
            assert!(!problems.iter().any(|problem| problem.contains("нет такой детали")), "{part}: {problems:?}");
        }
        let card = json!({"big": "12", "funnel": {"steps": [1, 2]}, "series": {"lines": [{"name": "А", "points": [1]}]}, "map": {}});
        let mut asked = missing(&card);
        asked.sort();
        assert_eq!(asked, vec!["funnel", "map"]);
        let refused: Vec<String> =
            check(&card).into_iter().filter(|problem| problem.starts_with("нет такой детали")).collect();
        assert_eq!(refused.len(), 2, "{refused:?}");
        assert!(missing(&json!("не карточка")).is_empty());
        assert!(missing(&json!({"big": "1"})).is_empty());
    }
}
