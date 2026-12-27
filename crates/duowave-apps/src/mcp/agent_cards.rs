//! An agent's card (docs/plans/own-agent/result-cards.md, «The format»): what an agent found, in a fixed format of its
//! own («format 1»), checked and turned into the parts of a card (`bus/cards.rs`) by code. No model lays a card out,
//! ours or the agent's: the agent fills the format, the panel draws the parts. The format stays when the parts change.
//!
//! - `items`, the things found, up to 10: the part `items`, an item's `button` a reply with its own words;
//! - `numbers`: one becomes `big` with `cap` and `delta`, two to four become `tiles` (their changes dropped);
//! - `trend`: `bars` with labels and at most 12 points, else `line`;
//! - `file`: the part `file`;
//! - `buttons`, up to 3 replies;
//! - `say`, the card's own words for the voice;
//! - `parts`: the kit's parts themselves («format 2», docs/architecture/cards.md), checked by the same code as an app's
//!   card (`bus::cards::check`). No `tap` of an app's function (an agent has none: its replies are format 1's
//!   `buttons`), and no picture, 3D model or file by name (those come by format 1, taken into the work's folder).
//!   A part the kit lacks is refused and written as `kit.missing` by the caller (`missing_parts`).
//!
//! Pictures and files are named by an `https://` address, or by the built-in agent with a path in the folders DuoWave
//! shares with it. They are taken into the work's folder (`Media`, agent_media.rs) before the card is kept; what could
//! not be taken is left out, and the card is shown without it.
//!
//! An item with a `link` and no picture, or with one that could not be taken, gets the picture its page names for
//! itself, as a messenger's link preview (`Source::Page`, link_pictures.rs): `og:image`, `twitter:image`, else the
//! site's icon, shown small as the item's `mark`. The hand check of 11.12: cards came without pictures unless the
//! person asked. No model is asked, and no word of the page is read.

use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::talk::works::WorkCard;

/// The most of one call, in bytes.
pub const CALL_MAX: usize = 32 * 1024;
/// After this many refused cards of one task, the line takes no more cards for it: the work ends with its text.
pub const REFUSALS_MAX: u32 = 3;
const TITLE_MAX: usize = 120;
const SUB_MAX: usize = 200;
const VALUE_MAX: usize = 40;
const SAY_MAX: usize = 500;
const BUTTON_MAX: usize = 40;
const LABEL_MAX: usize = 40;
const CHANGE_MAX: usize = 80;
const LINK_MAX: usize = 2000;
const ITEMS_MAX: usize = 10;
const NUMBERS_MAX: usize = 4;
const TREND_MAX: usize = 60;
const BUTTONS_MAX: usize = 3;
/// A trend with labels and at most this many points is drawn as bars.
const BARS_MAX: usize = 12;
/// The card in words for the search and the model: at most this many characters.
const WORDS_MAX: usize = 4000;
/// The fields of the format, as a refusal names them.
const FIELDS: &str = "task, say, title, items, numbers, trend, file, buttons, parts";
/// Format 2's parts that name a file of the home: they come by format 1, taken into the work's folder.
const PARTS_BY_FORMAT_1: &[&str] = &["picture", "model3d", "file", "items", "feed"];
/// Where the built-in agent sees the folders DuoWave shares with it (docs/plans/own-agent/agent-box-checks.md):
/// `agent_media::MACHINE_HOME` with its slash.
pub const SHARED_ROOT: &str = "/opt/data/DuoWave/";

/// Where a picture or a file of a card comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An `https://` address: downloaded once, with the agent's proxy check on every address on the way.
    Address(String),
    /// A path in a folder DuoWave shares with the built-in agent (`/opt/data/DuoWave/…`).
    Path(String),
    /// A thing a tool of a connection gave, by its name `g-…` (talk/given.rs).
    Given(String),
    /// An item's page, for the picture it names for itself (link_pictures.rs).
    Page(Page),
}

/// An item's page as the source of its picture: its own picture first, when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The item's own picture: the page is looked at only when it could not be taken.
    pub given: Option<Box<Source>>,
    /// The item's `link`.
    pub link: String,
    /// The links of the card's items with no picture of their own: looked at together, on the first one's turn, so a
    /// card waits for its slowest page, never for their sum.
    pub card: Vec<String>,
}

impl Source {
    /// The address or the path as the agent gave it.
    pub fn as_str(&self) -> &str {
        match self {
            Source::Address(address) | Source::Path(address) | Source::Given(address) => address,
            Source::Page(page) => page.given.as_deref().map_or(&page.link, Source::as_str),
        }
    }

    /// The name at the end of it: «poster.jpg».
    pub fn name(&self) -> String {
        let text = self.as_str();
        let path = text.split(['?', '#']).next().unwrap_or(text);
        path.rsplit('/').find(|piece| !piece.is_empty()).unwrap_or(path).to_string()
    }
}

/// What a file became: the address of the copy in the home's files (`files/work/<id>/…`), or of the built-in agent's
/// own file in its folder, and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub address: String,
    pub size: Option<u64>,
    /// The site's own mark (its icon, link_pictures.rs), not a picture of the thing: the item shows it small, as its
    /// `mark`.
    pub mark: bool,
}

/// Takes an agent's pictures and files into its work's folder (agent_media.rs). `own`: the built-in agent, whose
/// paths in its shared folders are taken too.
#[async_trait]
pub trait Media: Send + Sync {
    /// A picture: copied into the work's folder, so a change of the file does not change the card. A `Source::Page`
    /// gives the item's own picture, else the one its page names.
    async fn picture(&self, work: &str, from: &Source, own: bool) -> Result<Taken, String>;
    /// A file: copied from an address; a path of the built-in agent's folders stays where it is.
    async fn file(&self, work: &str, from: &Source, own: bool) -> Result<Taken, String>;
    /// A page an agent with no computer wrote (agent_pages.rs), kept where the work's files go under a free name.
    async fn page(&self, _work: &str, _name: &str, _html: &str) -> Result<Taken, String> {
        Err("no way to keep pages here".into())
    }
    /// A page kept before, written anew in its place.
    async fn page_again(&self, _address: &str, _html: &str) -> Result<(), String> {
        Err("no way to keep pages here".into())
    }
}

/// A card in the format, checked: its parts, with the pictures and the file still to take.
#[derive(Debug, Clone, PartialEq)]
pub struct Shaped {
    /// The card's own title; none: the work's.
    pub title: Option<String>,
    /// The parts, without the pictures and the file.
    pub parts: Map<String, Value>,
    /// The pictures of `items`, by the item's place: the ones given, and the pages of the items with a link
    /// (`Source::Page`).
    pub pictures: Vec<(usize, Source)>,
    /// The file, with its title.
    pub file: Option<(Source, Option<String>)>,
    /// The card in words, for the search and the model: the titles, the values, the links.
    pub words: Vec<String>,
}

impl Shaped {
    /// How many things of the card have no picture of their own: none given, or none came (a site's mark is not one).
    pub fn unpictured(&self) -> usize {
        let items = self.parts.get("items").and_then(Value::as_array);
        items.map_or(0, |items| items.iter().filter(|item| item.get("picture").is_none()).count())
    }

    /// A picture taken: the item shows its copy, as its `picture`, or as its `mark` when it is the site's icon.
    pub fn put_picture(&mut self, item: usize, taken: &Taken) {
        if let Some(Value::Array(items)) = self.parts.get_mut("items") {
            if let Some(Value::Object(item)) = items.get_mut(item) {
                let field = if taken.mark { "mark" } else { "picture" };
                item.insert(field.into(), json!({ "address": taken.address }));
            }
        }
    }

    /// The file taken: the part `file`.
    pub fn put_file(&mut self, taken: &Taken, title: Option<&str>) {
        let mut file = Map::new();
        file.insert("address".into(), Value::String(taken.address.clone()));
        if let Some(title) = title {
            file.insert("title".into(), Value::String(title.to_string()));
        }
        if let Some(size) = taken.size {
            file.insert("size".into(), json!(size));
        }
        self.parts.insert("file".into(), Value::Object(file));
    }

    /// A file that stays with the agent (a far agent's path, or an address that could not be taken): the card names
    /// it, when nothing else shows (docs/plans/own-agent/result-cards.md, «Pictures and files»).
    pub fn file_stays(&mut self, name: &str) {
        if !self.parts.contains_key("cap") {
            self.parts.insert("cap".into(), Value::String(crate::tr!(own_agent::file_name_stayed, name = name)));
        }
    }

    /// A file the person has, of a kind a card does not carry: the card has its name.
    pub fn file_named(&mut self, name: &str) {
        self.parts.entry("cap").or_insert_with(|| Value::String(name.to_string()));
    }

    /// Whether the card shows anything but its words for the voice.
    pub fn shows(&self) -> bool {
        self.parts.keys().any(|part| part != "say")
    }

    /// The card kept with its work: its parts, its words for the voice (`bus::cards::speech`, up to five things,
    /// without its own phrase: «Подробнее» reads what it shows) and for the search.
    pub fn kept(self, work_title: &str, at: u64) -> WorkCard {
        let title = self.title.clone().unwrap_or_else(|| work_title.to_string());
        let mut quiet = self.parts.clone();
        quiet.remove("say");
        let spoken = crate::bus::cards::speech(&title, &Value::Object(quiet));
        let mut words = vec![title];
        words.extend(self.words);
        let words: String = words.join("\n").chars().take(WORDS_MAX).collect();
        WorkCard {
            title: self.title,
            parts: Value::Object(self.parts),
            spoken,
            words,
            replied: None,
            answered: false,
            at,
            view: None,
        }
    }
}

/// A text of the format: trimmed, at most `max` characters; a number is taken as its text. None: empty.
fn text_of(value: &Value, at: &str, max: usize) -> Result<Option<String>, String> {
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        Value::Null => return Ok(None),
        _ => return Err(crate::tr!(own_agent::at_string, at = at)),
    };
    if text.chars().count() > max {
        return Err(crate::tr!(own_agent::at_up_to, at = at, max = max));
    }
    Ok(Some(text).filter(|text| !text.is_empty()))
}

/// A card's words with the built-in agent's paths named where the person has them (fix 17 of
/// docs/plans/continuous-talk-b9-fixes.md, `agent_media::person_paths`): every text but a picture's, a file's path and
/// a link, which the card takes from the machine's place or the web.
pub fn words_with_paths(args: &Map<String, Value>, home: &str) -> Map<String, Value> {
    const KEPT: [&str; 3] = ["picture", "path", "link"];
    fn shown(value: &Value, home: &str) -> Value {
        match value {
            Value::String(text) => Value::String(super::agent_media::person_paths(text, home)),
            Value::Array(items) => Value::Array(items.iter().map(|item| shown(item, home)).collect()),
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(name, value)| {
                        let value = if KEPT.contains(&name.as_str()) { value.clone() } else { shown(value, home) };
                        (name.clone(), value)
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    match shown(&Value::Object(args.clone()), home) {
        Value::Object(fields) => fields,
        _ => args.clone(),
    }
}

/// A server's window at a work (agent_servers.rs): the card is the window, its title the server and the tool, and
/// the tool's words go with it for the search and for after the window is gone.
pub fn of_view(title: &str, view: &str, text: &str, at: u64) -> WorkCard {
    let words: String = format!("{title}\n{text}").chars().take(WORDS_MAX).collect();
    WorkCard {
        title: Some(title.to_string()),
        parts: json!({}),
        spoken: String::new(),
        words,
        replied: None,
        answered: false,
        at,
        view: Some(view.to_string()),
    }
}

/// A text that must be there.
fn needed(value: Option<&Value>, at: &str, max: usize) -> Result<String, String> {
    text_of(value.unwrap_or(&Value::Null), at, max)?.ok_or_else(|| crate::tr!(own_agent::at_text_is, at = at))
}

/// A link: `https://` only, one line.
fn link_of(value: &Value, at: &str) -> Result<Option<String>, String> {
    let Some(link) = text_of(value, at, LINK_MAX)? else { return Ok(None) };
    let fine = url::Url::parse(&link).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some());
    if !fine || link.chars().any(char::is_whitespace) {
        return Err(crate::tr!(own_agent::at_https_only, at = at));
    }
    Ok(Some(link))
}

/// A picture's or a file's place: an `https://` address, or the built-in agent's path in its shared folders.
fn source_of(value: &str, at: &str, own: bool) -> Result<Source, String> {
    let value = value.trim();
    if crate::talk::given::whole_id(value) {
        return Ok(Source::Given(value.to_string()));
    }
    if value.starts_with('/') {
        if !own {
            return Err(crate::tr!(own_agent::at_give_https, at = at));
        }
        if !value.starts_with(SHARED_ROOT) || value.split('/').any(|piece| piece == "..") {
            return Err(crate::tr!(own_agent::at_path_in, at = at, root = SHARED_ROOT));
        }
        return Ok(Source::Path(value.to_string()));
    }
    link_of(&Value::String(value.to_string()), at)?
        .map(Source::Address)
        .ok_or_else(|| crate::tr!(own_agent::at_https_only, at = at))
}

/// A button: its words, as a string or `{text}`.
fn button_of(value: &Value, at: &str) -> Result<Option<String>, String> {
    match value {
        Value::Object(fields) => text_of(fields.get("text").unwrap_or(&Value::Null), &format!("{at}.text"), BUTTON_MAX),
        other => text_of(other, at, BUTTON_MAX),
    }
}

/// The list of a field, at most `max`.
fn list_of<'a>(value: &'a Value, at: &str, max: usize) -> Result<&'a Vec<Value>, String> {
    match value.as_array() {
        Some(list) if !list.is_empty() && list.len() <= max => Ok(list),
        _ => Err(crate::tr!(own_agent::at_list_of, at = at, max = max)),
    }
}

/// The format checked and turned into parts; every problem in words for the agent, one line each
/// («items[2].link: только https://»). `own`: the built-in agent, which may name paths in its shared folders.
pub fn shape(args: &Map<String, Value>, own: bool) -> Result<Shaped, Vec<String>> {
    let mut problems: Vec<String> = Vec::new();
    let mut shaped = Shaped { title: None, parts: Map::new(), pictures: Vec::new(), file: None, words: Vec::new() };
    let mut shows = false;
    for (name, value) in args {
        match name.as_str() {
            "task" => {}
            "say" => match text_of(value, "say", SAY_MAX) {
                Ok(Some(say)) => {
                    shaped.words.push(say.clone());
                    shaped.parts.insert("say".into(), Value::String(say));
                }
                Ok(None) => {}
                Err(why) => problems.push(why),
            },
            "title" => match text_of(value, "title", TITLE_MAX) {
                Ok(title) => shaped.title = title,
                Err(why) => problems.push(why),
            },
            "items" => {
                shows = true;
                match list_of(value, "items", ITEMS_MAX) {
                    Ok(items) => {
                        let mut parts = Vec::new();
                        let mut pictures = Vec::new();
                        for (index, item) in items.iter().enumerate() {
                            match item_of(item, index, own) {
                                Ok((part, picture, words)) => {
                                    let link = part.get("link").and_then(Value::as_str).map(str::to_string);
                                    pictures.push((index, picture, link));
                                    shaped.words.push(words);
                                    parts.push(part);
                                }
                                Err(mut why) => problems.append(&mut why),
                            }
                        }
                        shaped.pictures = pictures_of(pictures);
                        shaped.parts.insert("items".into(), Value::Array(parts));
                    }
                    Err(why) => problems.push(why),
                }
            }
            "numbers" => {
                shows = true;
                match numbers_of(value) {
                    Ok((parts, words)) => {
                        shaped.parts.extend(parts);
                        shaped.words.push(words);
                    }
                    Err(mut why) => problems.append(&mut why),
                }
            }
            "trend" => {
                shows = true;
                match trend_of(value) {
                    Ok((part, drawn)) => {
                        shaped.parts.insert(part.into(), drawn);
                    }
                    Err(why) => problems.push(why),
                }
            }
            "file" => {
                shows = true;
                match file_of(value, own) {
                    Ok((source, title)) => {
                        shaped.words.push(title.clone().unwrap_or_else(|| source.name()));
                        shaped.file = Some((source, title));
                    }
                    Err(why) => problems.push(why),
                }
            }
            "parts" => {
                shows = true;
                match parts_of(value) {
                    Ok(parts) => {
                        shaped.words.push(crate::bus::cards::speech("", &Value::Object(parts.clone())));
                        for (part, drawn) in parts {
                            shaped.parts.entry(part).or_insert(drawn);
                        }
                    }
                    Err(mut why) => problems.append(&mut why),
                }
            }
            "buttons" => {
                shows = true;
                match list_of(value, "buttons", BUTTONS_MAX) {
                    Ok(buttons) => {
                        let mut parts = Vec::new();
                        for (index, button) in buttons.iter().enumerate() {
                            match button_of(button, &format!("buttons[{index}]")) {
                                Ok(Some(text)) => parts.push(reply_button(&text, json!({ "button": index }))),
                                Ok(None) => problems.push(crate::tr!(own_agent::buttons_index_text, index = index)),
                                Err(why) => problems.push(why),
                            }
                        }
                        shaped.parts.insert("buttons".into(), Value::Array(parts));
                    }
                    Err(why) => problems.push(why),
                }
            }
            other => problems.push(crate::tr!(own_agent::no_field_other, other = other, fields = FIELDS)),
        }
    }
    if !shows {
        problems.push(crate::tr!(own_agent::at_least_one));
    }
    if problems.is_empty() {
        Ok(shaped)
    } else {
        Err(problems)
    }
}

/// The pictures of the items, by their place: a given one as it is; with a link, the item's page, its own picture
/// first (`Source::Page`).
fn pictures_of(items: Vec<(usize, Option<Source>, Option<String>)>) -> Vec<(usize, Source)> {
    let card: Vec<String> =
        items.iter().filter(|(_, picture, _)| picture.is_none()).filter_map(|(_, _, link)| link.clone()).collect();
    items
        .into_iter()
        .filter_map(|(index, picture, link)| {
            let source = match (picture, link) {
                (given, Some(link)) => Source::Page(Page { given: given.map(Box::new), link, card: card.clone() }),
                (Some(given), None) => given,
                (None, None) => return None,
            };
            Some((index, source))
        })
        .collect()
}

/// Format 2: the kit's parts as they are, checked by the kit's rules; the problems one line each.
fn parts_of(value: &Value) -> Result<Map<String, Value>, Vec<String>> {
    let Some(parts) = value.as_object() else {
        return Err(vec![crate::tr!(own_agent::parts_is_object)]);
    };
    let mut problems: Vec<String> = Vec::new();
    for part in PARTS_BY_FORMAT_1.iter().filter(|part| parts.contains_key(**part)) {
        problems.push(crate::tr!(own_agent::parts_part_pictures, part = part));
    }
    let functions = crate::bus::cards::functions(value);
    if !functions.is_empty() {
        problems.push(crate::tr!(own_agent::parts_tap_does, functions = functions.join(", ")));
    }
    problems.extend(crate::bus::cards::check(value).into_iter().map(|problem| format!("parts: {problem}")));
    if problems.is_empty() {
        Ok(parts.clone())
    } else {
        Err(problems)
    }
}

/// The parts a card's format 2 named and the kit lacks: the caller writes each as `kit.missing`.
pub fn missing_parts(args: &Map<String, Value>) -> Vec<String> {
    args.get("parts").map(crate::bus::cards::missing).unwrap_or_default()
}

/// Each part a card named and the kit lacks, into the event log (rule 4, `kit.missing`): what the kit grows next is
/// read from there. `from`: whose card — `agent:<id>`, `thinking`, `server:<name>`.
pub fn note_missing(db: &crate::storage::Db, missing: &[String], from: &str, work: Option<&str>) {
    use crate::course::{self, kinds, Event, How};
    for part in missing.iter().take(8) {
        let mut event =
            Event::new(course::current().unwrap_or_default(), kinds::KIT_MISSING, course::DUOWAVE, How::Seen)
                .text(format!("{part}: {from}"))
                .data(json!({ "part": part, "from": from }));
        if let Some(work) = work {
            event = event.work(work.to_string());
        }
        db.course().write(event);
    }
}

/// A button whose tap is a reply with its own words (`reply`, client/mod.rs): `with` names it on the kept card, so
/// the words sent are read from the card, never from the tap.
fn reply_button(text: &str, with: Value) -> Value {
    json!({ "text": text, "tap": "reply", "with": with })
}

/// An item: its part, its picture still to take, its words for the search.
fn item_of(item: &Value, index: usize, own: bool) -> Result<(Value, Option<Source>, String), Vec<String>> {
    let at = |field: &str| format!("items[{index}].{field}");
    let Some(fields) = item.as_object() else {
        return Err(vec![crate::tr!(own_agent::items_index_object, index = index)]);
    };
    let mut problems = Vec::new();
    let mut part = Map::new();
    let mut picture = None;
    let mut words = Vec::new();
    match needed(fields.get("title"), &at("title"), TITLE_MAX) {
        Ok(title) => {
            words.push(title.clone());
            part.insert("title".into(), Value::String(title));
        }
        Err(why) => problems.push(why),
    }
    for (name, value) in fields {
        match name.as_str() {
            "title" => {}
            "sub" | "value" => {
                let max = if name == "sub" { SUB_MAX } else { VALUE_MAX };
                match text_of(value, &at(name), max) {
                    Ok(Some(text)) => {
                        words.push(text.clone());
                        part.insert(name.clone(), Value::String(text));
                    }
                    Ok(None) => {}
                    Err(why) => problems.push(why),
                }
            }
            "link" => match link_of(value, &at("link")) {
                Ok(Some(link)) => {
                    words.push(link.clone());
                    part.insert("link".into(), Value::String(link));
                }
                Ok(None) => {}
                Err(why) => problems.push(why),
            },
            "picture" => match value.as_str().map(str::trim).filter(|picture| !picture.is_empty()) {
                Some(found) => match source_of(found, &at("picture"), own) {
                    Ok(source) => picture = Some(source),
                    Err(why) => problems.push(why),
                },
                None if value.is_null() => {}
                None => problems.push(crate::tr!(own_agent::at_picture_s, at = at("picture"))),
            },
            "button" => match button_of(value, &at("button")) {
                Ok(Some(text)) => {
                    part.insert("button".into(), reply_button(&text, json!({ "item": index })));
                }
                Ok(None) => {}
                Err(why) => problems.push(why),
            },
            // The one taken of the list (docs/plans/projects-board.md, §8); the kit's check counts one.
            "picked" => match value {
                Value::Bool(true) => {
                    part.insert("picked".into(), Value::Bool(true));
                }
                Value::Bool(false) | Value::Null => {}
                _ => problems.push(crate::tr!(own_agent::at_true_or, at = at("picked"))),
            },
            other => problems.push(crate::tr!(own_agent::at_no_field, at = format!("items[{index}]"), other = other)),
        }
    }
    if problems.is_empty() {
        Ok((Value::Object(part), picture, words.join(" — ")))
    } else {
        Err(problems)
    }
}

/// Numbers: one is a big number with its caption and change, two to four are tiles.
fn numbers_of(value: &Value) -> Result<(Map<String, Value>, String), Vec<String>> {
    let numbers = list_of(value, "numbers", NUMBERS_MAX).map_err(|why| vec![why])?;
    let mut problems = Vec::new();
    let mut found: Vec<(String, String, Option<Value>)> = Vec::new();
    for (index, number) in numbers.iter().enumerate() {
        let at = |field: &str| format!("numbers[{index}].{field}");
        let label = needed(number.get("label"), &at("label"), LABEL_MAX);
        let shown = needed(number.get("value"), &at("value"), VALUE_MAX);
        let change = match number.get("change") {
            None | Some(Value::Null) => Ok(None),
            Some(change) => {
                let text = needed(change.get("text"), &at("change.text"), CHANGE_MAX);
                let tone = change.get("tone").and_then(Value::as_str).unwrap_or("flat");
                match (text, matches!(tone, "up" | "down" | "flat")) {
                    (Ok(text), true) => Ok(Some(json!({ "text": text, "tone": tone }))),
                    (Err(why), _) => Err(why),
                    (_, false) => Err(crate::tr!(own_agent::at_up_down, at = at("change.tone"))),
                }
            }
        };
        match (label, shown, change) {
            (Ok(label), Ok(shown), Ok(change)) => found.push((label, shown, change)),
            (label, shown, change) => problems.extend([label.err(), shown.err(), change.err()].into_iter().flatten()),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let words = found.iter().map(|(label, shown, _)| format!("{label}: {shown}")).collect::<Vec<_>>().join("; ");
    let mut parts = Map::new();
    if let [(label, shown, change)] = found.as_slice() {
        parts.insert("big".into(), Value::String(shown.clone()));
        parts.insert("cap".into(), Value::String(label.clone()));
        if let Some(change) = change {
            parts.insert("delta".into(), change.clone());
        }
    } else {
        let tiles = found.iter().map(|(label, shown, _)| json!({ "label": label, "value": shown })).collect();
        parts.insert("tiles".into(), Value::Array(tiles));
    }
    Ok((parts, words))
}

/// A trend: bars with labels and at most 12 points, else a line.
fn trend_of(value: &Value) -> Result<(&'static str, Value), String> {
    let points = value.get("points").and_then(Value::as_array);
    let points = match points {
        Some(points) if !points.is_empty() && points.len() <= TREND_MAX && points.iter().all(Value::is_number) => {
            points.clone()
        }
        _ => return Err(crate::tr!(own_agent::trend_points_1, max = TREND_MAX)),
    };
    let labels = match value.get("labels") {
        None | Some(Value::Null) => None,
        Some(labels) => {
            let fine = labels.as_array().filter(|labels| {
                labels.len() == points.len() && labels.iter().all(|label| text_of(label, "", LABEL_MAX).is_ok())
            });
            match fine {
                Some(labels) => Some(labels.iter().map(|label| Value::String(text_label(label))).collect::<Vec<_>>()),
                None => return Err(crate::tr!(own_agent::trend_labels_as)),
            }
        }
    };
    Ok(match labels {
        Some(labels) if points.len() <= BARS_MAX => ("bars", json!({ "points": points, "labels": labels })),
        _ => ("line", json!({ "points": points })),
    })
}

fn text_label(label: &Value) -> String {
    match label {
        Value::String(text) => text.trim().to_string(),
        other => other.to_string(),
    }
}

/// The file: `{path}` (the built-in agent) or `{url}`, with its title.
fn file_of(value: &Value, own: bool) -> Result<(Source, Option<String>), String> {
    let Some(fields) = value.as_object() else {
        return Err(crate::tr!(own_agent::file_object_with));
    };
    let title = text_of(fields.get("title").unwrap_or(&Value::Null), "file.title", TITLE_MAX)?;
    let path = fields.get("path").and_then(Value::as_str).map(str::trim).filter(|path| !path.is_empty());
    let address = fields.get("url").and_then(Value::as_str).map(str::trim).filter(|url| !url.is_empty());
    let source = match (path, address) {
        (Some(path), None) if !own && path.starts_with('/') => {
            // A far agent's file has no address yet: the card names it and says it stays with the agent.
            return Ok((Source::Path(path.to_string()), title));
        }
        (Some(path), None) => source_of(path, "file.path", own)?,
        (None, Some(address)) => source_of(address, "file.url", own)?,
        _ => return Err(crate::tr!(own_agent::file_one_of)),
    };
    Ok((source, title))
}

/// The words a button of an agent's card sends, read from the card kept, never from the tap: for the agent, and for
/// the person's line («Сеансы · «Тихий берег»»). `with`: `{item: n}` or `{button: n}`, as `reply_button` set it.
pub fn reply_of(parts: &Value, with: Option<&Value>) -> Option<(String, String)> {
    let with = with?;
    if let Some(index) = with.get("item").and_then(Value::as_u64) {
        let item = parts.get("items")?.get(usize::try_from(index).ok()?)?;
        let button = item.get("button")?.get("text")?.as_str()?;
        let title = item.get("title")?.as_str()?;
        let said = crate::tr!(own_agent::person_tapped_button, button = button, item = title);
        return Some((said, format!("{button} · «{title}»")));
    }
    let index = with.get("button").and_then(Value::as_u64)?;
    let button = parts.get("buttons")?.get(usize::try_from(index).ok()?)?.get("text")?.as_str()?;
    Some((crate::tr!(own_agent::person_tapped_button_2, button = button), button.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    fn films() -> Map<String, Value> {
        args(json!({
            "task": "dw-1a2b3c4d",
            "say": "Нашёл три фильма. Выше всех оценки у «Тихого берега».",
            "items": [
                { "title": "Тихий берег", "sub": "драма · 1 ч 52 мин", "value": 8.1,
                  "picture": "https://example.com/poster.jpg", "link": "https://example.com/film/1",
                  "button": "Сеансы" },
                { "title": "Звёздный почтальон", "value": "7,6", "button": { "text": "Сеансы" } },
                { "title": "Последний рейс" }
            ]
        }))
    }

    #[test]
    fn things_found_become_items_with_replies_and_their_pictures_wait_to_be_taken() {
        let shaped = shape(&films(), false).expect("a good card");
        let items = shaped.parts["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["value"], "8.1", "a number is taken as its text");
        assert_eq!(items[0]["button"], json!({ "text": "Сеансы", "tap": "reply", "with": { "item": 0 } }));
        assert_eq!(items[1]["button"]["with"], json!({ "item": 1 }), "a button may come as an object with its text");
        assert!(items[0].get("picture").is_none(), "a picture shows only once it is taken");
        let given = Source::Address("https://example.com/poster.jpg".into());
        let page = Page { given: Some(Box::new(given)), link: "https://example.com/film/1".into(), card: Vec::new() };
        assert_eq!(shaped.pictures, vec![(0, Source::Page(page))], "its own picture first, its page if it fails");
        assert_eq!(shaped.pictures[0].1.as_str(), "https://example.com/poster.jpg");
        assert!(shaped.words.iter().any(|words| words.contains("https://example.com/film/1")), "links for the search");
        let mut shaped = shaped;
        shaped.put_picture(0, &Taken { address: "files/work/7/poster.jpg".into(), size: None, mark: false });
        assert_eq!(shaped.parts["items"][0]["picture"], json!({ "address": "files/work/7/poster.jpg" }));
    }

    /// An item with a link and no picture gets its page's (link_pictures.rs); the card's pages go together; a site's
    /// icon is the item's `mark`, which the kit draws.
    /// A thing without its own picture, after the pictures are taken: a site's mark is not one.
    #[test]
    fn a_thing_without_its_own_picture_is_counted() {
        let card = args(json!({ "task": "t", "items": [
            { "title": "Свой", "link": "https://site.test/film/1" },
            { "title": "Знак", "link": "https://site.test/film/2" },
            { "title": "Ничего" }
        ] }));
        let mut shaped = shape(&card, false).unwrap();
        assert_eq!(shaped.unpictured(), 3);
        shaped.put_picture(0, &Taken { address: "files/work/7/p.png".into(), size: None, mark: false });
        shaped.put_picture(1, &Taken { address: "files/work/7/cat.png".into(), size: None, mark: true });
        assert_eq!(shaped.unpictured(), 2);
        assert_eq!(shape(&args(json!({ "task": "t", "buttons": ["Да", "Нет"] })), false).unwrap().unpictured(), 0);
    }

    #[test]
    fn a_link_without_a_picture_names_its_page_and_a_sites_icon_is_a_mark() {
        let card = args(json!({ "task": "t", "items": [
            { "title": "Чайник", "link": "https://shop.test/kettle" },
            { "title": "Тостер", "picture": "https://cdn.test/toaster.jpg" },
            { "title": "Миксер", "link": "https://shop.test/mixer" },
            { "title": "Плита" }
        ] }));
        let mut shaped = shape(&card, false).unwrap();
        let card = vec!["https://shop.test/kettle".to_string(), "https://shop.test/mixer".to_string()];
        let page = |link: &str| Source::Page(Page { given: None, link: link.into(), card: card.clone() });
        assert_eq!(
            shaped.pictures,
            vec![
                (0, page("https://shop.test/kettle")),
                (1, Source::Address("https://cdn.test/toaster.jpg".into())),
                (2, page("https://shop.test/mixer")),
            ],
            "an item with no link and no picture has none to take"
        );
        shaped.put_picture(0, &Taken { address: "files/work/7/kettle.jpg".into(), size: Some(9), mark: false });
        shaped.put_picture(2, &Taken { address: "files/work/7/icon.png".into(), size: Some(9), mark: true });
        assert_eq!(shaped.parts["items"][0]["picture"], json!({ "address": "files/work/7/kettle.jpg" }));
        assert_eq!(shaped.parts["items"][2]["mark"], json!({ "address": "files/work/7/icon.png" }));
        assert!(shaped.parts["items"][2].get("picture").is_none(), "an icon is no poster");
        assert!(shaped.parts["items"][1].get("picture").is_none(), "not taken, left out: the card still shows");
        assert!(crate::bus::cards::check(&Value::Object(shaped.parts)).is_empty());
    }

    #[test]
    fn a_wrong_card_comes_back_with_its_problems_one_line_each() {
        let wrong = args(json!({
            "task": "dw-1",
            "items": [
                { "title": "A", "link": "http://example.com" },
                { "sub": "no title" },
                { "title": "C", "picture": "/home/user/x.jpg", "colour": "red" }
            ],
            "buttons": [{ "text": "1" }, { "text": "2" }, { "text": "3" }, { "text": "4" }],
            "layout": "grid"
        }));
        let problems = shape(&wrong, false).expect_err("refused");
        let has = |needle: &str| problems.iter().any(|problem| problem.contains(needle));
        assert!(has("items[0].link"), "{problems:?}");
        assert!(has("items[1].title"), "{problems:?}");
        assert!(has("items[2].picture"), "a far agent's path is refused: {problems:?}");
        assert!(has("«colour»") && has("«layout»"), "{problems:?}");
        assert!(has("buttons"), "{problems:?}");
        assert!(shape(&args(json!({ "task": "dw-1", "say": "Привет" })), false).is_err(), "a card shows something");
    }

    /// Fix 17 of the Б9 recheck: a card's words name the person's path; its picture and file keep the machine's.
    #[test]
    fn a_cards_words_name_the_persons_paths_and_its_files_the_machines() {
        let given = args(json!({
            "task": "dw-1",
            "say": "Список в /opt/data/DuoWave/Projects/подарки/идеи.md",
            "items": [{ "title": "Идеи", "sub": "/opt/data/DuoWave/Agent/идеи.md",
                "picture": "/opt/data/DuoWave/Agent/a.png", "link": "https://example.com/opt/data/DuoWave/Agent" }],
            "file": { "path": "/opt/data/DuoWave/Projects/подарки/идеи.md", "title": "Идеи" }
        }));
        let shown = words_with_paths(&given, "~/DuoWave");
        assert_eq!(shown["say"], "Список в ~/DuoWave/Projects/подарки/идеи.md");
        assert_eq!(shown["items"][0]["sub"], "~/DuoWave/Agent/идеи.md");
        assert_eq!(shown["items"][0]["picture"], "/opt/data/DuoWave/Agent/a.png");
        assert_eq!(shown["items"][0]["link"], "https://example.com/opt/data/DuoWave/Agent");
        assert_eq!(shown["file"]["path"], "/opt/data/DuoWave/Projects/подарки/идеи.md");
        let shaped = shape(&shown, true).unwrap();
        assert!(
            matches!(shaped.file, Some((Source::Path(ref path), _)) if path.starts_with("/opt/data/")),
            "the card takes the file"
        );
    }

    #[test]
    fn one_number_is_big_and_several_are_tiles_and_a_short_labelled_trend_is_bars() {
        let one = shape(
            &args(json!({ "task": "t", "numbers": [{ "label": "Потрачено", "value": "12 400 ₽",
                "change": { "text": "−8% к прошлому", "tone": "down" } }] })),
            false,
        )
        .unwrap();
        assert_eq!((one.parts["big"].as_str(), one.parts["cap"].as_str()), (Some("12 400 ₽"), Some("Потрачено")));
        assert_eq!(one.parts["delta"]["tone"], "down");
        let two = shape(
            &args(
                json!({ "task": "t", "numbers": [{ "label": "Доход", "value": 1 }, { "label": "Расход", "value": 2 }],
                "trend": { "points": [1, 2, 3], "labels": ["пн", "вт", "ср"] } }),
            ),
            false,
        )
        .unwrap();
        assert_eq!(two.parts["tiles"].as_array().map(Vec::len), Some(2));
        assert!(two.parts.get("big").is_none());
        assert_eq!(two.parts["bars"]["labels"], json!(["пн", "вт", "ср"]));
        let long = shape(&args(json!({ "task": "t", "trend": { "points": (0..30).collect::<Vec<i32>>() } })), false);
        assert!(long.unwrap().parts.contains_key("line"));
    }

    #[test]
    fn only_the_built_in_agent_names_paths_and_only_in_its_shared_folders() {
        let own_file =
            args(json!({ "task": "t", "file": { "path": "/opt/data/DuoWave/Agent/films.pdf", "title": "Фильмы" } }));
        let shaped = shape(&own_file, true).unwrap();
        assert_eq!(
            shaped.file,
            Some((Source::Path("/opt/data/DuoWave/Agent/films.pdf".into()), Some("Фильмы".into())))
        );
        let outside = args(json!({ "task": "t", "file": { "path": "/etc/passwd" } }));
        assert!(shape(&outside, true).is_err());
        let climbing = args(json!({ "task": "t", "file": { "path": "/opt/data/DuoWave/../secrets" } }));
        assert!(shape(&climbing, true).is_err());
        // A far agent's file has no address: the card still comes, and names it.
        let far = shape(&args(json!({ "task": "t", "file": { "path": "/tmp/report.pdf" } })), false).unwrap();
        assert_eq!(far.file.as_ref().map(|(source, _)| source.name()), Some("report.pdf".into()));
        assert!(shape(&args(json!({ "task": "t", "file": { "url": "ftp://x/y" } })), false).is_err());
    }

    /// docs/plans/landing-chat-tasks.md §4.3: format 2 gives the kit's parts as they are, checked by the kit's rules;
    /// no tap of an app's function, no picture by name, and a part the kit lacks is refused and named for `kit.missing`.
    #[test]
    fn the_kits_parts_come_as_they_are_and_what_needs_an_app_or_a_folder_is_refused() {
        let card = args(json!({ "task": "dw-1", "say": "Плюс семь.", "parts": {
            "big": "+7°", "cap": "Москва", "tiles": [{ "label": "Чт", "value": "+9°" }] } }));
        let shaped = shape(&card, false).unwrap();
        assert_eq!(shaped.parts["big"], "+7°");
        assert_eq!(shaped.parts["tiles"][0]["value"], "+9°");
        assert!(crate::bus::cards::check(&Value::Object(shaped.parts)).is_empty());

        let wrong = args(json!({ "task": "dw-1", "parts": {
            "big": "1", "buttons": [{ "text": "Ещё", "tap": "more" }], "picture": { "name": "a.jpg" }, "sparkle": 1 } }));
        let problems = shape(&wrong, false).unwrap_err().join("\n");
        for named in ["parts.picture", "more", "sparkle"] {
            assert!(problems.contains(named), "{problems}");
        }
        assert_eq!(missing_parts(&wrong), ["sparkle"]);
        assert!(shape(&args(json!({ "parts": [1] })), false).is_err(), "parts is an object");
    }

    #[test]
    fn a_reply_reads_its_words_from_the_card_kept() {
        let mut shaped = shape(&films(), false).unwrap();
        shaped.parts.insert("buttons".into(), json!([reply_button("Ещё", json!({ "button": 0 }))]));
        let card = shaped.kept("Найти фильмы на вечер", 5);
        assert_eq!(card.say(), Some("Нашёл три фильма. Выше всех оценки у «Тихого берега»."));
        assert!(card.spoken.contains("Тихий берег") || card.spoken.contains("Найти фильмы"), "{}", card.spoken);
        assert!(card.words.contains("Звёздный почтальон"));
        let (said, shown) = reply_of(&card.parts, Some(&json!({ "item": 0 }))).unwrap();
        assert!(said.contains("Сеансы") && said.contains("Тихий берег"), "{said}");
        assert_eq!(shown, "Сеансы · «Тихий берег»");
        assert_eq!(reply_of(&card.parts, Some(&json!({ "button": 0 }))).map(|(_, shown)| shown), Some("Ещё".into()));
        assert_eq!(reply_of(&card.parts, Some(&json!({ "item": 2 }))), None, "an item without a button sends nothing");
        assert_eq!(reply_of(&card.parts, Some(&json!({ "item": 9 }))), None);
        assert_eq!(reply_of(&card.parts, None), None);
    }

    #[test]
    fn the_shared_root_is_where_the_media_takes_paths_from() {
        assert_eq!(SHARED_ROOT, format!("{}/", super::super::agent_media::MACHINE_HOME));
    }
}
