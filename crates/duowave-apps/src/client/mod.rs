//! The clients' protocol (docs/plans/mobile-app.md, «Протокол клиента»; docs/plans/onboarding-computer.md, part I):
//! one feed «Сейчас» that the panel and the phone draw alike, made of the parts of `bus/cards.rs`. The panel and the
//! phone always show the same: that is their sync.
//!
//! - `GET /api/v1/client/hello` — the hub (its id, name and version), the protocol's number, what it can, who answers.
//! - `GET /api/v1/client/now` — the sections «Ждёт вас», «Идёт», «Готово» with their cards; a card has its id and
//!   where it comes from (a work today; the desk's apps later).
//! - `POST /api/v1/client/tap {card, tap, with?, value?}` — a card's button, choice or field: the answer in words and
//!   the card again, or «read again» when it moved to another section. A button of an agent's card (`reply`) sends
//!   the agent the button's own words, read from the card kept (docs/plans/own-agent/result-cards.md).
//! - The live channel's change `client.now` says the feed changed.
//!
//! The protocol only grows; its number goes up only when something old breaks. A client says which parts it draws
//! (`X-DuoWave-Client: ios/1.0; parts=big,cap,rows,…`): a part it does not know is replaced by a caption and «Открыть в
//! пульте», so an old app does not break when the hub grows. The panel sends no header and draws every part.

/// Files attached at the chat's line, the files' side (docs/plans/chat-attach.md).
pub mod attach;
pub mod chat;
pub mod files;

use std::sync::Arc;

use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::core::identity::home::Identity;
use crate::core::identity::permissions::{use_of, STATION_VIEW};
use crate::dialog::brain::BrainService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::skills::capabilities::CapabilityName;
use crate::talk::asked::Kind;
use crate::talk::ready::Answer;
use crate::talk::system::{Expects, Reply};
use crate::talk::works::{Question, Work, WorkState};
use crate::talk::{Activator, Origin, TalkLayer};

crate::route_needs!(Arc<TalkLayer>, Arc<Identity>, Arc<BrainService>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/client/hello", get(hello))
        .route("/api/v1/client/now", get(now))
        .route("/api/v1/client/tap", post(tap))
}

/// The protocol's number: it grows only when something old breaks.
pub const PROTOCOL: u32 = 1;
/// The header a client names itself and its parts in.
pub const CLIENT_HEADER: &str = "x-duowave-client";
/// How many finished works «Готово» shows.
const DONE_SHOWN: usize = 12;
/// The pill over the windows (panel/src/screens/voice-strip.tsx, `STRIP_CLIENT`): an agent's card is not drawn
/// there, its one button opens DuoWave at it (docs/plans/own-agent/result-cards.md, decision 7).
const STRIP: &str = "strip";
/// A card's buttons: as many as `bus/cards.rs` allows.
const BUTTONS: usize = 4;

/// Who asks: the panel (no header) draws every part; another client the parts it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub name: String,
    pub parts: Option<Vec<String>>,
}

impl Client {
    /// `ios/1.0; parts=big,cap,rows` → the client and its parts; no header — the panel.
    pub fn from_headers(headers: &HeaderMap) -> Client {
        let Some(value) = headers.get(CLIENT_HEADER).and_then(|value| value.to_str().ok()) else {
            return Client { name: "panel".into(), parts: None };
        };
        let mut pieces = value.split(';').map(str::trim);
        let name = pieces.next().unwrap_or_default().split('/').next().unwrap_or_default().trim().to_lowercase();
        let parts = pieces
            .find_map(|piece| piece.strip_prefix("parts="))
            .map(|parts| parts.split(',').map(str::trim).filter(|part| !part.is_empty()).map(str::to_string).collect());
        Client { name: if name.is_empty() { "unknown".into() } else { name }, parts: parts.or(Some(Vec::new())) }
    }

    fn panel(&self) -> bool {
        self.parts.is_none()
    }

    fn strip(&self) -> bool {
        self.name == STRIP
    }

    fn draws(&self, part: &str) -> bool {
        self.parts.as_ref().is_none_or(|parts| parts.iter().any(|known| known == part))
    }
}

/// Where a card comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct From {
    pub kind: &'static str,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCard {
    pub id: String,
    pub from: From,
    pub title: String,
    /// `asking`, `going`, `queued`, `done`, `failed`.
    pub state: &'static str,
    /// The card itself: parts of `bus/cards.rs`.
    pub card: Value,
    pub updated_at: u64,
    /// The one button a row of «Сейчас» shows (docs/plans/own-agent/home-agent.md, stage 11): the question's first
    /// answer, «Стоп» while it goes, «Открыть» once it ended; `{text, tap, with}` as a card's button.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verb: Option<Value>,
    /// The chat it was asked in: a project's id and name; none — the general chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<CardThread>,
    /// The chat has a line of it: «Открыть» opens the chat (or the project) there; else the work's page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chat: bool,
    /// An agent's card of the work, drawn under the work's own card (docs/plans/own-agent/result-cards.md). None in
    /// the pill: there the work's one button opens DuoWave at it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Shown>,
}

/// An agent's card as a client draws it: its parts (as `drawn_for` gives them to this client), its own title, and the
/// words it was answered with, once it was: then the chat folds it into one line with a tick.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub parts: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replied: Option<String>,
    /// A server's window at the work (MCP Apps), for the panel: its view's id. The panel draws the window in place of
    /// the parts, and `text` once the view is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The most of a window's words a client without windows gets as the card's caption.
const VIEW_WORDS: usize = 300;

/// A work's agent card for this client: its words for the voice stay out, a part the client does not draw gives way
/// to a caption and «Открыть в пульте».
fn shown_of(work: &Work, client: &Client) -> Option<Shown> {
    let card = work.card.as_ref().filter(|_| !client.strip())?;
    let (title, replied) = (card.title.clone(), card.replied.clone());
    // A server's window: the panel draws it, another client gets the tool's words and «Открыть в пульте».
    if let Some(view) = &card.view {
        if client.panel() {
            let (view, text) = (Some(view.clone()), Some(card.words.clone()));
            return Some(Shown { title, parts: json!({}), replied, view, text });
        }
        let words: String = card.words.chars().take(VIEW_WORDS).collect();
        let parts = json!({ "cap": words, "buttons": [button(crate::tr!("Открыть в пульте"), "panel", json!({}))] });
        return Some(Shown { title, parts: drawn_for(parts, client), replied, view: None, text: None });
    }
    let mut parts = card.parts.clone();
    if let Value::Object(fields) = &mut parts {
        fields.remove("say");
    }
    Some(Shown { title, parts: drawn_for(parts, client), replied, view: None, text: None })
}

/// The chat a card's work was asked in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardThread {
    pub id: String,
    pub title: String,
}

/// The one button of a row: the first of the card's buttons while it asks (a choice or words open the chat),
/// «Стоп» while it goes, «Открыть» once it ended.
fn verb_of(state: &str, card: &Value) -> Option<Value> {
    let first = card.get("buttons").and_then(Value::as_array).and_then(|buttons| buttons.first()).cloned();
    match state {
        "asking" => Some(first.unwrap_or_else(|| button(crate::tr!("Ответить"), "panel", json!({})))),
        "going" | "queued" => Some(button(crate::tr!("Стоп"), "stop", json!({}))),
        _ => Some(button(crate::tr!("Открыть"), "panel", json!({}))),
    }
}

/// The project a work was asked in (by its origin's thread), and whether the chat has a line of it.
fn thread_of(talk: &TalkLayer, work: &Work) -> (Option<CardThread>, bool) {
    let Some(chat) = talk.chat() else { return (None, false) };
    let lines = crate::talk::threads::work_lines(chat.db(), &work.id).map(|lines| !lines.is_empty()).unwrap_or(false);
    let project = work
        .origin
        .thread
        .as_deref()
        .and_then(|id| crate::talk::threads::thread(chat.db(), id).ok().flatten())
        .filter(|thread| thread.kind == crate::talk::threads::ThreadKind::Project)
        .map(|thread| CardThread { id: thread.id, title: thread.title });
    (project, lines)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Section {
    pub id: &'static str,
    pub title: String,
    pub cards: Vec<ClientCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NowView {
    pub protocol: u32,
    pub sections: Vec<Section>,
}

/// A button of a card: its text, the tap and what it carries.
fn button(text: String, tap: &str, with: Value) -> Value {
    json!({ "text": text, "tap": tap, "with": with })
}

fn answer(text: String, answer: &str) -> Value {
    button(text, "answer", json!({ "answer": answer }))
}

/// The answers of a work's question as a card's parts: buttons, a choice or a field (the same answers as the panel's
/// works list, panel/src/screens/works.tsx `answersOf`). A dangerous «yes» stays the panel's.
fn question_parts(question: &Question, client: &Client, card: &mut Map<String, Value>) {
    card.insert("cap".into(), Value::String(question.text.clone()));
    let mut buttons: Vec<Value> = Vec::new();
    match (question.kind, &question.expects) {
        (Some(Kind::Permission), Some(Expects::Choice { options })) => {
            let options: Vec<Value> = options
                .iter()
                .take(8)
                .enumerate()
                .map(|(index, text)| json!({ "id": index.to_string(), "text": text }))
                .collect();
            card.insert("choice".into(), json!({ "options": options, "tap": "answer" }));
        }
        (Some(Kind::Permission), Some(Expects::Free)) => {
            card.insert(
                "input".into(),
                json!({ "placeholder": crate::tr!("Ваш ответ"), "submit": "answer", "max": 2000 }),
            );
        }
        (Some(Kind::Permission), _) => {
            if question.dangerous && !client.panel() {
                buttons.push(button(crate::tr!("Подтвердить на компьютере"), "panel", json!({})));
            } else {
                buttons.push(answer(crate::tr!("Разрешить"), "yes"));
            }
            buttons.push(answer(crate::tr!("Не разрешать"), "no"));
        }
        (Some(Kind::Ready), _) => {
            buttons.push(answer(crate::tr!("На стол"), "yes"));
            buttons.push(answer(crate::tr!("Примерить"), "fit"));
            buttons.push(answer(crate::tr!("Не сейчас"), "no"));
        }
        (Some(Kind::Unfinished), _) => {
            buttons.push(answer(crate::tr!("Продолжить"), "yes"));
            buttons.push(answer(crate::tr!("Подробнее"), "details"));
            buttons.push(answer(crate::tr!("Не сейчас"), "no"));
        }
        (Some(Kind::Apply), _) => {
            buttons.push(answer(crate::tr!("Применить"), "yes"));
            buttons.push(answer(crate::tr!("Не сейчас"), "no"));
        }
        (Some(Kind::Delete), _) => {
            buttons.push(answer(crate::tr!("Удалить"), "yes"));
            buttons.push(answer(crate::tr!("Оставить"), "no"));
        }
        (Some(Kind::More), _) => {
            buttons.push(answer(crate::tr!("Подробнее"), "yes"));
            buttons.push(answer(crate::tr!("Не надо"), "no"));
        }
        (Some(Kind::Plan), _) => {
            buttons.push(answer(crate::tr!("Делать по плану"), "yes"));
            buttons.push(answer(crate::tr!("Остановить"), "no"));
        }
        (Some(Kind::Wait | Kind::Budget), _) => {
            let first = if question.kind == Some(Kind::Wait) {
                crate::tr!("Подождать")
            } else {
                crate::tr!("Добавить ещё")
            };
            buttons.push(answer(first, "yes"));
            for offer in question.offers.iter().take(BUTTONS - 2) {
                match offer.kind.as_str() {
                    "switch" => buttons.push(button(
                        crate::tr!("Перейти на «{title}»", title = offer.title),
                        "answer",
                        json!({ "answer": "switch" }),
                    )),
                    "hand" => buttons.push(button(
                        crate::tr!("Передать {title}", title = offer.title),
                        "answer",
                        json!({ "answer": "hand", "to": offer.id }),
                    )),
                    _ => {}
                }
            }
            buttons.push(answer(crate::tr!("Остановить"), "no"));
        }
        // Other questions are answered by voice (the panel says so).
        _ => {
            card.insert("empty".into(), Value::String(crate::tr!("На этот вопрос отвечают голосом.")));
        }
    }
    if !buttons.is_empty() {
        buttons.truncate(BUTTONS);
        card.insert("buttons".into(), Value::Array(buttons));
    }
}

/// A work as a card of its section. `opens`: the work system that shows the work in its own window, when there is one.
pub fn card_of(work: &Work, asking: bool, step: Option<String>, opens: Option<String>, client: &Client) -> ClientCard {
    let mut card = Map::new();
    let state = if asking {
        "asking"
    } else if work.going() {
        "going"
    } else if work.state.queued() {
        "queued"
    } else if matches!(work.state, WorkState::Failed | WorkState::Interrupted) {
        "failed"
    } else {
        "done"
    };
    let open = opens
        .as_ref()
        .filter(|_| work.system.is_some())
        .map(|who| button(crate::tr!("Открыть в {system}", system = who), "open", json!({})));
    match state {
        "asking" => {
            if let Some(question) = &work.question {
                question_parts(question, client, &mut card);
            }
        }
        "going" => {
            card.insert("cap".into(), Value::String(step.clone().unwrap_or_else(|| crate::tr!("Работает"))));
            // The person's words only: DuoWave's notes for the agent under them are not theirs (the hand check of 05.12).
            let brief = crate::talk::works::brief_of_person(&work.brief).trim();
            if !brief.is_empty() && brief != work.title.trim() {
                card.insert("rows".into(), json!([{ "text": brief.chars().take(200).collect::<String>() }]));
            }
            let mut buttons = vec![button(crate::tr!("Остановить"), "stop", json!({}))];
            buttons.extend(open);
            card.insert("buttons".into(), Value::Array(buttons));
        }
        "queued" => {
            card.insert("cap".into(), Value::String(crate::tr!("Ждёт очереди")));
            card.insert("buttons".into(), json!([button(crate::tr!("Остановить"), "stop", json!({}))]));
        }
        _ => {
            let result = work.result.as_ref();
            let line = result.and_then(|result| result.summary.clone().or_else(|| Some(result.line.clone())));
            let line = line.filter(|line| !line.trim().is_empty()).unwrap_or_else(|| {
                if state == "failed" {
                    crate::tr!("Не получилось.")
                } else {
                    crate::tr!("Готово.")
                }
            });
            card.insert("rows".into(), json!([{ "text": line.chars().take(200).collect::<String>() }]));
            let mut buttons: Vec<Value> = open.into_iter().collect();
            // An agent's whole answer is longer than the card: «Работы» shows it (hand check 30.11).
            let whole = result.and_then(|result| result.data.as_deref()).is_some_and(|data| !data.trim().is_empty());
            if client.strip() && work.card.is_some() && state == "done" {
                // The pill over the windows: one button, «Показать», opens DuoWave in the chat at the card.
                buttons = vec![button(crate::tr!("Показать"), "panel", json!({}))];
            } else if work.system.is_some() && whole && state == "done" {
                buttons.push(button(crate::tr!("Весь ответ"), "panel", json!({})));
            }
            if !buttons.is_empty() {
                card.insert("buttons".into(), Value::Array(buttons));
            }
        }
    }
    let card = drawn_for(Value::Object(card), client);
    ClientCard {
        id: format!("work:{}", work.id),
        from: From { kind: "work", id: work.id.clone(), system: work.system.clone() },
        title: work.title.clone(),
        state,
        verb: verb_of(state, &card),
        card,
        updated_at: work.updated_at,
        thread: None,
        chat: false,
        shown: shown_of(work, client),
    }
}

/// A card as this client draws it: a part it does not know gives way to a caption and «Открыть в пульте».
pub fn drawn_for(card: Value, client: &Client) -> Value {
    let Value::Object(mut parts) = card else { return card };
    if client.panel() {
        return Value::Object(parts);
    }
    let unknown: Vec<String> = parts.keys().filter(|part| !client.draws(part)).cloned().collect();
    if unknown.is_empty() {
        return Value::Object(parts);
    }
    for part in &unknown {
        parts.remove(part);
    }
    if client.draws("cap") && !parts.contains_key("cap") {
        parts.insert("cap".into(), Value::String(crate::tr!("Эту карточку целиком показывает пульт.")));
    }
    if client.draws("buttons") {
        let buttons = parts.entry("buttons").or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(buttons) = buttons {
            if buttons.len() < BUTTONS {
                buttons.push(button(crate::tr!("Открыть в пульте"), "panel", json!({})));
            }
        }
    }
    Value::Object(parts)
}

/// The feed: what waits for the person, what goes on, what ended — from the works of the talk.
pub fn feed(talk: &TalkLayer, client: &Client) -> NowView {
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    // Over the windows, a «Готово» whose line waits (the quiet hours) waits with it: the morning's summary brings it
    // (the hand check of 05.12: «готово · только что» at 05:56 while the line was held till 08:00).
    let held = if client.strip() { talk.held_works() } else { Default::default() };
    let mut waiting = Vec::new();
    let mut going = Vec::new();
    let mut done = Vec::new();
    for work in talk.works().all(None, None) {
        let is_asking = asking.contains(&work.id);
        let (step, opens) = talk.work_notes(&work);
        let mut card = card_of(&work, is_asking, step, opens, client);
        (card.thread, card.chat) = thread_of(talk, &work);
        match card.state {
            "asking" => waiting.push(card),
            "going" | "queued" => going.push(card),
            _ if held.contains(&work.id) => {}
            _ => done.push((work.ended_at.unwrap_or(work.updated_at), card)),
        }
    }
    waiting.sort_by_key(|card| std::cmp::Reverse(card.updated_at));
    going.sort_by_key(|card| std::cmp::Reverse(card.updated_at));
    done.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let done = done.into_iter().take(DONE_SHOWN).map(|(_, card)| card).collect();
    NowView {
        protocol: PROTOCOL,
        sections: vec![
            Section { id: "asking", title: crate::tr!("Ждёт вас"), cards: waiting },
            Section { id: "going", title: crate::tr!("Идёт"), cards: going },
            Section { id: "done", title: crate::tr!("Готово"), cards: done },
        ],
    }
}

/// The person who tapped, typing on a computer's panel or a phone: the talk takes their role (a system's question
/// takes only the admin's answer).
fn origin_of(caller: &Caller) -> Origin {
    let origin = Origin::computer(Activator::Text);
    match caller.principal() {
        Some(principal) => origin.of(principal),
        None => origin,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tap {
    pub card: String,
    pub tap: String,
    #[serde(default)]
    pub with: Option<Value>,
    #[serde(default)]
    pub value: Option<Value>,
}

/// What a tap answered: the words for the person, and the card again (none — it left its section: read the feed).
#[derive(Debug, Clone, Serialize)]
pub struct Tapped {
    pub said: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<ClientCard>,
    /// The client opens the panel (at this work): a part or an answer only the panel gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<&'static str>,
}

/// The answer a tap carries: a button's word, a choice's option, a field's words.
fn reply_of(tap: &Tap) -> Result<Result<Answer, Reply>, ApiError> {
    if let Some(value) = &tap.value {
        if let Some(text) = value.get("text").and_then(Value::as_str) {
            let text = text.trim();
            if text.is_empty() {
                return Err(ApiError::field("value", crate::tr!("пустой ответ")));
            }
            return Ok(Err(Reply::Free(text.chars().take(2000).collect())));
        }
        if let Some(index) = value
            .get("id")
            .and_then(|id| id.as_str().and_then(|id| id.parse::<usize>().ok()).or(id.as_u64().map(|n| n as usize)))
        {
            return Ok(Err(Reply::Choice(index)));
        }
    }
    let with = tap.with.as_ref();
    let word = with.and_then(|with| with.get("answer")).and_then(Value::as_str).unwrap_or_default();
    Ok(Ok(match word {
        "yes" => Answer::Yes,
        "fit" => Answer::Fit,
        "no" => Answer::No,
        "park" => Answer::Park,
        "details" => Answer::Details,
        "switch" => Answer::Switch,
        "hand" => Answer::HandTo {
            to: with.and_then(|with| with.get("to")).and_then(Value::as_str).unwrap_or_default().to_string(),
        },
        _ => return Err(ApiError::field("with", crate::tr!("ответ — yes, fit, no, park, details, switch или hand"))),
    }))
}

pub async fn tap_card(talk: &TalkLayer, caller: &Caller, client: &Client, tap: Tap) -> Result<Tapped, ApiError> {
    let id = tap.card.strip_prefix("work:").ok_or_else(|| ApiError::not_found(crate::tr!("Такой карточки нет.")))?;
    talk.works().get(id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let origin = origin_of(caller);
    let pack = crate::talk::pack::of(talk.lang(crate::talk::COMPUTER));
    let said = match tap.tap.as_str() {
        "answer" => {
            let said = match reply_of(&tap)? {
                Ok(answer) => talk.answer_work(origin, id, answer).await,
                Err(reply) => talk.reply_work(origin, id, reply).await,
            };
            said.ok_or_else(|| ApiError::conflict(crate::tr!("Работа ничего не спрашивает.")))?
        }
        "stop" => talk.act(&origin, "stop", Some(id)).await.unwrap_or_else(|refusal| refusal.for_person(pack)),
        "open" => talk.act(&origin, "show", Some(id)).await.unwrap_or_else(|refusal| refusal.for_person(pack)),
        "panel" => {
            return Ok(Tapped { said: String::new(), card: None, open: Some("panel") });
        }
        // A button of an agent's card: its own words, read from the card kept, go to the agent.
        "reply" => {
            let work = talk.works().get(id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
            let parts = work.card.as_ref().map(|card| &card.parts);
            let (said, shown) = parts
                .and_then(|parts| crate::mcp::agent_cards::reply_of(parts, tap.with.as_ref()))
                .ok_or_else(|| ApiError::field("with", crate::tr!("На карточке нет такой кнопки.")))?;
            match talk.reply_card(origin, id, &said, &shown) {
                Ok((words, _)) => words,
                Err(refusal) => refusal.for_person(pack),
            }
        }
        other => return Err(ApiError::field("tap", crate::tr!("нет такого нажатия: «{tap}»", tap = other))),
    };
    let asking = talk.waiting().iter().any(|work| work.id == id);
    let card = talk.works().get(id).map(|work| {
        let (step, opens) = talk.work_notes(&work);
        card_of(&work, asking, step, opens, client)
    });
    Ok(Tapped { said, card, open: None })
}

/// Who answers the questions now: the fast model and its provider, as the brain chose them.
fn answers_of(brain: &BrainService) -> Option<Value> {
    let view = brain.view();
    let pick = view.choice.fast.as_ref()?;
    let provider = view.providers.iter().find(|row| row.id == pick.provider).map(|row| row.title.clone());
    Some(json!({ "provider": provider.unwrap_or_else(|| pick.provider.clone()), "model": pick.model }))
}

async fn hello(
    Uses(identity): Uses<Arc<Identity>>,
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    let hub = identity.view()?;
    Ok(ok(json!({
        "protocol": PROTOCOL,
        "hub": { "id": hub.id, "name": hub.name, "version": crate::VERSION },
        "can": ["now", "talk", "panel"],
        "answers": answers_of(&brain),
    })))
}

async fn now(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, headers: HeaderMap) -> ApiResult<NowView> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    Ok(ok(feed(&talk, &Client::from_headers(&headers))))
}

async fn tap(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Body<Value>,
) -> ApiResult<Tapped> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    let tap: Tap = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    Ok(ok(tap_card(&talk, &caller, &Client::from_headers(&headers), tap).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(CLIENT_HEADER, value.parse().unwrap());
        headers
    }

    #[test]
    fn a_client_names_itself_and_its_parts_and_the_panel_sends_nothing() {
        let phone = Client::from_headers(&headers("ios/1.0; parts=big,cap,rows,buttons"));
        assert_eq!(phone.name, "ios");
        assert!(phone.draws("cap") && phone.draws("buttons") && !phone.draws("line"));
        let panel = Client::from_headers(&HeaderMap::new());
        assert!(panel.panel() && panel.draws("anything"));
        let bare = Client::from_headers(&headers("android/2.1"));
        assert_eq!(bare.parts, Some(Vec::new()), "a client that names no parts draws none of them");
    }

    #[test]
    fn a_part_the_client_does_not_draw_gives_way_to_a_caption_and_the_panel() {
        let phone = Client::from_headers(&headers("ios/1.0; parts=cap,buttons"));
        let card = json!({ "line": { "points": [1, 2, 3] }, "buttons": [] });
        let drawn = drawn_for(card.clone(), &phone);
        assert!(drawn.get("line").is_none());
        assert!(drawn["cap"].as_str().is_some_and(|cap| !cap.is_empty()));
        assert_eq!(drawn["buttons"][0]["tap"], "panel");
        let panel = Client::from_headers(&HeaderMap::new());
        assert_eq!(drawn_for(card.clone(), &panel), card, "the panel draws every part");
        let knows = Client::from_headers(&headers("ios/1.0; parts=line,buttons"));
        assert_eq!(drawn_for(card.clone(), &knows), card, "nothing to replace");
    }

    fn question(kind: Kind, expects: Option<Expects>, dangerous: bool) -> Question {
        let mut question = Question::new("Claude Code спрашивает: что делать?".into(), 0, kind);
        question.expects = expects;
        question.dangerous = dangerous;
        question
    }

    #[test]
    fn a_question_becomes_buttons_a_choice_or_a_field_and_a_dangerous_yes_stays_the_panels() {
        let panel = Client::from_headers(&HeaderMap::new());
        let phone = Client::from_headers(&headers("ios/1.0; parts=cap,buttons,choice,input"));
        let mut card = Map::new();
        question_parts(&question(Kind::Permission, None, false), &panel, &mut card);
        assert_eq!(card["buttons"][0]["with"]["answer"], "yes");
        assert_eq!(card["buttons"][1]["with"]["answer"], "no");
        let mut card = Map::new();
        question_parts(&question(Kind::Permission, None, true), &phone, &mut card);
        assert_eq!(card["buttons"][0]["tap"], "panel", "a dangerous yes is given only in the panel");
        let mut card = Map::new();
        let choice = Expects::Choice { options: vec!["main".into(), "dev".into()] };
        question_parts(&question(Kind::Permission, Some(choice), false), &panel, &mut card);
        assert_eq!(card["choice"]["options"][1]["id"], "1");
        assert_eq!(card["choice"]["tap"], "answer");
        let mut card = Map::new();
        question_parts(&question(Kind::Permission, Some(Expects::Free), false), &panel, &mut card);
        assert_eq!(card["input"]["submit"], "answer");
        assert!(crate::bus::cards::check(&Value::Object(card)).is_empty(), "a card the panel draws");
    }

    /// Hand check 30.11: an agent's done work offered «Открыть в Hermes» it could not do, and no way to its answer.
    #[test]
    fn an_agents_done_card_offers_its_whole_answer_and_no_window_it_has_not() {
        let panel = Client::from_headers(&HeaderMap::new());
        let work = Work {
            id: "36".into(),
            kind: crate::talk::works::SYSTEM.into(),
            face: None,
            executor: "system".into(),
            system: Some("agent-9d9a74338f5c".into()),
            target: Some("agent-9d9a74338f5c/dw-2b494a25".into()),
            title: "Найди информацию про Ubuntu".into(),
            state: WorkState::Done,
            brief: String::new(),
            again: false,
            outside: false,
            watched: false,
            notes: Vec::new(),
            result: Some(crate::talk::works::WorkResult {
                line: "Найди информацию про Ubuntu: готово.".into(),
                summary: Some("Сейчас актуальны Ubuntu 26.04 LTS и Ubuntu 26.10.".into()),
                data: Some("Ubuntu 26.04 LTS «Resolute Raccoon» вышла 23 апреля…".into()),
                ..Default::default()
            }),
            question: None,
            card: None,
            origin: Origin::station("kitchen", true),
            said_at: None,
            tokens: crate::talk::works::Tokens::default(),
            started_at: 1,
            updated_at: 2,
            ended_at: Some(2),
            course: None,
            from_work: None,
        };
        let card = card_of(&work, false, None, None, &panel);
        let buttons = card.card["buttons"].as_array().expect("buttons");
        assert_eq!(buttons.len(), 1, "no «Открыть в …» for a system that does not open its works");
        assert_eq!((buttons[0]["text"].as_str(), buttons[0]["tap"].as_str()), (Some("Весь ответ"), Some("panel")));
        let card = card_of(&work, false, None, Some("Claude Code".into()), &panel);
        assert_eq!(
            (card.card["buttons"][0]["tap"].as_str(), card.card["buttons"][1]["tap"].as_str()),
            (Some("open"), Some("panel"))
        );
        let without = Work { result: Some(crate::talk::works::WorkResult::default()), ..work };
        assert!(card_of(&without, false, None, None, &panel).card.get("buttons").is_none(), "nothing more to show");
    }

    #[test]
    fn a_tap_carries_a_word_an_option_or_words() {
        let tap = |with: Value, value: Option<Value>| Tap {
            card: "work:1".into(),
            tap: "answer".into(),
            with: Some(with),
            value,
        };
        assert_eq!(reply_of(&tap(json!({"answer": "yes"}), None)).unwrap(), Ok(Answer::Yes));
        assert_eq!(reply_of(&tap(json!({}), Some(json!({"id": "1"})))).unwrap(), Err(Reply::Choice(1)));
        assert_eq!(
            reply_of(&tap(json!({}), Some(json!({"text": " main "})))).unwrap(),
            Err(Reply::Free("main".into()))
        );
        assert!(reply_of(&tap(json!({"answer": "maybe"}), None)).is_err());
    }
}
