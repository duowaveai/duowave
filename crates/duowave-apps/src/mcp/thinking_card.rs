//! Thinking's `show_card` (docs/plans/widgets-apps.md, stage 3): a one-time look in the chat, when «Чутьё» `shape`
//! said `card` or Thinking finds what it says is better seen than heard.
//!
//! - **The format** is the agents' format 1 (`agent_cards.rs`) without what needs a task: no `task`, no pictures, no
//!   file, no buttons. Code turns it into card parts (`bus/cards.rs`); no model lays a card out.
//! - **Where it goes:** a line under the answer of the request the call ran in, in that request's chat
//!   (`Chat::note_view`): `{kind: "result", title?, parts, text?}`. Nothing is installed, nothing is kept elsewhere.
//! - **The answer** is words for the model (not spoken): it says in a sentence what the card shows.

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};

use super::agent_cards;
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;
use crate::talk::{Activator, Origin, TalkLayer};

/// The tool's name.
pub const SHOW_CARD: &str = "show_card";
/// The chat line's kind.
pub const RESULT: &str = "result";
/// The fields Thinking's card may not have: they need a task (pictures and files are taken into a work's folder,
/// buttons reply to a task).
const NOT_HERE: &[&str] = &["task", "file", "buttons"];
/// The fields of an item it may not have.
const ITEM_NOT_HERE: &[&str] = &["picture", "button"];

pub struct ThinkingCardConnector {
    talk: Weak<TalkLayer>,
}

impl ThinkingCardConnector {
    pub fn new(talk: &Arc<TalkLayer>) -> ThinkingCardConnector {
        ThinkingCardConnector { talk: Arc::downgrade(talk) }
    }
}

fn tool() -> LlmTool {
    let text = |description: &str| json!({ "type": "string", "description": description });
    LlmTool {
        name: SHOW_CARD.into(),
        description: "Show the person a one-time look in the chat: a card under your answer. Use it when what you \
found is better seen than heard (things with prices or ratings, a few numbers, a trend), or when you were told to \
answer with show_card. Nothing is made or installed. Then answer in one or two sentences; do not read the card out. \
Example: {\"title\": \"Курс за неделю\", \"say\": \"Курс вырос на два процента.\", \"numbers\": [{\"label\": \"Сейчас\", \
\"value\": \"92,40 ₽\", \"change\": {\"text\": \"+2% за неделю\", \"tone\": \"up\"}}], \"trend\": {\"points\": [90.1, \
90.8, 91.5, 92.4]}}"
            .into(),
        parameters: json!({ "type": "object", "additionalProperties": false, "properties": {
            "say": text("The card's words, one or two sentences."),
            "title": text("The card's title, up to 120 characters."),
            "items": { "type": "array", "maxItems": 10, "description": "Things found, up to 10.",
                "items": { "type": "object", "required": ["title"], "properties": {
                    "title": text("Up to 120 characters."),
                    "sub": text("A line under the title, up to 200 characters."),
                    "value": text("A price or a rating, up to 40 characters."),
                    "link": text("An https:// address the person opens.") } } },
            "numbers": { "type": "array", "maxItems": 4, "description": "Up to 4 numbers.",
                "items": { "type": "object", "required": ["label", "value"], "properties": {
                    "label": text("What it is: «Потрачено»."),
                    "value": text("The number as shown: «12 400 ₽»."),
                    "change": { "type": "object", "properties": {
                        "text": text("«−8% к прошлому месяцу»."),
                        "tone": { "type": "string", "enum": ["up", "down", "flat"] } } } } } },
            "trend": { "type": "object", "description": "Up to 60 points, labels optional.", "properties": {
                "points": { "type": "array", "items": { "type": "number" } },
                "labels": { "type": "array", "items": { "type": "string" } } } } } }),
    }
}

/// Where the call came from: its phrase's origin, else the station that heard it, else this computer; the caller is
/// its person.
fn origin_of(context: &ToolContext) -> Origin {
    let mut origin = context.origin.clone().unwrap_or_else(|| match &context.ear {
        Some(station) => Origin::station(&station.device, true),
        None => Origin::computer(Activator::Button),
    });
    if origin.who.is_none() {
        origin.who = Some(context.principal.name.clone()).filter(|name| !name.is_empty());
    }
    origin
}

/// What Thinking's card may not have, named.
fn not_here(args: &Map<String, Value>) -> Vec<String> {
    let mut problems: Vec<String> =
        NOT_HERE.iter().filter(|field| args.contains_key(**field)).map(|field| format!("no «{field}» here")).collect();
    let items = args.get("items").and_then(Value::as_array).into_iter().flatten();
    for (index, item) in items.enumerate() {
        for field in ITEM_NOT_HERE.iter().filter(|field| item.get(**field).is_some()) {
            problems.push(format!("items[{index}]: no «{field}» here"));
        }
    }
    problems
}

/// The card checked and turned into its chat line's card; or what is wrong with it, for the model to mend.
pub fn card_of(args: &Map<String, Value>) -> Result<Value, String> {
    let size = serde_json::to_string(args).map_or(usize::MAX, |text| text.len());
    if size > agent_cards::CALL_MAX {
        return Err("The card is over 32 KB: make it shorter.".into());
    }
    let mut problems = not_here(args);
    let shaped = match agent_cards::shape(args, false) {
        Ok(shaped) if problems.is_empty() => shaped,
        Ok(_) => return Err(problems.join("\n")),
        Err(mut more) => {
            problems.append(&mut more);
            return Err(problems.join("\n"));
        }
    };
    let say = shaped.parts.get("say").and_then(Value::as_str).map(str::to_string);
    let title = shaped.title.clone();
    let kept = shaped.kept("", crate::utils::time::now_ms());
    let problems = crate::bus::cards::check(&kept.parts);
    if !problems.is_empty() {
        // The format passed and its parts did not: ours to mend, not the model's.
        tracing::warn!(target: "talk", "Thinking's card has parts the panel does not draw: {problems:?}");
        return Err(problems.join("\n"));
    }
    let mut card = json!({ "kind": RESULT, "parts": kept.parts });
    if let Some(title) = title {
        card["title"] = Value::String(title);
    }
    if let Some(say) = say {
        card["text"] = Value::String(say);
    }
    Ok(card)
}

fn run(talk: &Weak<TalkLayer>) -> ToolRun {
    let talk = talk.clone();
    Arc::new(move |args: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let talk = talk.clone();
        async move {
            let card = match card_of(&args) {
                Ok(card) => card,
                Err(problems) => return Ok(format!("The card was not shown:\n{problems}\nMend it and call again.")),
            };
            let chat = talk
                .upgrade()
                .and_then(|talk| talk.chat())
                .ok_or_else(|| anyhow::anyhow!("the chat is not running"))?;
            chat.note_view(&origin_of(&context), card);
            Ok("Shown in the chat under your answer. Now answer in one or two sentences; do not read the card out."
                .into())
        }
        .boxed()
    })
}

impl Connector for ThinkingCardConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "thinking-card".into(),
            kind: ConnectorKind::Lookup,
            title: crate::tr!("Карточка в чате"),
            description: crate::tr!("Мышление показывает найденное карточкой под ответом"),
            cloud: false,
            env: Vec::new(),
            // Its tool is the brain's own, not a station's skill.
            capabilities: None,
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move {
            ConnectorStatus::ready(crate::tr!("Мышление показывает найденное карточкой под ответом"))
        })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        if self.talk.upgrade().and_then(|talk| talk.chat()).is_none() {
            return Vec::new();
        }
        vec![ToolContribution {
            app: None,
            tool: tool(),
            permission: use_of(CapabilityName::Chat),
            run: run(&self.talk),
            read_only: true,
            outside: false,
            spoken: false,
            kept: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn a_card_becomes_a_result_line_and_what_needs_a_task_is_refused() {
        let card = card_of(&args(json!({
            "title": "Выручка за неделю",
            "say": "Выручка выросла.",
            "numbers": [{"label": "Сейчас", "value": "12 400 ₽", "change": {"text": "+8%", "tone": "up"}}],
            "trend": {"points": [1, 2, 3, 4]}
        })))
        .unwrap();
        assert_eq!(card["kind"], "result");
        assert_eq!(card["title"], "Выручка за неделю");
        assert_eq!(card["text"], "Выручка выросла.");
        assert_eq!(card["parts"]["big"], "12 400 ₽");
        assert!(card["parts"].get("line").is_some() || card["parts"].get("bars").is_some());

        let plain = card_of(&args(json!({"items": [{"title": "Тихий берег", "value": "8,1"}]}))).unwrap();
        assert!(plain.get("title").is_none() && plain.get("text").is_none(), "{plain}");

        let refused = card_of(&args(json!({
            "task": "dw-1",
            "buttons": [{"text": "Ещё"}],
            "items": [{"title": "a", "picture": "https://example.org/a.jpg", "button": "b"}]
        })))
        .unwrap_err();
        for named in ["«task»", "«buttons»", "items[0]: no «picture»", "items[0]: no «button»"] {
            assert!(refused.contains(named), "{refused}");
        }
        assert!(card_of(&args(json!({"say": "только слова"}))).is_err(), "a card shows something");
    }
}
