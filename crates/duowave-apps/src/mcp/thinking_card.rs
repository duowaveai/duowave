//! The quick model's `show_card` (docs/plans/widgets-apps.md, stage 3; docs/plans/chat-flow.md, section 2): a card
//! under its answer, when «Чутьё» `shape` said `card` or what it found is better seen than heard.
//!
//! - **The format** is the agents' format 1 (`agent_cards.rs`) without what belongs to a work: no `task`, no file (a
//!   file is shown by `show_in_chat`). Code turns it into card parts (`bus/cards.rs`). Or the kit's parts themselves
//!   (format 2, `parts`), checked by the same code as an app's card; the description names each part with its words
//!   from `PARTS`. A part the kit lacks is refused and written as `kit.missing`.
//! - **Pictures** are DuoWave's copies, as an agent's card has them (agent_media.rs), in a folder of the card's own.
//!   What may be fetched at all is judged before the call (`talk/given.rs`, `of_card`): it alone knows the turn. They
//!   are taken at once, all in `PICTURES_TIME`: what did not come by then is left out.
//! - **A button is the person's next phrase**, never more: its tap is `say`, its words are the ones they read on the
//!   card, an item's with the item's title. What an open question would hear as a yes is no button
//!   (`ready::answers_a_question`), so a press never lets an action through.
//! - **Where it goes:** a line under the answer of the request the call ran in, in that request's chat
//!   (`Chat::note_view`): `{kind: "result", title?, parts, text?}`. Nothing is installed, nothing is kept elsewhere.
//! - **The answer** is words for the model (not spoken): it says in a sentence what the card shows.
//! - **A card not shown** is a refusal (`ModelWords`: the turn's receipt is `refused`, stage 6 of
//!   docs/plans/agent-first-decisions.md), and its words say why and what the model can do instead (the re-check of
//!   11.12, N47).
//! - **A card the hub lays out itself** (`talk/card_check.rs`) goes the same way: `QuickCards` is its `CardMaker`.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};

use super::agent_cards::{self, Media, Shaped, Source, Taken};
use super::agent_media::AgentMedia;
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;
use crate::talk::card_check::CardMaker;
use crate::talk::chat::owner_of;
use crate::talk::given::PAGE;
use crate::talk::layer::{QuickAnswer, CARD};
use crate::talk::ready::answers_a_question;
use crate::talk::{Activator, Origin, TalkLayer};

/// The tool's name.
pub const SHOW_CARD: &str = crate::talk::given::CARD_TOOL;
/// The chat line's kind.
pub const RESULT: &str = crate::talk::chat::RESULT;
/// What a tap that says the button's words is called on the card.
pub const SAY: &str = "say";
/// The fields this card may not have: they belong to an agent's task.
const NOT_HERE: &[&str] = &["task", "file"];
/// Why, and what to do instead.
pub const NO_WORK_HERE: &str = "This card stands under your answer and has no task. A file is shown with \
show_in_chat. A whole task goes to the agent with work_start.";
/// All the pictures of a card: the person waits for the answer.
const PICTURES_TIME: Duration = Duration::from_secs(5);

/// Makes the quick model's cards: the format checked, the pictures taken.
pub struct QuickCards {
    media: Option<Arc<AgentMedia>>,
}

impl QuickCards {
    /// `media` takes the pictures by the rules of the agents' cards; none: the cards have none (a speaker).
    pub fn new(media: Option<Arc<AgentMedia>>) -> Arc<QuickCards> {
        Arc::new(QuickCards { media })
    }

    /// The card as its chat line holds it; or what is wrong with it, for the model to mend.
    pub async fn made(&self, args: &Map<String, Value>, owner: &str) -> Result<Value, String> {
        let mut shaped = checked(args)?;
        self.take(&mut shaped, owner).await;
        line_of(shaped)
    }

    async fn take(&self, shaped: &mut Shaped, owner: &str) {
        let pictures = std::mem::take(&mut shaped.pictures);
        let Some(media) = self.media.as_ref().filter(|_| !pictures.is_empty()) else { return };
        let card = media.begin_card(owner);
        // The items' pages are looked at together on the first one's turn (`Page::card`): one after another here. The
        // pictures given come beside them.
        let (pages, given): (Vec<_>, Vec<_>) =
            pictures.into_iter().partition(|(_, source)| matches!(source, Source::Page(_)));
        let came: Mutex<Vec<(usize, Taken)>> = Mutex::new(Vec::new());
        let one = |item: usize, source: Source| {
            let (card, came) = (&card, &came);
            async move {
                match media.picture(card, &source, false).await {
                    Ok(taken) => came.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((item, taken)),
                    Err(why) => {
                        tracing::info!(target: "talk", "card {card}: picture {} left out: {why}", source.as_str());
                    }
                }
            }
        };
        let given = futures::future::join_all(given.into_iter().map(|(item, source)| one(item, source)));
        let pages = async {
            for (item, source) in pages {
                one(item, source).await;
            }
        };
        if tokio::time::timeout(PICTURES_TIME, async { tokio::join!(given, pages) }).await.is_err() {
            tracing::info!(target: "talk", "card {card}: not every picture came in {} s", PICTURES_TIME.as_secs());
        }
        for (item, taken) in came.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner()) {
            shaped.put_picture(item, &taken);
        }
        media.end_card(&card);
    }
}

impl CardMaker for QuickCards {
    fn made<'a>(&'a self, card: &'a Map<String, Value>, owner: &'a str) -> BoxFuture<'a, Result<Value, String>> {
        QuickCards::made(self, card, owner).boxed()
    }
}

pub struct ThinkingCardConnector {
    talk: Weak<TalkLayer>,
    cards: Arc<QuickCards>,
}

impl ThinkingCardConnector {
    pub fn new(talk: &Arc<TalkLayer>, cards: Arc<QuickCards>) -> ThinkingCardConnector {
        ThinkingCardConnector { talk: Arc::downgrade(talk), cards }
    }
}

/// The kit's parts format 2 may name here, with their words from `PARTS`: not the ones that need a task or a folder.
pub fn parts_named() -> String {
    const NOT_IN_FORMAT_2: &[&str] = &["picture", "model3d", "file", "items", "feed", "buttons", "input", "canvas"];
    crate::bus::cards::PARTS
        .iter()
        .filter(|(name, _)| !NOT_IN_FORMAT_2.contains(name))
        .map(|(name, words)| format!("{name} — {}", words.split(':').next().unwrap_or(words).trim()))
        .collect::<Vec<_>>()
        .join("; ")
}

/// `card`: the home's word on it (skill `duowave-cards`): when to show one by oneself, or only when asked.
fn tool(card: Option<&QuickAnswer>) -> LlmTool {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let when = match card {
        Some(card) if !card.on => {
            "Call it only when they asked for a card, or when you were told to answer with show_card: they switched off \
showing one by yourself."
                .to_string()
        }
        Some(card) => format!(
            "Call it {}, when they asked for a card, or when you were told to answer with show_card. Asked for plain \
words, show none.",
            card.words
        ),
        None => "Call it when what you found is better seen than heard, or when you were told to answer with show_card."
            .to_string(),
    };
    LlmTool {
        name: SHOW_CARD.into(),
        description: format!(
            "Show the person a card under your answer in the chat. {when} Things only to see or hear are shown by \
show_in_chat; several things with words, numbers or a choice are a card, their pictures in it. Nothing is made or \
installed. A button only says its words as the person's next phrase to you, an item's with the item's title: put there \
what they may well ask next, never a yes, a no, a payment or a sending. Then answer in one or two sentences; do not \
read the card out. Example: \
{{\"title\": \"Курс за неделю\", \"say\": \"Курс вырос на два процента.\", \"numbers\": [{{\"label\": \"Сейчас\", \"value\": \
\"92,40 ₽\", \"change\": {{\"text\": \"+2% за неделю\", \"tone\": \"up\"}}}}], \"trend\": {{\"points\": [90.1, 90.8, 91.5, \
92.4]}}}}. Or give the kit's parts in `parts` (format 2), e.g. {{\"parts\": {{\"big\": \"+7°\", \"cap\": \"Москва, ясно\", \
\"tiles\": [{{\"label\": \"Чт\", \"value\": \"+9°\"}}]}}}}. The parts: {}.",
            parts_named()
        ),
        parameters: json!({ "type": "object", "additionalProperties": false, "properties": {
            "say": text("The card's words, one or two sentences."),
            "title": text("The card's title, up to 120 characters."),
            "items": { "type": "array", "maxItems": 10, "description": "Things found, up to 10.",
                "items": { "type": "object", "required": ["title"], "properties": {
                    "title": text("Up to 120 characters."),
                    "sub": text("A line under the title, up to 200 characters."),
                    "value": text("A price or a rating, up to 40 characters."),
                    "picture": text("Its picture: an https:// address or a name g-… exactly as a tool of this turn gave \
it. With a link and no picture, the page's own picture is taken."),
                    "link": text("The https:// address of its own page, as a tool gave it."),
                    "button": text("Up to 40 characters: «Сеансы».") } } },
            "buttons": { "type": "array", "maxItems": 3, "description": "Up to 3 next phrases for the whole card, up \
to 40 characters each.", "items": { "type": "string" } },
            "numbers": { "type": "array", "maxItems": 4, "description": "Up to 4 numbers.",
                "items": { "type": "object", "required": ["label", "value"], "properties": {
                    "label": text("What it is: «Потрачено»."),
                    "value": text("The number as shown: «12 400 ₽»."),
                    "change": { "type": "object", "properties": {
                        "text": text("«−8% к прошлому месяцу»."),
                        "tone": { "type": "string", "enum": ["up", "down", "flat"] } } } } } },
            "trend": { "type": "object", "description": "Up to 60 points, labels optional.", "properties": {
                "points": { "type": "array", "items": { "type": "number" } },
                "labels": { "type": "array", "items": { "type": "string" } } } },
            "parts": { "type": "object", "description": "The kit's parts themselves (format 2), as the description \
names them." } } }),
    }
}

/// Where the call came from: its phrase's origin, else the station that heard it, else this computer; the caller is
/// its person.
pub(super) fn origin_of(context: &ToolContext) -> Origin {
    let mut origin = context.origin.clone().unwrap_or_else(|| match &context.ear {
        Some(station) => Origin::station(&station.device, true),
        None => Origin::computer(Activator::Button),
    });
    if origin.who.is_none() {
        origin.who = Some(context.principal.name.clone()).filter(|name| !name.is_empty());
    }
    origin
}

/// The format checked: what a task has refused, the buttons made phrases, the pictures still to take. Or what is wrong
/// with it, for the model to mend.
fn checked(args: &Map<String, Value>) -> Result<Shaped, String> {
    let size = serde_json::to_string(args).map_or(usize::MAX, |text| text.len());
    if size > agent_cards::CALL_MAX {
        return Err("The card is over 32 KB: make it shorter.".into());
    }
    let mut problems: Vec<String> =
        NOT_HERE.iter().filter(|field| args.contains_key(**field)).map(|field| format!("no «{field}» here")).collect();
    if !problems.is_empty() {
        problems.push(NO_WORK_HERE.to_string());
    }
    let (args, looked) = pages_of(args);
    match agent_cards::shape(&args, false) {
        Ok(mut shaped) => {
            shaped.pictures = looked_at(std::mem::take(&mut shaped.pictures), &looked);
            problems.append(&mut say_buttons(&mut shaped.parts));
            if problems.is_empty() {
                return Ok(shaped);
            }
        }
        Err(mut more) => problems.append(&mut more),
    }
    Err(problems.join("\n"))
}

/// The card without the hub's own word on its items (`PAGE`), and the links it lets be looked at.
fn pages_of(args: &Map<String, Value>) -> (Map<String, Value>, Vec<String>) {
    let mut args = args.clone();
    let mut looked = Vec::new();
    for item in args.get_mut("items").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(item) = item.as_object_mut() else { continue };
        if item.remove(PAGE) == Some(Value::Bool(true)) {
            looked.extend(item.get("link").and_then(Value::as_str).map(|link| link.trim().to_string()));
        }
    }
    (args, looked)
}

/// The pictures to take: an item's page only when it may be looked at, else its own picture alone.
fn looked_at(pictures: Vec<(usize, Source)>, looked: &[String]) -> Vec<(usize, Source)> {
    pictures
        .into_iter()
        .filter_map(|(item, source)| match source {
            Source::Page(mut page) => {
                page.card.retain(|link| looked.contains(link));
                let source =
                    if looked.contains(&page.link) { Some(Source::Page(page)) } else { page.given.map(|given| *given) };
                source.map(|source| (item, source))
            }
            given => Some((item, given)),
        })
        .collect()
}

/// The buttons as phrases of the person's: each says what it reads, an item's with the item's title. What an open
/// question would hear as its answer is named as a problem.
fn say_buttons(parts: &mut Map<String, Value>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut made = |button: &mut Value, about: Option<&str>, at: String| {
        let Some(text) = button.get("text").and_then(Value::as_str).map(str::to_string) else { return };
        if answers_a_question(&text) {
            problems.push(format!(
                "{at}: «{text}» would answer a question, and this card does not ask: nothing is broken, ask in words. A \
button is the person's next phrase: name what they ask for."
            ));
        }
        let phrase = about.map_or_else(|| text.clone(), |about| format!("{text}: {about}"));
        *button = json!({ "text": text, "tap": SAY, "with": { "text": phrase } });
    };
    for (index, item) in parts.get_mut("items").and_then(Value::as_array_mut).into_iter().flatten().enumerate() {
        let title = item.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
        if let Some(button) = item.get_mut("button") {
            made(button, Some(&title), format!("items[{index}].button"));
        }
    }
    for (index, button) in parts.get_mut("buttons").and_then(Value::as_array_mut).into_iter().flatten().enumerate() {
        made(button, None, format!("buttons[{index}]"));
    }
    problems
}

/// The checked card as its chat line holds it.
fn line_of(shaped: Shaped) -> Result<Value, String> {
    let say = shaped.parts.get("say").and_then(Value::as_str).map(str::to_string);
    let title = shaped.title.clone();
    let kept = shaped.kept("", crate::utils::time::now_ms());
    let problems = crate::bus::cards::check(&kept.parts);
    if !problems.is_empty() {
        // The format passed and its parts did not: ours to mend, not the model's.
        tracing::warn!(target: "talk", "the quick model's card has parts the panel does not draw: {problems:?}");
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

/// A card not shown, as the model reads it: a refusal, not a failure — its receipt is `refused`, and its words say
/// what to mend or do instead.
fn refused(problems: &str) -> ModelWords {
    ModelWords(format!("The card was not shown:\n{problems}\nMend it and call again, or do as these words say."))
}

fn run(connector: &ThinkingCardConnector) -> ToolRun {
    let (talk, cards) = (connector.talk.clone(), connector.cards.clone());
    Arc::new(move |args: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let (talk, cards) = (talk.clone(), cards.clone());
        async move {
            let card = match cards.made(&args, &owner_of(&context.principal)).await {
                Ok(card) => card,
                Err(problems) => {
                    let missing = agent_cards::missing_parts(&args);
                    if let Some(db) = talk.upgrade().and_then(|talk| talk.works().db().cloned()) {
                        agent_cards::note_missing(&db, &missing, "thinking", None);
                    }
                    return Err(refused(&problems).into());
                }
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
            title: crate::tr!(own_agent::card_in_chat),
            description: crate::tr!(own_agent::thinking_shows_what),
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
        Box::pin(async move { ConnectorStatus::ready(crate::tr!(own_agent::thinking_shows_what)) })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(talk) = self.talk.upgrade().filter(|talk| talk.chat().is_some()) else { return Vec::new() };
        let card = talk.quick_answers().into_iter().find(|answer| answer.kind == CARD);
        vec![ToolContribution {
            line: None,
            app: None,
            tool: tool(card.as_ref()),
            permission: use_of(CapabilityName::Chat),
            run: run(self),
            read_only: true,
            plays: false,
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

    fn card_of(args: &Map<String, Value>) -> Result<Value, String> {
        line_of(checked(args)?)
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
            "file": {"url": "https://example.org/a.pdf"},
            "items": [{"title": "a"}]
        })))
        .unwrap_err();
        for named in ["«task»", "«file»", NO_WORK_HERE] {
            assert!(refused.contains(named), "{refused}");
        }
        assert!(NO_WORK_HERE.contains("show_in_chat") && NO_WORK_HERE.contains("work_start"), "what to do instead");
        let error: anyhow::Error = super::refused(&refused).into();
        let words = error.downcast_ref::<ModelWords>().expect("a refusal: the turn's receipt is `refused`");
        assert!(words.0.ends_with("Mend it and call again, or do as these words say."));
        assert!(card_of(&args(json!({"say": "только слова"}))).is_err(), "a card shows something");
    }

    /// A button is the person's next phrase, in the words they read on it; what an open question would hear as its
    /// answer is no button.
    #[test]
    fn a_button_says_its_own_words_and_never_a_yes() {
        let card = card_of(&args(json!({
            "items": [{"title": "Тихий берег", "button": "Сеансы"}, {"title": "Последний рейс"}],
            "buttons": ["Ещё фильмы", "Только сегодня"]
        })))
        .unwrap();
        let button = |text: &str, phrase: &str| json!({ "text": text, "tap": "say", "with": { "text": phrase } });
        assert_eq!(card["parts"]["items"][0]["button"], button("Сеансы", "Сеансы: Тихий берег"));
        assert!(card["parts"]["items"][1].get("button").is_none());
        assert_eq!(card["parts"]["buttons"][1], button("Только сегодня", "Только сегодня"));
        for yes in ["Да", "Yes", "давай", "Хорошо", "Да, отправляй", "Продолжай", "Нет", "ok", "Второй"]
        {
            let refused = card_of(&args(json!({"items": [{"title": "а"}], "buttons": [yes]}))).unwrap_err();
            assert!(refused.contains(&format!("buttons[0]: «{yes}»")), "{yes}: {refused}");
            let refused = card_of(&args(json!({"items": [{"title": "а", "button": yes}]}))).unwrap_err();
            assert!(refused.contains(&format!("items[0].button: «{yes}»")), "{yes}: {refused}");
        }
        // The kit's own parts have no taps at all, so no words can hide behind one.
        let hidden = json!({"parts": {"rows": [{"text": "Погода", "tap": "say", "with": {"text": "да"}}]}});
        assert!(card_of(&args(hidden)).is_err());
    }

    /// An item's page is looked at only by the hub's own word, which the call carries (`given::of_card`).
    #[test]
    fn a_page_is_looked_at_only_when_a_tool_gave_it() {
        let link = "https://example.org/film/1";
        let picture = "https://example.org/a.jpg";
        let items = json!([
            {"title": "а", "link": link, "page": true},
            {"title": "б", "link": "https://example.org/made-up", "picture": picture},
            {"title": "в", "link": "https://example.org/made-up"}
        ]);
        let shaped = checked(&args(json!({ "items": items }))).unwrap();
        let page = agent_cards::Page { given: None, link: link.into(), card: vec![link.into()] };
        assert_eq!(shaped.pictures, vec![(0, Source::Page(page)), (1, Source::Address(picture.into()))]);
        assert!(shaped.parts["items"][0].get("page").is_none(), "the word is the hub's, not the card's");
    }

    #[test]
    fn the_tool_says_when_by_the_homes_switch() {
        let card = |on| QuickAnswer { kind: CARD.into(), words: "when what you found is better seen".into(), on };
        let on = tool(Some(&card(true))).description;
        assert!(on.contains("Call it when what you found is better seen, when they asked for a card"), "{on}");
        assert!(on.contains("Asked for plain words, show none"));
        let off = tool(Some(&card(false))).description;
        assert!(off.contains("only when they asked for a card") && !off.contains("better seen,"), "{off}");
        let tool = tool(None);
        assert!(tool.parameters["properties"]["items"]["items"]["properties"].get("picture").is_some());
        assert!(tool.parameters["properties"].get("buttons").is_some());
    }

    /// The pictures come from the turn's own pieces, into a folder of the card's own; another person's piece never.
    #[tokio::test]
    async fn a_picture_is_the_persons_own_piece_and_lies_in_the_cards_folder() {
        use crate::bus::providers::files::Places;
        use crate::talk::given::{Given, Limits, Whose};
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(&dir.path().join("data"), &dir.path().join("content"), false);
        let media = AgentMedia::new(places, Vec::new);
        let given = Arc::new(Given::new(dir.path().join("given"), Limits::COMPUTER));
        media.set_given(given.clone(), Box::new(|_| None));
        let png = {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(4, 4).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            bytes.into_inner()
        };
        let piece = |owner: &str| {
            let whose = Whose { owner: owner.into(), thread: None, from: None };
            given.hold(&png, Some("poster.png"), &whose).unwrap().id
        };
        let (mine, theirs) = (piece("person-1"), piece("person-2"));
        let cards = QuickCards::new(Some(media.clone()));
        let made = cards
            .made(
                &args(json!({"items": [{"title": "а", "picture": mine}, {"title": "б", "picture": theirs}]})),
                "person-1",
            )
            .await
            .unwrap();
        let address = made["parts"]["items"][0]["picture"]["address"].as_str().unwrap();
        assert!(address.starts_with("files/work/chat-") && address.ends_with(".png"), "{address}");
        assert!(made["parts"]["items"][1].get("picture").is_none(), "another person's is not taken: {made}");

        // The start's sweep keeps what a card still shows.
        let folder = address.split('/').nth(2).unwrap().to_string();
        assert_eq!(media.sweep(&[folder].into()), 0);
        assert_eq!(media.sweep(&Default::default()), 1);
    }
}
