//! The sheet before an action, built (docs/plans/landing-chat-tasks.md §5): the agent's part — what it wants, an icon,
//! a peek in `show_card`'s format, the total, what it is paid from — and the hub's own — the head «{кто} хочет …», the
//! facts, the yes. The agent's words are an agent's words: plain text, cut, never read by the face as instructions.
//! When the agent sent nothing, the hub fills the sheet from what it knows (decision 2B).
//!
//! The doors: the reserved argument `sheet` of an outward tool of the home line, the argument `sheet` of `ask_yes_no`
//! and `ask_choice`, and the built-in box's command (no agent part: the command itself, in mono).

use serde_json::{json, Map, Value};

use super::agent_cards;

/// A sheet at most, in bytes, beside the command it shows; past it the peek goes, then the facts are cut.
pub const SHEET_MAX: usize = 3 * 1024;
/// The peek at most, in bytes: drawn at the inline size.
const PEEK_MAX: usize = 2 * 1024;
const WANTS_MAX: usize = 48;
const LABEL_MAX: usize = 60;
const SUM_MAX: usize = 24;
const FROM_MAX: usize = 60;
const FACTS_MAX: usize = 8;
const FACT_MAX: usize = 80;
/// A command at most, in characters. A longer one is cut where the person sees it, and a fact says how much is shown.
const CODE_MAX: usize = 20_000;
/// The icons the kit draws; none: by the gate.
pub const ICONS: &[&str] = &["ticket", "cart", "trip", "file", "letter", "command"];

/// The reserved argument an outward tool's call carries its sheet in, as `task`.
pub const ARGUMENT: &str = "sheet";

/// What the button does on the tap: lets a step through, or opens a thing. Never the agent's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yes {
    Allow,
    Open,
}

impl Yes {
    fn as_str(self) -> &'static str {
        match self {
            Yes::Allow => "allow",
            Yes::Open => "open",
        }
    }
}

/// The hub's part of a sheet.
#[derive(Debug, Clone)]
pub struct Hub {
    /// «Кто» of the head: the character's name for the box and the simple agent, the agent's own for a linked one.
    pub who: String,
    /// What is wanted when the agent did not say: «воспользоваться «Радио»: …» (`Named::wants`).
    pub wants: String,
    /// The peek when the agent sent none: the call's arguments as rows.
    pub peek: Option<Value>,
    /// A command, shown in mono (the box).
    pub code: Option<String>,
    pub icon: Option<&'static str>,
    pub facts: Vec<(String, String)>,
    pub yes: Yes,
    /// «Всегда можно» is offered: an outward tool only.
    pub always: bool,
}

impl Hub {
    /// Before a command of an agent that sent no part of its own: the command in mono, and why it asks among the facts
    /// (the hand check of 23.12: «script execution via -e/-c flag» stood in the command's place, and a person was to
    /// allow what they did not see). `agent`: its name, when it has one of its own; «Агент: Агент» is no fact.
    pub fn command(who: String, agent: Option<String>, command: String, why: Option<String>) -> Hub {
        let label = crate::tr!(works::agent);
        let named = agent.filter(|agent| *agent != label).map(|agent| (label, agent));
        let why = why.map(|why| (crate::tr!(own_agent::why_it_asks), why));
        Hub {
            who,
            wants: crate::tr!(works::run_command),
            peek: None,
            code: Some(command),
            icon: Some("command"),
            facts: named.into_iter().chain(why).collect(),
            yes: Yes::Allow,
            always: false,
        }
    }
}

/// The agent's part of a sheet, as a tool's description asks for it: a line for the schema.
pub fn schema() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    // The person reads it: in their language. The household's is said here, so every agent's tool says it the same way
    // (the hand check of 11.12, S1: with no words of the agent's the sheet named the app alone).
    let language = crate::locale::text::household_now().unwrap_or_else(|| crate::locale::SOURCE.to_string());
    let wants = format!(
        "What you want to do, after «… хочет», for the person to read: in their language (the household's: \
{language}), up to 48 characters, e.g. «оплатить два места». Give it on every step that asks first: without it the \
person sees only the app's or the server's name."
    );
    json!({ "type": "object", "description": "What the person sees before they allow this step: what you want to do, \
what it costs, in their language. DuoWave adds what it knows itself and the button.", "properties": {
        "wants": text(&wants),
        "icon": { "type": "string", "enum": ICONS },
        "peek": { "type": "object", "description": "A small card in show_card's format: items, numbers, trend." },
        "total": { "type": "object", "description": "Only when money is paid; leave it out when it is free.",
            "properties": { "label": text("«Два места, сегодня»."), "sum": text("«24 $».") } },
        "from": text("What it is paid from, when the shop's page showed it: «Карта •••• 4821».") } })
}

/// The sheet: the agent's part checked and cut, the hub's added. Never over `SHEET_MAX`.
pub fn build(agent: Option<&Value>, hub: Hub) -> Value {
    let part = agent.and_then(Value::as_object);
    let text = |key: &str, max: usize| -> Option<String> {
        let text = part?.get(key)?.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then(|| text.chars().take(max).collect())
    };
    let wants = text("wants", WANTS_MAX).unwrap_or_else(|| hub.wants.clone());
    let head = crate::tr!(own_agent::who_wants_to, who = &hub.who, wants = &wants);
    let mut sheet = Map::new();
    sheet.insert("head".into(), Value::String(head));
    sheet.insert("wants".into(), Value::String(wants));
    let icon = part
        .and_then(|part| part.get("icon"))
        .and_then(Value::as_str)
        .and_then(|icon| ICONS.iter().find(|known| **known == icon).copied())
        .or(hub.icon);
    if let Some(icon) = icon {
        sheet.insert("icon".into(), Value::String(icon.into()));
    }
    let peek = part.and_then(|part| part.get("peek")).and_then(peek_of).or_else(|| hub.peek.clone());
    if let Some(peek) = peek.filter(|peek| peek.to_string().len() <= PEEK_MAX) {
        sheet.insert("peek".into(), peek);
    }
    let command = hub.code.as_deref().map(|code| (code, code.chars().count()));
    let total = part.and_then(|part| part.get("total")).and_then(Value::as_object).and_then(|total| {
        let cut = |key: &str, max: usize| -> Option<String> {
            let text = total.get(key)?.as_str()?.trim();
            (!text.is_empty()).then(|| text.chars().take(max).collect())
        };
        // «Free» for a sum is no payment, and nothing to say or show; a zero is shown as it is.
        let sum =
            cut("sum", SUM_MAX).filter(|sum| sum.chars().any(char::is_numeric) || !crate::talk::gates::free(sum))?;
        Some(json!({ "label": cut("label", LABEL_MAX).unwrap_or_default(), "sum": sum }))
    });
    if let Some(total) = total {
        sheet.insert("total".into(), total);
    }
    if let Some(from) = text("from", FROM_MAX) {
        sheet.insert("from".into(), Value::String(from));
    }
    sheet.insert("yes".into(), Value::String(hub.yes.as_str().into()));
    let beginning = command.filter(|(_, whole)| *whole > CODE_MAX).map(|(_, whole)| {
        (crate::tr!(own_agent::command), crate::tr!(own_agent::shown_part, shown = CODE_MAX, whole = whole))
    });
    let facts: Vec<Value> = beginning
        .iter()
        .chain(&hub.facts)
        .take(FACTS_MAX)
        .map(|(name, value)| json!([cut(name, FACT_MAX), cut(value, FACT_MAX)]))
        .collect();
    sheet.insert("facts".into(), Value::Array(facts));
    if hub.always {
        sheet.insert("always".into(), Value::Bool(true));
    }
    let mut sheet = Value::Object(sheet);
    if sheet.to_string().len() > SHEET_MAX {
        if let Some(fields) = sheet.as_object_mut() {
            fields.remove("peek");
        }
    }
    while sheet.to_string().len() > SHEET_MAX {
        let Some(facts) = sheet.get_mut("facts").and_then(Value::as_array_mut) else { break };
        if facts.pop().is_none() {
            break;
        }
    }
    if let Some((code, whole)) = command {
        let shown: String = code.chars().take(CODE_MAX).collect();
        sheet["code"] = Value::String(if whole > CODE_MAX { format!("{shown}\n…") } else { shown });
        // The end of it is on no screen: only the window allows it, under the fact that says so (talk/allow.rs).
        if whole > CODE_MAX {
            sheet["cut"] = Value::Bool(true);
        }
    }
    sheet
}

/// The agent's peek in `show_card`'s format (or the kit's parts), turned into parts: no pictures and no file (a sheet
/// takes nothing into a folder), no buttons. None: nothing that shows, or a peek that breaks the rules.
fn peek_of(peek: &Value) -> Option<Value> {
    let mut given = peek.as_object()?.clone();
    for field in ["task", "buttons", "file", "say", "title"] {
        given.remove(field);
    }
    let shaped = agent_cards::shape(&given, false).ok()?;
    let mut parts = shaped.parts;
    if let Some(Value::Array(items)) = parts.get_mut("items") {
        for item in items.iter_mut().filter_map(Value::as_object_mut) {
            item.remove("picture");
            item.remove("button");
        }
    }
    let parts = Value::Object(parts);
    crate::bus::cards::check(&parts).is_empty().then_some(parts)
}

/// How a step is named to the person (the hand check of 11.12, S1: a sheet read «вызвать «radio_play» у
/// «p-a2fd1d7eb8a4»», and then a tool's description written for the model): only words written for people — whose
/// it is (an app's title in the household's language, from its manifest's `locales`; a server's title), the action's
/// title and the fields' titles where the maker gave them (an app's `title` and `locales.<code>.tools`, an MCP tool's
/// `title`, an input schema's `title`). A description is the model's and is never shown; a field with no title of its
/// own shows its value alone, when the value is words. The frame around them is the hub's, from the catalogs.
pub struct Named<'a> {
    pub owner: &'a str,
    /// An app's (its manifest's title), not a server's.
    pub app: bool,
    /// The action's title for people. None: the head names only whose the step is.
    pub action: Option<&'a str>,
    /// The fields' titles for people, by key.
    pub labels: &'a std::collections::BTreeMap<String, String>,
}

/// The most of a step's action and of a field's label, in characters.
const ACTION_MAX: usize = 80;
const ROW_LABEL_MAX: usize = 40;

impl Named<'_> {
    /// The action's title, cut; None when the maker gave none.
    pub fn action(&self) -> Option<String> {
        self.action.map(str::trim).filter(|action| !action.is_empty()).map(|action| shortened(action, ACTION_MAX))
    }

    /// What the sheet's head says is wanted when the agent did not say: «воспользоваться «Радио»: Включить станцию»,
    /// or «воспользоваться «Радио»» with no title for the action.
    pub fn wants(&self) -> String {
        match self.action() {
            Some(action) => crate::tr!(own_agent::use_owner_action, owner = self.owner, action = &action),
            None => crate::tr!(own_agent::use_owner, owner = self.owner),
        }
    }

    /// The hub's first facts: whose the step is and, when it has a title, what it does.
    pub fn facts(&self) -> Vec<(String, String)> {
        let whose = if self.app { crate::tr!(own_agent::app) } else { crate::tr!(own_agent::server) };
        let mut facts = vec![(whose, self.owner.to_string())];
        if let Some(action) = self.action() {
            facts.push((crate::tr!(own_agent::action), action));
        }
        facts
    }

    /// A field's title for people; None — none was given, and the key is never shown in its place.
    pub fn label(&self, key: &str) -> Option<String> {
        self.labels.get(key).map(|label| label.trim()).filter(|label| !label.is_empty()).map(str::to_string)
    }

    /// The call as one line for a person (the phone's «Разрешить?» while the voice is quiet): what is wanted, then the
    /// values, each with its title when it has one.
    pub fn request(&self, arguments: &Map<String, Value>) -> String {
        let fields: Vec<String> = arguments
            .iter()
            .map(|(key, value)| {
                let value = shortened(&text_of(value), FACT_MAX);
                match self.label(key) {
                    Some(label) => format!("{label}: {value}"),
                    None => value,
                }
            })
            .collect();
        let wants = self.wants();
        let line = if fields.is_empty() { wants } else { format!("{wants} ({})", fields.join(", ")) };
        line.chars().take(300).collect()
    }

    /// The call's arguments as the peek's rows, when the agent sent no sheet: a field a row, at most eight — its title
    /// and its value, or its value alone when it says something by itself. A bare number or «true» says nothing without
    /// its key (the hand check of 23.12: a question about a search showed «8»): it stands in `arguments` with the rest.
    pub fn rows(&self, arguments: &Map<String, Value>) -> Option<Value> {
        let rows: Vec<Value> = arguments
            .iter()
            .filter_map(|(key, value)| match self.label(key) {
                Some(label) => Some(json!({
                    "text": shortened(&label, ROW_LABEL_MAX),
                    "value": cut(&text_of(value), FACT_MAX),
                })),
                None => words_of(value).map(|words| json!({ "text": cut(&words, FACT_MAX) })),
            })
            .take(FACTS_MAX)
            .collect();
        (!rows.is_empty()).then(|| json!({ "rows": rows }))
    }

    /// The call's arguments as the hub's facts: a titled field a fact; the values with no title together, under the
    /// hub's «Данные».
    pub fn arguments(&self, arguments: &Map<String, Value>) -> Vec<(String, String)> {
        let mut facts = Vec::new();
        let mut bare = Vec::new();
        for (key, value) in arguments {
            match self.label(key) {
                Some(label) => facts.push((label, text_of(value))),
                None => bare.push(text_of(value)),
            }
        }
        if !bare.is_empty() {
            facts.push((crate::tr!(own_agent::data), bare.join(" · ")));
        }
        facts
    }
}

/// The titles of an input schema's fields (`properties.<key>.title`): what a server or DuoWave wrote for people.
pub fn schema_labels(schema: &Value) -> std::collections::BTreeMap<String, String> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|fields| {
            fields
                .iter()
                .filter_map(|(key, field)| {
                    let title = field.get("title").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())?;
                    Some((key.clone(), title.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A value that says something with no name beside it: a text, or a list of texts.
fn words_of(value: &Value) -> Option<String> {
    let words = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Array(each) => each.iter().map(Value::as_str).collect::<Option<Vec<_>>>()?.join(", "),
        _ => return None,
    };
    (!words.is_empty()).then_some(words)
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A text cut to `max` characters with «…» when it was longer.
fn shortened(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

fn cut(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub() -> Hub {
        let labels = std::collections::BTreeMap::from([("order".to_string(), "Заказ".to_string())]);
        let named =
            Named { owner: "Кино", app: false, action: Some("Оплатить заказ"), labels: &labels };
        let arguments = json!({ "order": "A-4471", "amount": 24 });
        Hub {
            who: "ДиВи".into(),
            wants: named.wants(),
            peek: named.rows(arguments.as_object().unwrap()),
            code: None,
            icon: None,
            facts: named.facts(),
            yes: Yes::Allow,
            always: true,
        }
    }

    #[test]
    fn the_agents_part_is_cut_and_the_hub_sets_the_head_the_facts_and_the_yes() {
        let agent = json!({
            "wants": "оплатить два места",
            "icon": "ticket",
            "peek": { "items": [{ "title": "Тихий берег", "sub": "сегодня в 19:30",
                "picture": "https://example.com/poster.jpg", "button": "Сеансы" }] },
            "total": { "label": "Два места, сегодня", "sum": "24 $" },
            "from": "Карта •••• 4821",
            "yes": "pay",
            "facts": [["подделка", "да"]]
        });
        let sheet = build(Some(&agent), hub());
        assert_eq!(sheet["head"], "ДиВи хочет оплатить два места");
        assert_eq!((sheet["icon"].as_str(), sheet["yes"].as_str()), (Some("ticket"), Some("allow")));
        assert_eq!(sheet["total"], json!({ "label": "Два места, сегодня", "sum": "24 $" }));
        assert_eq!(sheet["facts"], json!([["Сервер", "Кино"], ["Действие", "Оплатить заказ"]]), "the hub's facts");
        let item = &sheet["peek"]["items"][0];
        assert!(item.get("picture").is_none() && item.get("button").is_none(), "{item}");
        assert_eq!(sheet["always"], true);
    }

    #[test]
    fn with_nothing_from_the_agent_the_hub_fills_the_sheet_and_it_stays_small() {
        let sheet = build(None, hub());
        assert_eq!(sheet["head"], "ДиВи хочет воспользоваться «Кино»: Оплатить заказ");
        let rows = json!([{ "text": "Заказ", "value": "A-4471" }]);
        assert_eq!(sheet["peek"]["rows"], rows, "its title; a bare number with no title says nothing here");
        assert!(sheet.get("total").is_none() && sheet.get("icon").is_none());
        let of = |sum: &str| build(Some(&json!({ "total": { "sum": sum } })), hub()).get("total").is_some();
        assert!(!of("Бесплатно") && of("0 $") && of("две тысячи"), "free is no sum");
        let long = json!({ "wants": "x".repeat(500), "icon": "rocket", "total": { "sum": "" } });
        let mut big = hub();
        big.facts = (0..20).map(|n| (format!("f{n}"), "y".repeat(300))).collect();
        let sheet = build(Some(&long), big);
        assert_eq!(sheet["wants"].as_str().map(|wants| wants.chars().count()), Some(48));
        assert!(sheet.get("icon").is_none() && sheet.get("total").is_none(), "{sheet}");
        assert!(sheet.to_string().len() <= SHEET_MAX);
        assert!(sheet["facts"].as_array().unwrap().len() <= 8);
    }

    /// A command is shown whole; one past the limit is cut where the person sees it, and the first fact says so.
    #[test]
    fn a_long_command_says_that_it_is_cut() {
        let asks = |code: String| build(None, Hub { code: Some(code), ..hub() });
        assert_eq!(asks("rm -rf build".into())["code"], "rm -rf build");
        let long = asks("я".repeat(25_321));
        let shown = long["code"].as_str().unwrap();
        assert!(shown.ends_with("\n…") && shown.chars().count() == CODE_MAX + 2);
        assert_eq!(long["facts"][0], json!(["Команда", "начало, 20000 из 25321 знаков"]));
        assert_eq!(long["facts"][1], json!(["Сервер", "Кино"]), "the hub's own stay");
    }

    /// A step is named to the person only in words written for people: whose it is and its action's title; with no
    /// title, the head names whose it is alone; a field shows its title and value, or its value alone — never its key.
    #[test]
    fn a_step_is_named_only_in_words_for_people() {
        let labels = std::collections::BTreeMap::from([("query".to_string(), "Что искать".to_string())]);
        let radio = Named { owner: "Радио", app: true, action: None, labels: &labels };
        assert_eq!(radio.wants(), "воспользоваться «Радио»");
        assert_eq!(radio.facts(), [("Приложение".to_string(), "Радио".to_string())]);
        let arguments = json!({ "station": "Маяк", "query": "джаз" });
        let arguments = arguments.as_object().unwrap();
        assert_eq!(
            radio.rows(arguments).unwrap()["rows"],
            json!([{ "text": "Что искать", "value": "джаз" }, { "text": "Маяк" }])
        );
        assert_eq!(
            radio.arguments(arguments),
            [("Что искать".to_string(), "джаз".to_string()), ("Данные".to_string(), "Маяк".to_string())]
        );
        assert_eq!(radio.request(arguments), "воспользоваться «Радио» (Что искать: джаз, Маяк)");
        // A number, a flag and an empty text are no words: the peek leaves them to «Данные».
        let bare = json!({ "limit": 8, "deep": true, "tags": ["джаз", "блюз"], "note": " " });
        let bare = bare.as_object().unwrap();
        assert_eq!(radio.rows(bare).unwrap()["rows"], json!([{ "text": "джаз, блюз" }]));
        assert!(radio.arguments(bare)[0].1.contains('8'), "{:?}", radio.arguments(bare));
        assert_eq!(radio.rows(json!({ "limit": 8 }).as_object().unwrap()), None);
        let titled = Named { action: Some("Включить станцию"), ..radio };
        assert_eq!(titled.wants(), "воспользоваться «Радио»: Включить станцию");
        let schema = json!({ "properties": { "q": { "title": "Запрос", "description": "for the model" }, "n": {} } });
        assert_eq!(schema_labels(&schema), std::collections::BTreeMap::from([("q".into(), "Запрос".into())]));
    }
}
