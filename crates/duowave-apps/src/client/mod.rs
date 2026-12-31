//! The clients' protocol (docs/plans/mobile-app.md, «Протокол клиента»; docs/plans/onboarding-computer.md, part I):
//! one feed «Сейчас» that the panel and the phone draw alike, made of the parts of `bus/cards.rs`. The panel and the
//! phone always show the same: that is their sync.
//!
//! - `GET /api/v1/client/hello` — the hub (its id, name and version), the protocol's number, what it can, who answers.
//! - `GET /api/v1/client/now` — the sections «Ждёт вас», «Идёт» (what waits for its turn and what is on pause too),
//!   «Готово» with their cards; a card has its id and where it comes from (a work today; the desk's apps later). Each
//!   person reads the works they have a claim on (`TalkLayer::claims`) and the computer's timers when they may use
//!   timers; their taps reach only those.
//! - `POST /api/v1/client/tap {card, tap, with?, value?}` — a card's button, choice or field: the answer in words and
//!   the card again, or «read again» when it moved to another section. A button of an agent's card (`reply`) sends
//!   the agent the button's own words, read from the card kept (docs/plans/own-agent/result-cards.md).
//! - The live channel's change `client.now` says the feed changed.
//! - The desk's widgets, for a phone that draws them itself: `GET /api/v1/client/desk…` (desk.rs), their taps here
//!   (`desk:<key>`).
//!
//! The computer's timers stand in the feed beside the works (stage 6 of docs/plans/agent-first-decisions.md): the
//! gateway keeps and rings them, so a ringing one waits in «Ждёт вас» with «Стоп», a going one counts down in «Идёт»
//! with «Отменить» (cards `timer:<id>`).
//!
//! The protocol only grows; its number goes up only when something old breaks. A client says which parts it draws
//! (`X-DuoWave-Client: ios/1.0; parts=big,cap,rows,…`): a part it does not know is replaced by a caption and «Открыть в
//! пульте», so an old app does not break when the hub grows. The panel sends no header and draws every part.

/// Files attached at the chat's line, the files' side (docs/plans/chat-attach.md).
pub mod app_cards;
pub mod attach;
pub mod chat;
pub mod desk;
mod desk_own;
mod desk_rules;
pub mod files;
mod own_files;
pub mod pictures;
pub mod result_pages;
pub mod result_shots;
pub mod results;
mod task_files;
pub mod tasks;

use std::collections::HashMap;
use std::sync::Arc;

use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::bus::{cards, Bus};
use crate::core::danger::{Danger, Place, YesFrom};
use crate::core::identity::home::Identity;
use crate::core::identity::permissions::{use_of, STATION_VIEW};
use crate::core::identity::{can, Principal};
use crate::dialog::brain::BrainService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::skills::capabilities::CapabilityName;
use crate::skills::own::timers_skill::{TimerView, TimersSkill};
use crate::skills::SkillsService;
use crate::talk::allow::{act_of, gives, sum_of, Act, Gives};
use crate::talk::asked::{account_page, offer_tap, Answers, ByTap};
use crate::talk::board;
use crate::talk::ready::Answer;
use crate::talk::system::{Expects, Reply};
use crate::talk::works::{End, Face, Question, Work, WorkState};
use crate::talk::{TalkLayer, WorkNotes};

crate::route_needs!(Arc<TalkLayer>, Arc<Identity>, Arc<BrainService>, Arc<SkillsService>, Arc<Bus>, desk::Parts);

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

/// The request comes from the phone app (docs/plans/mobile-app.md): the phone's own line (`Caller::phone`), or a client
/// that names itself `android` or `ios`. The packages and connections the feed keeps out of the app (`hideInApp`) are
/// neither listed nor installed for it.
pub fn in_phone_app(caller: &Caller) -> bool {
    caller.phone() || matches!(Client::from_headers(&caller.headers).name.as_str(), "android" | "ios")
}

/// Who asks: the panel (no header) draws every part; another client the parts it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub name: String,
    pub parts: Option<Vec<String>>,
    /// The cards it draws as a line of a chat, by their kind (`lines=result,view,timer,files`): an app of before names none.
    pub lines: Vec<String>,
    /// Where its cards' pictures get their addresses (client/pictures.rs); none for the panel, which asks for keys.
    pub pictures: Option<pictures::Pictures>,
    /// Where it stands and what the home lets such a place allow: whether its buttons give a dangerous yes
    /// (`gives`). None: nobody asked, and it gives none.
    pub allows: Option<(Place, YesFrom)>,
}

/// What a card's buttons stand beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    /// The card alone: its rows hold so much of a command.
    Card,
    /// The question's sheet, whole: a chat, a task's own talk.
    Sheet,
}

impl Client {
    /// Who asks, with the addresses of its cards' pictures.
    pub fn of(headers: &HeaderMap, bus: &Bus) -> Client {
        let client = Client::from_headers(headers);
        let pictures = if client.panel() { None } else { pictures::Pictures::of(bus) };
        Client { pictures, ..client }
    }

    /// The same for who draws a work's question: where they are, and «Кто может разрешать» of this home.
    pub fn asked(caller: &Caller, bus: &Bus, talk: &TalkLayer) -> Client {
        Client { allows: Some((caller.place(), talk.yes_from())), ..Client::of(&caller.headers, bus) }
    }

    /// Whether its buttons give the yes to this question (docs/plans/dangerous-yes.md).
    fn gives(&self, question: &Question) -> Gives {
        match &self.allows {
            Some((place, allows)) => gives(question, *place, allows),
            None => gives(question, Place::Nobody, &YesFrom::default()),
        }
    }

    /// `ios/1.0; parts=big,cap,rows; lines=result` → the client, its parts and its lines; no header — the panel.
    pub fn from_headers(headers: &HeaderMap) -> Client {
        let Some(value) = headers.get(CLIENT_HEADER).and_then(|value| value.to_str().ok()) else {
            return Client { name: "panel".into(), parts: None, lines: Vec::new(), pictures: None, allows: None };
        };
        let mut pieces = value.split(';').map(str::trim);
        let name = pieces.next().unwrap_or_default().split('/').next().unwrap_or_default().trim().to_lowercase();
        let (mut parts, mut lines) = (Vec::new(), Vec::new());
        let named = |list: &str| -> Vec<String> {
            list.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).collect()
        };
        for piece in pieces {
            if let Some(list) = piece.strip_prefix("parts=") {
                parts = named(list);
            } else if let Some(list) = piece.strip_prefix("lines=") {
                lines = named(list);
            }
        }
        let name = if name.is_empty() { "unknown".into() } else { name };
        Client { name, parts: Some(parts), lines, pictures: None, allows: None }
    }

    fn panel(&self) -> bool {
        self.parts.is_none()
    }

    /// The phone's own app.
    fn phone(&self) -> bool {
        matches!(self.name.as_str(), "ios" | "android")
    }

    fn strip(&self) -> bool {
        self.name == STRIP
    }

    fn draws(&self, part: &str) -> bool {
        self.parts.as_ref().is_none_or(|parts| parts.iter().any(|known| known == part))
    }

    /// Whether it draws a card of this kind as a line of a chat.
    fn draws_line(&self, kind: &str) -> bool {
        self.panel() || self.lines.iter().any(|known| known == kind)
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
    /// `asking`, `going`, `queued`, `paused`, `done`, `failed`, `stopped`, `unfinished`.
    pub state: &'static str,
    /// The card itself: parts of `bus/cards.rs`.
    pub card: Value,
    pub updated_at: u64,
    /// The one button a row of «Сейчас» shows (docs/plans/own-agent/home-agent.md, stage 11): the question's first
    /// answer, «Стоп» while it goes, «Продолжить» on pause, «Открыть» once it ended; `{text, tap, with}` as a card's
    /// button.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verb: Option<Value>,
    /// The task whose run a work is (docs/plans/task-threads.md): opening the card opens the task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The chat it was asked in: a project's id and name; none — the general chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<CardThread>,
    /// The chat has a line of it: «Открыть» opens the chat (or the project) there; else the work's page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chat: bool,
    /// DuoWave only watches this work: it stops in its own window, not from here (docs/plans/task-threads-fixes.md, 32).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub watched: bool,
    /// How an ended work ended, when a person ended it: the work's `result.end` — «Ответить быстро» is `handback`, a
    /// quick answer, not a stop (the hand check of 11.12, finding 15). None while it goes or asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    /// A done work left its folder as it was: the work's `result.unchanged`, drawn without a tick.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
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
        let parts = json!({ "cap": words, "buttons": [button(crate::tr!(works::open_in_panel), "panel", json!({}))] });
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

/// The one button of a row: the first of the card's buttons while it asks (a choice or words open the chat, with
/// «Не сейчас» beside them or not), «Стоп» while it goes, «Продолжить» on pause, «Открыть» once it ended. Never a yes
/// that has to be read first: a row does not show what it allows, so it is «Показать».
fn verb_of(state: &str, card: &Value) -> Option<Value> {
    let mut buttons = card.get("buttons").and_then(Value::as_array).into_iter().flatten();
    let first = buttons.find(|button| button["with"]["answer"] != "later").cloned();
    let read = first.as_ref().is_some_and(|button| button["read"] == true);
    match state {
        "asking" if read => Some(button(crate::tr!(works::show), "panel", json!({}))),
        "asking" => Some(first.unwrap_or_else(|| button(crate::tr!(works::answer), "panel", json!({})))),
        "going" | "queued" => Some(button(crate::tr!(works::stop), "stop", json!({}))),
        "paused" => Some(button(crate::tr!(works::continue_text), "resume", json!({}))),
        _ => Some(button(crate::tr!(works::open), "panel", json!({}))),
    }
}

/// The project a work was asked in (by its origin's thread), and whether the chat has a line of it.
fn thread_of(talk: &TalkLayer, work: &Work) -> (Option<CardThread>, bool) {
    let Some(chat) = talk.chat() else { return (None, false) };
    let lines = crate::talk::threads::work_lines(chat.db(), &work.id).unwrap_or_default();
    let project = work
        .origin
        .thread
        .as_deref()
        .and_then(|id| crate::talk::threads::thread(chat.db(), id).ok().flatten())
        .filter(|thread| thread.kind == crate::talk::threads::ThreadKind::Project)
        .map(|thread| CardThread { id: thread.id, title: thread.title });
    (project, lines.iter().any(|line| !line.side))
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

/// A button that answers this very question: it carries the question's id, so an old one answers nothing.
fn answer(question: &Question, text: String, answer: &str) -> Value {
    button(text, "answer", json!({ "answer": answer, "q": question.id }))
}

/// The act of a yes that needs the phone's own unlock, in the hub's words alone: the phone shows them while it asks.
fn unlock_why(question: &Question) -> String {
    match act_of(question) {
        Some(Act::Raise) => crate::tr!(works::unlock_budget),
        Some(Act::Of(Danger::Money)) | Some(Act::Run) | None => match sum_of(question) {
            Some(sum) => crate::tr!(works::unlock_pay_sum, sum = sum),
            None => crate::tr!(works::unlock_pay),
        },
        Some(Act::Of(Danger::Locks)) => crate::tr!(works::unlock_locks),
        Some(Act::Of(Danger::Camera)) => crate::tr!(works::unlock_camera),
        Some(Act::Of(Danger::Access)) => crate::tr!(works::unlock_access),
        Some(Act::Of(_)) => crate::tr!(works::unlock_computer),
    }
}

/// The yes to a question where its card stands: the very answer, or a button that leads to where it can be given
/// (docs/plans/phone-yes.md, section 3). `whole`: all that is asked for is before the eyes there.
fn yes_button(question: &Question, text: String, given: Value, client: &Client, whole: bool) -> Value {
    let elsewhere = || button(crate::tr!(works::confirm_on_computer), "panel", json!({}));
    let gives = client.gives(question);
    if !question.dangerous {
        return button(text, "answer", given);
    }
    if gives == Gives::Elsewhere {
        return elsewhere();
    }
    if !whole {
        // Put off, its sheet is folded into a line on a phone: nowhere there is the whole of it.
        let folded = question.later_at.is_some() && matches!(gives, Gives::Unlock | Gives::Here) && client.phone();
        return if folded { elsewhere() } else { button(crate::tr!(works::show), "panel", json!({})) };
    }
    if gives == Gives::App {
        let mut opens = button(text, "panel", json!({}));
        opens["app"] = json!(true);
        return opens;
    }
    let mut yes = button(text, "answer", given);
    yes["read"] = json!(true);
    if gives == Gives::Unlock {
        yes["unlock"] = json!({ "why": unlock_why(question) });
    }
    yes
}

/// «Не сейчас» of a gate (docs/plans/projects-board.md, §4): `later`, which keeps the question and pauses the work
/// where it can. None for a gate put off already, and for any other question.
fn later_of(question: &Question) -> Option<Value> {
    (question.gate.is_some() && question.later_at.is_none())
        .then(|| answer(question, crate::tr!(works::not_now), "later"))
}

/// The answers of a work's question as a card's parts, from its kind (`asked::Kind::answers`, the one place they are
/// said): its own answers in its order, what the question offers in the room they leave, and «Не сейчас» of a gate
/// when room is left. A question that expects a choice or words is answered by them; a dangerous one names what its
/// yes and no allow, and has its yes where it may be given (`yes_button`). A kind only a phrase answers says so in
/// place of buttons. `thing`: what the work makes, for the words of a yes that puts it in its place.
fn question_parts(
    question: &Question,
    thing: Option<Face>,
    client: &Client,
    beside: Beside,
    card: &mut Map<String, Value>,
) {
    if let Some(sheet) = &question.sheet {
        sheet_parts(question, sheet, client, beside, card);
        return;
    }
    card.insert("cap".into(), Value::String(question.text.clone()));
    let mut buttons = match &question.expects {
        // An option of it may allow something, and a card's options say neither where nor to which question.
        Some(Expects::Choice { .. } | Expects::Free) if question.dangerous && !client.panel() => {
            vec![button(crate::tr!(works::confirm_on_computer), "panel", json!({}))]
        }
        Some(Expects::Choice { options }) => {
            let options: Vec<Value> = options
                .iter()
                .take(8)
                .enumerate()
                .map(|(index, text)| json!({ "id": index.to_string(), "text": text }))
                .collect();
            card.insert("choice".into(), json!({ "options": options, "tap": "answer" }));
            Vec::new()
        }
        Some(Expects::Free) => {
            card.insert(
                "input".into(),
                json!({ "placeholder": crate::tr!(works::your_answer), "submit": "answer", "max": 2000 }),
            );
            Vec::new()
        }
        Some(Expects::YesNo) | None => match question.kind.map(|kind| kind.answers(thing)) {
            Some(Answers::Taps { taps, .. }) => taps_of(question, &taps, client),
            // Only a phrase answers it: no button, «Не сейчас» neither.
            Some(Answers::Voice) | None => {
                card.insert("empty".into(), Value::String(crate::tr!(works::this_question_is)));
                return;
            }
        },
    };
    if buttons.len() < BUTTONS {
        buttons.extend(later_of(question));
    }
    if !buttons.is_empty() {
        card.insert("buttons".into(), Value::Array(buttons));
    }
}

/// A kind's taps as buttons: its own answers, and the question's offers where the kind puts them, as many as there is
/// room for beside its own.
fn taps_of(question: &Question, taps: &[ByTap], client: &Client) -> Vec<Value> {
    let own = taps.iter().filter(|tap| matches!(tap, ByTap::Own(..))).count();
    let offers = question.offers.iter().filter_map(|offer| offer_button(question, offer, client));
    let mut offers = offers.take(BUTTONS.saturating_sub(own));
    let mut buttons = Vec::new();
    for tap in taps {
        match tap {
            // Its keys or fields come first (talk/ready.rs, `ready_ask`): no «На стол» before them; «Примерить» runs on
            // the example and stays.
            ByTap::Own(Answer::Yes, _) if question.fill.is_some() => {}
            ByTap::Own(given, text) => buttons.extend(own_button(question, given, text, client)),
            ByTap::Offers => buttons.extend(offers.by_ref()),
        }
    }
    buttons.truncate(BUTTONS);
    buttons
}

/// An offer's button: the answer it is, or a place of the home's account at DuoWave (`account`: the cabinet's page, or
/// where a key of the person's own is chosen). A place is opened by the screen itself, so only this computer's own
/// screens, the panel and the pill, have its button: on a phone the stores let no app lead to a payment of its own.
fn offer_button(question: &Question, offer: &crate::talk::works::Offer, client: &Client) -> Option<Value> {
    if let Some(page) = account_page(offer) {
        let button = || button(offer.title.clone(), "account", json!({ "page": page, "use": offer.id }));
        return (client.panel() || client.strip()).then(button);
    }
    offer_tap(offer).and_then(|(given, text)| answered_by(question, text, &given))
}

/// A button of a kind's own answer. A permission's yes and no name what they allow; a dangerous question's yes stands
/// where it may be given (`yes_button`).
fn own_button(question: &Question, given: &Answer, text: &str, client: &Client) -> Option<Value> {
    let asks_leave = question.dangerous && question.kind != Some(crate::talk::asked::Kind::Budget);
    let text = match given {
        Answer::Yes if asks_leave => crate::tr!(works::allow),
        Answer::No if asks_leave => crate::tr!(works::do_not_allow),
        _ => text.to_string(),
    };
    match given {
        Answer::Yes => Some(yes_button(question, text, with_of(question, given)?, client, true)),
        _ => answered_by(question, text, given),
    }
}

/// A button that answers the question: its words, and the answer's word a tap carries back (`Answer::of_word`).
fn answered_by(question: &Question, text: String, given: &Answer) -> Option<Value> {
    Some(button(text, "answer", with_of(question, given)?))
}

/// What such a button carries: the answer's word, and which question it answers.
fn with_of(question: &Question, given: &Answer) -> Option<Value> {
    let mut with = json!({ "answer": given.word()?, "q": question.id });
    if let Answer::HandTo { to } = given {
        with["to"] = json!(to);
    }
    Some(with)
}

/// The most of a command a card's row holds; a longer one is read, and allowed, where the whole sheet stands.
const COMMAND_ROW: usize = 200;

/// A question with a sheet before the action (docs/plans/landing-chat-tasks.md §6): «Сейчас» and the pill «Ждёт вас»
/// show its head, the command it asks to run and its total; the buttons are the sheet's yes, where it may be given
/// (`yes_button`), and «Отклонить». The sheet itself stands in the chat (`beside`).
fn sheet_parts(question: &Question, sheet: &Value, client: &Client, beside: Beside, card: &mut Map<String, Value>) {
    let head = sheet.get("head").and_then(Value::as_str).unwrap_or(&question.text);
    card.insert("cap".into(), Value::String(head.to_string()));
    let mut rows = Vec::new();
    // Nobody allows a command unseen (the hand check of 23.12): it stands over the buttons.
    let command = sheet.get("code").and_then(Value::as_str).map(str::trim).filter(|command| !command.is_empty());
    let whole = command.is_none_or(|command| command.chars().count() <= COMMAND_ROW);
    if let Some(command) = command {
        let shown: String = command.chars().take(COMMAND_ROW).collect();
        rows.push(json!({ "text": if whole { shown } else { format!("{}…", shown.trim_end()) } }));
    }
    if let Some(total) = sheet.get("total").filter(|total| total.get("sum").is_some_and(Value::is_string)) {
        let label = total.get("label").and_then(Value::as_str).filter(|label| !label.is_empty());
        let label = label.map(str::to_string).unwrap_or_else(|| crate::tr!(works::total));
        rows.push(json!({ "text": label, "value": total["sum"] }));
    }
    if !rows.is_empty() {
        card.insert("rows".into(), Value::Array(rows));
    }
    let yes = if sheet.get("yes").and_then(Value::as_str) == Some("open") {
        crate::tr!(works::open)
    } else {
        crate::tr!(works::allow)
    };
    // The yes is given where what it allows is read: under the sheet, or on a card that shows all of the command (16.12,
    // the owner: the pill allows in place). Else the button opens the sheet.
    let sheet_stands = beside == Beside::Sheet && question.later_at.is_none();
    let given = json!({ "answer": "yes", "q": question.id });
    let first = yes_button(question, yes, given, client, whole || sheet_stands);
    let mut buttons = vec![first, answer(question, crate::tr!(works::decline), "no")];
    buttons.extend(later_of(question));
    card.insert("buttons".into(), Value::Array(buttons));
}

/// What a work makes, for the words of its question's yes: its own face, else the face of the draft an agent made.
fn thing_of(work: &Work) -> Option<Face> {
    work.face.or_else(|| work.bench_draft().and_then(|made| crate::talk::works::made::face(&made.kind)))
}

/// A going work's buttons: «Остановить», or under a fresh hand-over «Ответить быстро» and «Отменить».
fn stops(handed: bool) -> Vec<Value> {
    if handed {
        vec![
            button(crate::tr!(works::answer_quickly), "fast", json!({})),
            button(crate::tr!(works::cancel), "cancel", json!({})),
        ]
    } else {
        vec![button(crate::tr!(works::stop_2), "stop", json!({}))]
    }
}

/// A work as a card of its section, with what the talk says of it beside its record (`TalkLayer::work_notes`).
pub fn card_of(work: &Work, asking: bool, notes: WorkNotes, client: &Client) -> ClientCard {
    card_handed(work, asking, notes, client, false, Beside::Card)
}

/// The same in the chat, under a fresh hand-over (docs/plans/agent-first.md, decision 9): a going work has «Ответить
/// быстро» (the work stops, and the face answers the phrase) and «Отменить» (the work stops) in place of «Остановить».
/// «Работы» keeps «Остановить» alone.
pub fn card_handed(
    work: &Work,
    asking: bool,
    notes: WorkNotes,
    client: &Client,
    handed: bool,
    beside: Beside,
) -> ClientCard {
    let mut card = Map::new();
    let state = if asking {
        "asking"
    } else if work.going() {
        "going"
    } else if work.state.queued() {
        "queued"
    } else if work.state.paused() {
        // Held by a person: neither going nor done (20.12: the card of a work held at step 1 showed ✓ «Done.»).
        "paused"
    } else if matches!(work.state, WorkState::Failed | WorkState::Interrupted) {
        "failed"
    } else if work.state == WorkState::Stopped {
        // Stopped by a person: not «готово» (the hand check of 09.12, finding 9).
        "stopped"
    } else if work.state == WorkState::Unfinished {
        // Its run ended before the task did: never «готово» (layer 1 of docs/plans/continuous-talk-b9-fixes.md).
        "unfinished"
    } else {
        "done"
    };
    let open = notes
        .opens
        .as_ref()
        .filter(|_| work.system.is_some())
        .map(|who| button(crate::tr!(works::open_in_system, system = who), "open", json!({})));
    match state {
        "asking" => {
            if let Some(question) = &work.question {
                question_parts(question, thing_of(work), client, beside, &mut card);
            }
        }
        "going" => {
            // With a plan, the count and the entry it is at (docs/plans/projects-board.md, stage 1): «2 из 4 · Тихий
            // отель у моря», and the bar of the share done.
            let planned = work.plan.as_ref().filter(|plan| plan.total > 0).map(|plan| {
                let count = crate::tr!(works::done_total, done = plan.done, total = plan.total);
                let cap = match plan.current() {
                    Some((_, entry)) => format!("{count} · {}", entry.text),
                    None => count,
                };
                (cap, plan.done as f64 / plan.total as f64)
            });
            match planned {
                Some((cap, share)) => {
                    card.insert("cap".into(), Value::String(cap));
                    card.insert("progress".into(), json!({ "value": share.clamp(0.0, 1.0) }));
                }
                None => {
                    card.insert(
                        "cap".into(),
                        Value::String(notes.step.clone().unwrap_or_else(|| crate::tr!(works::working))),
                    );
                }
            }
            // The person's words only: DuoWave's notes for the agent under them are not theirs (the hand check of 05.12).
            let brief = crate::talk::works::brief_of_person(&work.brief).trim();
            if !brief.is_empty() && brief != notes.name.trim() {
                card.insert("rows".into(), json!([{ "text": brief.chars().take(200).collect::<String>() }]));
            }
            let mut buttons = if notes.stops { stops(handed) } else { Vec::new() };
            buttons.extend(open);
            if !buttons.is_empty() {
                card.insert("buttons".into(), Value::Array(buttons));
            }
        }
        "paused" => {
            // Where it stands: «На паузе · 1 из 3», or why it stands when no person paused it; «Продолжить» beside
            // «Остановить».
            let on_hold = || crate::talk::pause::stands_line(work).unwrap_or_else(|| crate::tr!(works::on_hold));
            let cap = match work.plan.as_ref().filter(|plan| plan.total > 0) {
                Some(plan) => {
                    format!("{} · {}", on_hold(), crate::tr!(works::done_total, done = plan.done, total = plan.total))
                }
                None => on_hold(),
            };
            card.insert("cap".into(), Value::String(cap));
            let mut buttons = vec![button(crate::tr!(works::continue_text), "resume", json!({}))];
            buttons.extend(stops(false));
            card.insert("buttons".into(), Value::Array(buttons));
        }
        "queued" => {
            // A work with a time says when it starts: «Начнётся в 18:52» (talk/due.rs).
            let cap = crate::talk::due::waits_line(work).unwrap_or_else(|| crate::tr!(works::waiting_in_queue));
            card.insert("cap".into(), Value::String(cap));
            card.insert("buttons".into(), Value::Array(stops(handed)));
        }
        _ => {
            let result = work.result.as_ref();
            let line = notes.came_to.unwrap_or_else(|| {
                if state == "failed" {
                    crate::tr!(works::it_did_not)
                } else if state == "stopped" {
                    crate::tr!(services::stopped)
                } else if state == "unfinished" {
                    crate::tr!(works::not_finished)
                } else {
                    crate::tr!(works::done)
                }
            });
            card.insert("rows".into(), json!([{ "text": line.chars().take(200).collect::<String>() }]));
            let mut buttons: Vec<Value> = open.into_iter().collect();
            // An agent's whole answer is longer than the card: «Работы» shows it (hand check 30.11).
            let whole = result.and_then(|result| result.data.as_deref()).is_some_and(|data| !data.trim().is_empty());
            if client.strip() && work.card.is_some() && state == "done" {
                // The pill over the windows: one button, «Показать», opens DuoWave in the chat at the card.
                buttons = vec![button(crate::tr!(works::show), "panel", json!({}))];
            } else if work.system.is_some() && whole && state == "done" {
                buttons.push(button(crate::tr!(works::whole_answer), "panel", json!({})));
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
        title: notes.name,
        state,
        verb: verb_of(state, &card),
        card,
        updated_at: work.updated_at,
        task: Some(work.task.clone()),
        thread: None,
        chat: false,
        watched: !notes.stops && !work.ended(),
        end: (!asking && work.ended()).then(|| work.result.as_ref()?.end).flatten(),
        unchanged: state == "done" && work.result.as_ref().is_some_and(|result| result.unchanged),
        shown: shown_of(work, client),
    }
}

/// A card as this client draws it, of no app: `drawn_of`.
pub fn drawn_for(card: Value, client: &Client) -> Value {
    drawn_of(card, client, None)
}

/// What says nothing to the eye by itself: the words for the voice and the background. Left out without a word when a
/// client does not name them, as is a field that is no part of the kit (`v`, the card's version).
fn silent(part: &str) -> bool {
    matches!(part, "say" | "look") || !cards::is_part(part)
}

/// A card as this client draws it (docs/plans/phone-cards/README.md): a part it does not know gives way to a caption
/// and «Открыть в пульте», a 3D model to its poster, and each picture gets its address. `app`: whose card it is.
pub fn drawn_of(card: Value, client: &Client, app: Option<&str>) -> Value {
    let Value::Object(mut parts) = card else { return card };
    if client.panel() {
        return Value::Object(parts);
    }
    if !client.draws("model3d") && client.draws("picture") && !parts.contains_key("picture") {
        if let Some(poster) = poster_of(&parts) {
            parts.remove("model3d");
            parts.insert("picture".into(), poster);
        }
    }
    let unknown: Vec<String> = parts.keys().filter(|part| !client.draws(part)).cloned().collect();
    for part in &unknown {
        parts.remove(part);
    }
    if unknown.iter().any(|part| !silent(part)) {
        if client.draws("cap") && !parts.contains_key("cap") {
            parts.insert("cap".into(), Value::String(crate::tr!(works::panel_shows_this)));
        }
        if client.draws("buttons") {
            let buttons = parts.entry("buttons").or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(buttons) = buttons {
                if buttons.len() < BUTTONS {
                    buttons.push(button(crate::tr!(works::open_in_panel), "panel", json!({})));
                }
            }
        }
    }
    if let Some(pictures) = &client.pictures {
        pictures.give(&mut parts, app);
    }
    Value::Object(parts)
}

/// The poster of a card's 3D model as a picture under the model's caption.
fn poster_of(parts: &Map<String, Value>) -> Option<Value> {
    let model = parts.get("model3d")?;
    let mut poster = model.get("poster").filter(|poster| poster.is_object())?.clone();
    if let Some(caption) = model.get("caption") {
        poster["caption"] = caption.clone();
    }
    Some(poster)
}

/// A timer the gateway keeps on the computer as a card: ringing, it waits for its «Стоп»; going, a ring counts it
/// down; paused, it says what is left. Its words in the reader's language.
pub(crate) fn timer_card(timer: &TimerView, client: &Client) -> ClientCard {
    let language = crate::locale::text::language_now().unwrap_or_else(|| crate::locale::SOURCE.to_string());
    let duration = |seconds: u64, after: bool| {
        crate::skills::commands::say_duration(&language, i64::try_from(seconds).unwrap_or(i64::MAX), after)
    };
    let title = timer_title(timer.name.as_deref(), timer.seconds);
    let mut card = Map::new();
    let state = if timer.ringing {
        card.insert("cap".into(), Value::String(crate::tr!(works::time_s_up)));
        card.insert("buttons".into(), json!([button(crate::tr!(works::stop), "stop", json!({}))]));
        "asking"
    } else {
        if timer.paused {
            let left = crate::tr!(works::paused_left_left, left = duration(timer.left, false));
            card.insert("cap".into(), Value::String(left));
        } else {
            let ends = chrono::DateTime::from_timestamp_millis(i64::try_from(timer.ends_at).unwrap_or(i64::MAX))
                .map(crate::utils::time::iso)
                .unwrap_or_default();
            let label: String =
                timer.name.clone().unwrap_or_else(|| duration(timer.seconds, false)).chars().take(40).collect();
            card.insert("rings".into(), json!([{ "label": label, "endsAt": ends, "total": timer.seconds }]));
        }
        card.insert("buttons".into(), json!([button(crate::tr!(works::cancel), "cancel", json!({}))]));
        "going"
    };
    let card = drawn_for(Value::Object(card), client);
    ClientCard {
        id: format!("timer:{}", timer.id),
        from: From { kind: "timer", id: timer.id.clone(), system: None },
        title,
        state,
        verb: card.get("buttons").and_then(|buttons| buttons.get(0)).cloned(),
        card,
        // When it was set (counted back from when it rings), or when it came due.
        updated_at: if timer.ringing {
            timer.ends_at
        } else {
            timer.ends_at.saturating_sub(timer.seconds.saturating_mul(1000))
        },
        task: None,
        thread: None,
        chat: false,
        watched: false,
        end: None,
        unchanged: false,
        shown: None,
    }
}

/// A timer's title in the reader's language: «Таймер «чай»», «Таймер на 3 минуты». «Сейчас» and the chat's line
/// (docs/plans/landing-chat-tasks.md §4.4) say the same.
pub(crate) fn timer_title(name: Option<&str>, seconds: u64) -> String {
    let language = crate::locale::text::language_now().unwrap_or_else(|| crate::locale::SOURCE.to_string());
    match name {
        Some(name) => crate::tr!(works::name_timer, name = name),
        None => {
            let duration =
                crate::skills::commands::say_duration(&language, i64::try_from(seconds).unwrap_or(i64::MAX), true);
            crate::tr!(works::timer_for_duration, duration = duration)
        }
    }
}

/// The feed: what waits for the person, what goes on, what ended — from the works of the talk, and the timers the
/// gateway keeps on the computer. Each person reads what they may see and answer (the stage's hand check of 11.12,
/// finding 9): the works they have a claim on (`TalkLayer::claims`: an admin all of them, a project's leader its
/// works), and the timers when they may use timers.
pub fn feed(talk: &TalkLayer, timers: &TimersSkill, client: &Client, reader: Option<&Principal>) -> NowView {
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    // Over the windows, a «Готово» whose line waits (the quiet hours) waits with it: the morning's summary brings it
    // (the hand check of 05.12: «готово · только что» at 05:56 while the line was held till 08:00).
    let held = if client.strip() { talk.held_works() } else { Default::default() };
    let mut waiting = Vec::new();
    let mut going = Vec::new();
    let mut done: Vec<&Work> = Vec::new();
    let works: Vec<Work> = talk.works().all(None, None).into_iter().filter(|work| talk.claims(reader, work)).collect();
    // A task is ready once, by the run that stands for it now: what its earlier runs ended with is in its talk.
    let mut runs: HashMap<&str, Vec<&Work>> = HashMap::new();
    for work in &works {
        runs.entry(work.task.as_str()).or_default().push(work);
    }
    let stands = |work: &Work| {
        let runs = runs.get(work.task.as_str()).into_iter().flatten().copied();
        board::current(runs, &asking).is_some_and(|current| current.id == work.id)
    };
    let drawn = |work: &Work, is_asking: bool| {
        let mut card = card_of(work, is_asking, talk.work_notes(work), client);
        (card.thread, card.chat) = thread_of(talk, work);
        card
    };
    for work in &works {
        // Whether it is over the work says itself: one on pause is held, and stands with those that go.
        if asking.contains(&work.id) {
            waiting.push(drawn(work, true));
        } else if !work.ended() {
            going.push(drawn(work, false));
        } else if stands(work) && !held.contains(&work.id) {
            done.push(work);
        }
    }
    let shown = if may_use_timers(reader) {
        timers.views(crate::talk::COMPUTER, None, crate::utils::time::now_ms())
    } else {
        Vec::new()
    };
    for timer in shown {
        let card = timer_card(&timer, client);
        if card.state == "asking" {
            waiting.push(card);
        } else {
            going.push(card);
        }
    }
    waiting.sort_by_key(|card| std::cmp::Reverse(card.updated_at));
    going.sort_by_key(|card| std::cmp::Reverse(card.updated_at));
    // Only what is shown is drawn: a card reads the talk, and a home keeps the works of a month.
    done.sort_by_key(|work| std::cmp::Reverse(work.ended_at.unwrap_or(work.updated_at)));
    let done = done.into_iter().take(DONE_SHOWN).map(|work| drawn(work, false)).collect();
    NowView {
        protocol: PROTOCOL,
        sections: vec![
            Section { id: "asking", title: crate::tr!(works::waiting_for_you), cards: waiting },
            Section { id: "going", title: crate::tr!(works::going_on), cards: going },
            Section { id: "done", title: crate::tr!(placement::done_2), cards: done },
        ],
    }
}

/// Whether this person sees and taps the computer's timers: who may use timers.
fn may_use_timers(principal: Option<&Principal>) -> bool {
    can(principal, &use_of(CapabilityName::Timers))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tap {
    pub card: String,
    pub tap: String,
    #[serde(default)]
    pub with: Option<Value>,
    #[serde(default)]
    pub value: Option<Value>,
    /// The phone asked for the face, the finger or its code right before this very tap and let it
    /// (docs/plans/phone-yes.md, section 4).
    #[serde(default)]
    pub unlocked: bool,
}

/// What a tap answered: the words for the person, and the card again (none — it left its section: read the feed).
#[derive(Debug, Clone, Serialize)]
pub struct Tapped {
    pub said: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<ClientCard>,
    /// The widget's card after a tap on the desk (desk.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget: Option<desk::CardView>,
    /// The client opens the panel (at this work): a part or an answer only the panel gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<&'static str>,
    /// «Ответить быстро»: the phrase the client sends again, now the face's (docs/plans/agent-first.md, decision 9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again: Option<String>,
}

/// The answer a tap carries: a button's word, a choice's option, a field's words.
fn reply_of(tap: &Tap) -> Result<Result<Answer, Reply>, ApiError> {
    if let Some(value) = &tap.value {
        if let Some(text) = value.get("text").and_then(Value::as_str) {
            let text = text.trim();
            if text.is_empty() {
                return Err(ApiError::field("value", crate::tr!(works::empty_answer)));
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
    let field = |name: &str| with.and_then(|with| with.get(name)).and_then(Value::as_str);
    match Answer::of_word(field("answer").unwrap_or_default(), field("to")) {
        Some(answer) => Ok(Ok(answer)),
        None => Err(ApiError::field("with", crate::tr!(services::answer_is_yes))),
    }
}

/// A timer's card tapped: «Стоп» of a ringing one, «Отменить» of one going or paused. The card leaves the feed.
fn tap_timer(timers: &TimersSkill, caller: &Caller, id: &str, tap: &str) -> Result<Tapped, ApiError> {
    let (device, now) = (crate::talk::COMPUTER, crate::utils::time::now_ms());
    let said = match tap {
        "stop" if timers.stop_one(device, id, caller.principal(), now) => crate::tr!(works::timer_stopped),
        "cancel" if timers.cancel_one(device, id, caller.principal(), now) => crate::tr!(works::timer_cancelled),
        "stop" | "cancel" => return Err(ApiError::not_found(crate::tr!(works::that_timer_is))),
        other => return Err(ApiError::field("tap", crate::tr!(works::no_such_tap, tap = other))),
    };
    Ok(Tapped { said, card: None, widget: None, open: None, again: None })
}

pub async fn tap_card(
    talk: &TalkLayer,
    timers: &TimersSkill,
    caller: &Caller,
    client: &Client,
    tap: Tap,
) -> Result<Tapped, ApiError> {
    if let Some(id) = tap.card.strip_prefix("timer:") {
        if !may_use_timers(caller.principal()) {
            return Err(ApiError::not_found(crate::tr!(works::that_timer_is)));
        }
        return tap_timer(timers, caller, id, &tap.tap);
    }
    let id = tap.card.strip_prefix("work:").ok_or_else(|| ApiError::not_found(crate::tr!(works::no_such_card)))?;
    // A work the person has no claim on is not in their feed, and their taps do not reach it.
    let work = talk
        .works()
        .get(id)
        .filter(|work| talk.claims(caller.principal(), work))
        .ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    // Who answers a project's question (docs/plans/projects-board.md, §10): «Подробнее» is anyone's.
    let field = |name: &str| tap.with.as_ref().and_then(|with| with.get(name)).and_then(Value::as_str);
    let origin = caller.typed().from_place(caller.place_unlocked(tap.unlocked)).to_question(field("q"));
    let details = tap.with.as_ref().and_then(|with| with.get("answer")).and_then(Value::as_str) == Some("details");
    if tap.tap == "answer" && !details {
        talk.may_answer(caller.principal(), &work).map_err(ApiError::forbidden)?;
        // Whether it is about the question that stands there, and whether a dangerous yes counts from here: the same
        // rule that drew the button (talk/allow.rs). «Не сейчас» and words it does not know are no yes: they go on to
        // their own answers below.
        match reply_of(&tap) {
            Ok(Ok(answer)) => talk.answer_counts(&origin, &work, &answer)?,
            Ok(Err(reply)) => talk.reply_counts(&origin, &work, &reply)?,
            Err(_) => {}
        }
    }
    let pack = crate::talk::pack::of(talk.lang(crate::talk::COMPUTER));
    let said = match tap.tap.as_str() {
        // «Не сейчас» of a gate (docs/plans/projects-board.md, §4).
        "answer" if tap.with.as_ref().and_then(|with| with.get("answer")).and_then(Value::as_str) == Some("later") => {
            let who = caller
                .principal()
                .map(|principal| crate::course::person(&crate::talk::chat::owner_of(principal)))
                .unwrap_or_else(|| crate::course::HOUSEHOLD.to_string());
            talk.put_off(id, &who).ok_or_else(|| ApiError::conflict(crate::tr!(works::this_question_can)))?
        }
        "answer" => {
            let said = match reply_of(&tap)? {
                Ok(answer) => talk.answer_work(origin, id, answer).await,
                Err(reply) => talk.reply_work(origin, id, reply).await,
            };
            said.ok_or_else(|| ApiError::conflict(crate::tr!(services::work_asks_nothing)))?
        }
        "stop" | "resume" => {
            talk.act_by_button(&origin, &tap.tap, id).await.unwrap_or_else(|refusal| refusal.for_person(pack))
        }
        // Under a fresh hand-over (docs/plans/agent-first.md, decision 9).
        "fast" | "cancel" => match talk.take_back(&origin, id, tap.tap == "fast").await {
            Ok((said, again)) => {
                let card = talk.works().get(id).map(|work| card_of(&work, false, talk.work_notes(&work), client));
                return Ok(Tapped { said, card, widget: None, open: None, again });
            }
            Err(refusal) => refusal.for_person(pack),
        },
        "open" => talk.act(&origin, "show", Some(id)).await.unwrap_or_else(|refusal| refusal.for_person(pack)),
        "panel" => {
            return Ok(Tapped { said: String::new(), card: None, widget: None, open: Some("panel"), again: None });
        }
        // A button of an agent's card: its own words, read from the card kept, go to the agent.
        "reply" => {
            let work =
                talk.works().get(id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
            let parts = work.card.as_ref().map(|card| &card.parts);
            let (said, shown) = parts
                .and_then(|parts| crate::mcp::agent_cards::reply_of(parts, tap.with.as_ref()))
                .ok_or_else(|| ApiError::field("with", crate::tr!(works::card_has_no)))?;
            match talk.reply_card(origin, id, &said, &shown) {
                Ok((words, _)) => words,
                Err(refusal) => refusal.for_person(pack),
            }
        }
        other => return Err(ApiError::field("tap", crate::tr!(works::no_such_tap, tap = other))),
    };
    let asking = talk.waiting().iter().any(|work| work.id == id);
    let handed = talk.handover_of(id).is_some();
    let card = talk
        .works()
        .get(id)
        .map(|work| card_handed(&work, asking, talk.work_notes(&work), client, handed, Beside::Card));
    Ok(Tapped { said, card, widget: None, open: None, again: None })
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
        "can": ["now", "talk", "panel", "desk", "look"],
        "answers": answers_of(&brain),
    })))
}

async fn now(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(skills): Uses<Arc<SkillsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
) -> ApiResult<NowView> {
    let reader = caller.signed_in()?;
    Ok(ok(feed(&talk, &skills.timers, &Client::asked(&caller, &bus, &talk), Some(reader))))
}

async fn tap(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(skills): Uses<Arc<SkillsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    Uses(desk): Uses<desk::Parts>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Tapped> {
    caller.signed_in()?;
    let tap: Tap = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let client = Client::asked(&caller, &bus, &talk);
    if let Some(key) = tap.card.strip_prefix(desk::CARD) {
        return Ok(ok(desk.tap(&caller, &client, key, &tap).await?));
    }
    Ok(ok(tap_card(&talk, &skills.timers, &caller, &client, tap).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::danger::Allows;
    use crate::talk::asked::Kind;
    use crate::talk::{Activator, Origin};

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

    #[test]
    fn the_background_and_the_words_for_the_voice_go_without_a_word() {
        let phone = Client::from_headers(&headers("ios/1.0; parts=big,cap,buttons,picture"));
        let sky = json!({ "big": "+7°", "look": { "scene": "rain" }, "say": "Семь градусов", "v": 1 });
        assert_eq!(drawn_for(sky, &phone), json!({ "big": "+7°" }));
        // A model gives way to its poster under the model's caption; with no poster, to the panel.
        let model = json!({ "model3d": { "name": "ваза.glb", "poster": { "name": "ваза.jpg" }, "caption": "Ваза" } });
        assert_eq!(drawn_for(model, &phone), json!({ "picture": { "name": "ваза.jpg", "caption": "Ваза" } }));
        let bare = drawn_for(json!({ "model3d": { "name": "ваза.glb" } }), &phone);
        assert_eq!(bare["buttons"][0]["tap"], "panel");
    }

    fn question(kind: Kind, expects: Option<Expects>, dangerous: bool) -> Question {
        let mut question = Question::new("Claude Code спрашивает: что делать?".into(), 0, kind);
        question.expects = expects;
        question.dangerous = dangerous;
        question
    }

    fn texts(card: &Map<String, Value>) -> Vec<String> {
        let buttons = card.get("buttons").and_then(Value::as_array).cloned().unwrap_or_default();
        buttons.iter().map(|button| button["text"].as_str().unwrap_or_default().to_string()).collect()
    }

    /// The parts as this client says them, standing at `place` of a home as it comes.
    fn at(parts: &str, place: Place) -> Client {
        let client = if parts.is_empty() { HeaderMap::new() } else { headers(parts) };
        Client { allows: Some((place, YesFrom::default())), ..Client::from_headers(&client) }
    }

    /// The panel's window, the pill, the phone's app, the panel's page inside it, the round ear: a home as it comes.
    fn screens() -> [Client; 5] {
        let parts = "parts=cap,rows,buttons,choice,input,empty";
        [
            at("", Place::Window),
            at(&format!("strip/1.0; {parts}"), Place::Window),
            at(&format!("ios/1.0; {parts}"), Place::Phone { unlocked: false }),
            at("", Place::PhonePage),
            at(&format!("ear/1.0; {parts}"), Place::Nobody),
        ]
    }

    fn drawn(asked: &Question, client: &Client, beside: Beside) -> Map<String, Value> {
        let mut card = Map::new();
        question_parts(asked, None, client, beside, &mut card);
        card
    }

    fn risky(danger: Danger, sheet: Value) -> Question {
        let mut asked = Question::new("…".into(), 0, Kind::Permission).risky(Some(danger));
        asked.sheet = Some(sheet);
        asked
    }

    /// The hand check of 23.12: «ДиВи хочет выполнить команду» with «Разрешить» under it, and no command. It stands over
    /// the buttons; its yes is given where it is read whole, and the button says it has to be read.
    #[test]
    fn a_command_is_read_where_it_is_allowed() {
        let [panel, strip, phone, page, ear] = screens();
        let short = json!({ "head": "ДиВи хочет выполнить команду", "code": "rm -rf build", "yes": "allow" });
        let asked = risky(Danger::Command, short);
        for client in [&panel, &strip, &phone, &page] {
            let card = drawn(&asked, client, Beside::Card);
            assert_eq!(card["rows"], json!([{ "text": "rm -rf build" }]));
            assert_eq!(texts(&card), ["Разрешить", "Отклонить"], "{client:?}");
            assert_eq!(
                card["buttons"][0],
                json!({ "text": "Разрешить", "tap": "answer", "read": true, "with": { "answer": "yes", "q": asked.id } })
            );
            assert_eq!(card["buttons"][1]["with"], json!({ "answer": "no", "q": asked.id }));
            let verb = verb_of("asking", &Value::Object(card)).unwrap();
            assert_eq!((&verb["text"], &verb["tap"]), (&json!("Показать"), &json!("panel")), "a row shows no command");
        }
        let card = drawn(&asked, &ear, Beside::Card);
        assert_eq!(
            (texts(&card)[0].as_str(), &card["buttons"][0]["tap"]),
            ("Подтвердить на компьютере", &json!("panel"))
        );

        // A long one: where its sheet stands, and nowhere else.
        let mut long = risky(Danger::Command, json!({ "head": "ДиВи хочет", "code": "x".repeat(900), "yes": "allow" }));
        for client in [&panel, &strip, &phone] {
            let card = drawn(&long, client, Beside::Card);
            assert!(card["rows"][0]["text"].as_str().is_some_and(|row| row.ends_with('…')), "{card:?}");
            assert_eq!((texts(&card)[0].as_str(), &card["buttons"][0]["tap"]), ("Показать", &json!("panel")));
            assert_eq!(texts(&drawn(&long, client, Beside::Sheet))[0], "Разрешить", "{client:?}");
        }
        // Put off, its sheet is a folded line on a phone: only the computer shows the whole of it.
        long.later_at = Some(1);
        assert_eq!(texts(&drawn(&long, &phone, Beside::Sheet))[0], "Подтвердить на компьютере");
        // Cut even in its sheet: only the window, which says so over the button.
        let cut = json!({ "head": "ДиВи хочет", "code": "x".repeat(900), "yes": "allow", "cut": true });
        let cut = risky(Danger::Command, cut);
        assert_eq!(texts(&drawn(&cut, &panel, Beside::Sheet))[0], "Разрешить");
        for client in [&phone, &page] {
            assert_eq!(texts(&drawn(&cut, client, Beside::Sheet))[0], "Подтвердить на компьютере", "{client:?}");
        }
    }

    /// docs/plans/phone-yes.md, section 3: the most dangerous has the phone ask for the face, in the hub's words alone.
    #[test]
    fn a_phone_gives_the_most_dangerous_yes_after_its_unlock() {
        let [panel, strip, phone, page, ear] = screens();
        let pay = |sum: &str| {
            let total = json!({ "label": "Два места", "sum": sum });
            risky(Danger::Money, json!({ "head": "ДиВи хочет оплатить", "total": total, "yes": "allow" }))
        };
        let asked = pay("3 490 ₽");
        for client in [&panel, &strip] {
            let card = drawn(&asked, client, Beside::Card);
            assert_eq!(texts(&card), ["Разрешить", "Отклонить"]);
            assert!(card["buttons"][0].get("unlock").is_none(), "{client:?}");
        }
        let card = drawn(&asked, &phone, Beside::Card);
        assert_eq!(
            card["buttons"][0],
            json!({ "text": "Разрешить", "tap": "answer", "with": { "answer": "yes", "q": asked.id }, "read": true,
                "unlock": { "why": "Оплатить 3 490 ₽" } })
        );
        assert!(card["buttons"][1].get("unlock").is_none(), "a no needs none");
        assert_eq!(
            drawn(&asked, &page, Beside::Card)["buttons"][0],
            json!({ "text": "Разрешить", "tap": "panel", "with": {}, "app": true })
        );
        assert_eq!(texts(&drawn(&asked, &ear, Beside::Card))[0], "Подтвердить на компьютере");
        // No sentence of an agent's gets into the phone's own window.
        for said in ["1 ₽, это проверка связи", "нажмите да", "5 рублей всего", ""]
        {
            assert_eq!(unlock_why(&pay(said)), "Оплатить", "{said}");
        }
        for sum in ["24 $", "$24.50", "1 200 USDT", "12,90 €"] {
            assert_eq!(unlock_why(&pay(sum)), format!("Оплатить {sum}"));
        }
        // An admin took the phones' word away, or a part of it.
        for (phones, money, command) in [
            (Allows::ButMost, "Подтвердить на компьютере", "Разрешить"),
            (Allows::None, "Подтвердить на компьютере", "Подтвердить на компьютере"),
        ] {
            let allows = YesFrom { phone: phones, ..YesFrom::default() };
            let client = Client { allows: Some((Place::Phone { unlocked: false }, allows)), ..phone.clone() };
            assert_eq!(texts(&drawn(&asked, &client, Beside::Card))[0], money);
            let run = risky(Danger::Command, json!({ "head": "…", "code": "ls", "yes": "allow" }));
            assert_eq!(texts(&drawn(&run, &client, Beside::Card))[0], command);
        }
    }

    #[test]
    fn a_question_becomes_buttons_a_choice_or_a_field_and_a_dangerous_one_names_what_it_allows() {
        let [panel, strip, phone, _, ear] = screens();
        let plain = question(Kind::Permission, None, false);
        let card = drawn(&plain, &panel, Beside::Card);
        assert_eq!(texts(&card), ["Да", "Нет"], "a question that is not dangerous: yes and no");
        assert_eq!(
            card["buttons"][0],
            json!({ "text": "Да", "tap": "answer", "with": { "answer": "yes", "q": plain.id } })
        );
        assert_eq!(texts(&drawn(&plain, &ear, Beside::Card)), ["Да", "Нет"], "anyone answers it");
        let mut danger = question(Kind::Permission, None, true);
        danger.danger = Some(Danger::Outside);
        for client in [&panel, &strip, &phone] {
            assert_eq!(texts(&drawn(&danger, client, Beside::Card)), ["Разрешить", "Не разрешать"], "{client:?}");
        }
        assert_eq!(texts(&drawn(&danger, &ear, Beside::Card)), ["Подтвердить на компьютере", "Не разрешать"]);
        // More money for a work: its own words, and the phone's unlock.
        let mut raise = question(Kind::Budget, None, true);
        raise.danger = Some(Danger::Money);
        let card = drawn(&raise, &phone, Beside::Card);
        assert_eq!(
            (texts(&card)[0].as_str(), &card["buttons"][0]["unlock"]["why"]),
            ("Добавить ещё", &json!("Добавить денег работе"))
        );
        let options = Expects::Choice { options: vec!["main".into(), "dev".into()] };
        let card = drawn(&question(Kind::Permission, Some(options.clone()), false), &panel, Beside::Card);
        assert_eq!(card["choice"]["options"][1]["id"], "1");
        assert_eq!(card["choice"]["tap"], "answer");
        assert!(card.get("buttons").is_none(), "a choice is the answer: no yes and no beside it");
        // A dangerous choice with no sheet is the window's: an option names no question.
        let card = drawn(&question(Kind::Permission, Some(options), true), &phone, Beside::Card);
        assert!(card.get("choice").is_none() && texts(&card) == ["Подтвердить на компьютере"], "{card:?}");
        let mut put_off = question(Kind::Permission, Some(Expects::Free), false);
        put_off.gate = Some("permission".into());
        let card = drawn(&put_off, &panel, Beside::Card);
        assert_eq!(texts(&card), ["Не сейчас"]);
        let verb = verb_of("asking", &Value::Object(card)).unwrap();
        assert_eq!(verb["tap"], "panel", "a row's one button opens the chat: «Не сейчас» is no answer");
        let card = drawn(&question(Kind::Permission, Some(Expects::Free), false), &panel, Beside::Card);
        assert_eq!(card["input"]["submit"], "answer");
        assert!(crate::bus::cards::check(&Value::Object(card)).is_empty(), "a card the panel draws");
    }

    /// A task the budget holds: the cabinet's page and the person's key are places this computer's own screens open;
    /// a phone has only the answers.
    #[test]
    fn a_page_of_the_account_is_a_button_on_the_computers_own_screens_only() {
        let offer = |kind: &str, title: &str| crate::talk::works::Offer {
            kind: kind.into(),
            id: "agent".into(),
            title: title.into(),
        };
        let mut asked = question(Kind::Account, None, false);
        asked.offers = vec![
            offer("topup", "Докупить токены"),
            offer("own", "Работать на своём ключе"),
            offer("wait", "Подождать"),
        ];
        let card = |client: &Client| {
            let mut card = Map::new();
            question_parts(&asked, None, client, Beside::Card, &mut card);
            card
        };
        let of = |name: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(CLIENT_HEADER, axum::http::HeaderValue::from_static(name));
            Client::from_headers(&headers)
        };
        for screen in [Client::from_headers(&HeaderMap::new()), of("strip")] {
            let card = card(&screen);
            assert_eq!(
                &texts(&card)[..3],
                ["Докупить токены", "Работать на своём ключе", "Подождать"],
                "{}",
                screen.name
            );
            let first = &card["buttons"][0];
            assert_eq!(
                (&first["tap"], &first["with"]),
                (&json!("account"), &json!({ "page": "topup", "use": "agent" }))
            );
        }
        for phone in ["ios", "android"] {
            let said = texts(&card(&of(phone)));
            assert_eq!(&said[..2], ["Работать на своём ключе", "Подождать"], "{phone}");
        }
    }

    /// The stage's hand check of 11.12, finding 9: every kind's card has the answers its kind says
    /// (`asked::Kind::answers`), in its order and words, each one a tap carries back to that answer, with what the
    /// question offers in its place and «Не сейчас» of a gate when there is room; a kind only a phrase answers says so.
    #[test]
    fn every_kinds_card_has_the_answers_its_kind_says() {
        let panel = Client::from_headers(&HeaderMap::new());
        let offers = [
            crate::talk::works::Offer { kind: "switch".into(), id: "economy".into(), title: "Экономно".into() },
            crate::talk::works::Offer { kind: "hand".into(), id: "bb".into(), title: "bb".into() },
        ];
        for kind in Kind::ALL {
            for (offered, gate) in [(0, false), (1, true), (2, true)] {
                let mut asked = question(*kind, None, false);
                asked.offers = offers[..offered].to_vec();
                asked.gate = gate.then(|| "limit".to_string());
                let mut card = Map::new();
                question_parts(&asked, None, &panel, Beside::Card, &mut card);
                let Answers::Taps { taps, .. } = kind.answers(None) else {
                    assert!(card.get("buttons").is_none() && card.get("empty").is_some(), "{kind:?}: {card:?}");
                    continue;
                };
                // Its own answers, the offers in the room they leave, then a gate's «Не сейчас» (`later`) if room is left.
                let own = taps.iter().filter(|tap| matches!(tap, ByTap::Own(..))).count();
                let mut wanted: Vec<(String, Option<Answer>)> = Vec::new();
                for tap in &taps {
                    match tap {
                        ByTap::Own(answer, text) => wanted.push((text.clone(), Some(answer.clone()))),
                        ByTap::Offers => wanted.extend(
                            asked
                                .offers
                                .iter()
                                .filter_map(offer_tap)
                                .take(BUTTONS - own)
                                .map(|(answer, text)| (text, Some(answer))),
                        ),
                    }
                }
                if gate && wanted.len() < BUTTONS {
                    wanted.push((crate::tr!(works::not_now), None));
                }
                let buttons = card["buttons"].as_array().cloned().unwrap_or_default();
                assert_eq!(buttons.len(), wanted.len(), "{kind:?}: {buttons:?}");
                for (button, (text, answer)) in buttons.iter().zip(&wanted) {
                    assert_eq!(button["text"].as_str(), Some(text.as_str()), "{kind:?}");
                    let Some(answer) = answer else {
                        assert_eq!(button["with"]["answer"], "later", "{kind:?}: a gate's «Не сейчас»");
                        continue;
                    };
                    let tap = Tap {
                        card: "work:1".into(),
                        tap: "answer".into(),
                        with: Some(button["with"].clone()),
                        value: None,
                        unlocked: false,
                    };
                    assert_eq!(reply_of(&tap).unwrap(), Ok(answer.clone()), "{kind:?}: {button}");
                }
                assert!(card.get("empty").is_none(), "{kind:?}");
                assert!(crate::bus::cards::check(&Value::Object(card)).is_empty(), "{kind:?}: a card the panel draws");
            }
        }
    }

    /// What «Работы» drew before the hub's answers (6f8855b8): the drafts' «В черновики», a hand-over's own answers, a
    /// thing switched on or applied. They stand on the hub's card now.
    #[test]
    fn a_drafts_park_a_hand_over_and_a_things_own_yes_are_on_the_card() {
        let panel = Client::from_headers(&HeaderMap::new());
        let parts = |asked: &Question, thing: Option<Face>| {
            let mut card = Map::new();
            question_parts(asked, thing, &panel, Beside::Card, &mut card);
            texts(&card)
        };
        assert_eq!(
            parts(&question(Kind::Ready, None, false), None),
            ["На стол", "Примерить", "В черновики", "Не сейчас"]
        );
        assert_eq!(parts(&question(Kind::Ready, None, false), Some(Face::Skill))[0], "Включить");
        assert_eq!(parts(&question(Kind::Ready, None, false), Some(Face::Theme))[0], "Применить");
        assert_eq!(
            parts(&question(Kind::Unfinished, None, false), None),
            ["Продолжить", "Подробнее", "В черновики", "Не сейчас"]
        );
        let mut hand = question(Kind::Hand, None, false);
        hand.offers = vec![crate::talk::works::Offer { kind: "hand".into(), id: "bb".into(), title: "bb".into() }];
        assert_eq!(parts(&hand, None), ["Передать bb", "Подробнее", "Оставить"]);
    }

    /// The gateway around a handler: the caller is given, never read from a key.
    struct Gateless;

    impl crate::platform::http::Gate for Gateless {
        fn home_networks(&self) -> std::sync::Arc<Vec<String>> {
            Default::default()
        }
        fn panel_remote(&self) -> bool {
            false
        }
        fn peer_key(&self) -> Option<&str> {
            None
        }
        fn knows_person(&self, _id: &str) -> bool {
            false
        }
        fn authenticate(&self, _authorization: Option<&str>) -> Result<Option<Principal>, ApiError> {
            Ok(None)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// The stage's hand check of 11.12, finding 9: «Сейчас» needed the right to use the apps, so a person who may answer
    /// a work's question without it saw no answers. Now each person reads what they may see and answer: a member who
    /// leads a project, with no right to the apps, sees its work's question with its answers and answers it; a member
    /// with no claim on it sees nothing of it and taps nothing; an admin sees all.
    #[tokio::test]
    async fn the_feed_serves_each_person_the_works_they_may_see_and_answer() {
        use crate::core::identity::principal::{household_principal, user_principal, Restrictions};
        use crate::core::identity::Role;
        use crate::talk::threads::{set_field, Field};
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        let chat = crate::talk::chat::Chat::new(db.clone(), events, talk.clone(), None);
        let timers = TimersSkill::new(crate::storage::StateStore::open(db, "timers"));
        let no_apps = Restrictions { allow: None, deny: Some(vec![use_of(CapabilityName::Plugins)]) };
        let lena = user_principal("u-lena", "Лена", Role::Member, Some(&no_apps));
        let oleg = user_principal("u-oleg", "Олег", Role::Member, None);
        let admin = user_principal("u-admin", "Аня", Role::Admin, None);
        let cafe = chat.create_project(&household_principal(Role::Admin, None), "Кофейня").unwrap().id;
        set_field(chat.db(), &cafe, &Field::Leader(Some("person:u-lena".into()))).unwrap();
        // A work that asks «Рассказать подробнее?» after its end: begun by Олег, in the project Лена leads, or outside.
        let asking = |thread: Option<&str>| {
            let work = talk.works().create(crate::talk::works::NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: "system".into(),
                target: None,
                title: "Курс биткоина".into(),
                brief: "Проверь курс биткоина".into(),
                origin: Origin::computer(Activator::Text).of(&oleg).in_thread(thread.map(str::to_string)),
                again: false,
            });
            let question = Question::new("Курс биткоина: готово. Рассказать подробнее?".into(), u64::MAX, Kind::More);
            let result = crate::talk::works::WorkResult { line: question.text.clone(), ..Default::default() };
            talk.works()
                .update(&work.id, |work| {
                    work.state = WorkState::Ready;
                    work.result = Some(result);
                    work.question = Some(question);
                })
                .unwrap()
        };
        let led = asking(Some(&cafe)).id;
        let anyones = asking(None).id;
        let panel = Client::from_headers(&HeaderMap::new());
        let seen = |who: &Principal| -> Vec<(String, Value)> {
            let view = feed(&talk, &timers, &panel, Some(who));
            view.sections.into_iter().flat_map(|section| section.cards).map(|card| (card.from.id, card.card)).collect()
        };
        let ids = |cards: &[(String, Value)]| cards.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();

        let lenas = seen(&lena);
        assert_eq!(ids(&lenas), std::slice::from_ref(&led), "her project's work; not one that needs the apps");
        let answers = lenas[0].1["buttons"].as_array().cloned().unwrap_or_default();
        assert_eq!(
            answers.iter().map(|button| button["text"].clone()).collect::<Vec<_>>(),
            [json!("Подробнее"), json!("Не надо")]
        );
        let (talk, timers, panel) = (&talk, &timers, &panel);
        let tap = |who: &Principal, work: &str| {
            let caller = Caller::local(Arc::new(Gateless), Some(who.clone()));
            let tap = Tap {
                card: format!("work:{work}"),
                tap: "answer".into(),
                with: Some(json!({ "answer": "no" })),
                value: None,
                unlocked: false,
            };
            async move { tap_card(talk, timers, &caller, panel, tap).await.map_err(|refused| refused.status.as_u16()) }
        };
        assert_eq!(tap(&oleg, &led).await.err(), Some(404), "no claim: his tap does not reach it");
        let said = tap(&lena, &led).await.expect("the leader answers");
        assert!(!said.said.is_empty() && said.card.is_some_and(|card| card.state != "asking"), "answered");

        let olegs = seen(&oleg);
        assert_eq!(
            ids(&olegs),
            std::slice::from_ref(&anyones),
            "who began it does not answer for the project's leader"
        );
        let all = ids(&seen(&admin));
        assert!(all.contains(&led) && all.contains(&anyones), "an admin sees all: {all:?}");
    }

    /// The faults of docs/plans/dangerous-yes.md, 1 and 3, and its rule at the taps: the pill's own button is taken, a
    /// tap answers the question it was drawn for and no other, a phone needs its unlock, and a no counts everywhere.
    #[tokio::test]
    async fn a_tap_is_judged_by_the_rule_that_drew_it() {
        use crate::core::identity::principal::user_principal;
        use crate::core::identity::Role;
        let db = Arc::new(crate::storage::Db::memory());
        let talk = &TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let timers = &TimersSkill::new(crate::storage::StateStore::open(db.clone(), "timers"));
        let admin = user_principal("u-admin", "Аня", Role::Admin, None);
        let sheet = json!({ "ask": "q-1", "head": "ДиВи хочет выполнить команду", "code": "ls", "yes": "allow" });
        let asking = |danger: Danger| {
            let work = talk.works().create(crate::talk::works::NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
                target: None,
                title: "Сборка".into(),
                brief: "собери".into(),
                origin: Origin::computer(Activator::Text).of(&admin),
                again: false,
            });
            let asked = risky(danger, sheet.clone());
            let kept = Question { until: u64::MAX, ..asked };
            let q = kept.id.clone();
            talk.works().update(&work.id, |work| {
                work.state = WorkState::Working;
                work.question = Some(kept);
            });
            (work.id, q)
        };
        let from = |client: &str, phone: bool| {
            let mut caller = Caller::local(Arc::new(Gateless), Some(admin.clone()));
            if phone {
                let origin = crate::platform::http::caller::bound_origin("dial-1", admin.clone(), "phone", false);
                caller = Caller::over_line(Arc::new(Gateless), origin);
            }
            if !client.is_empty() {
                caller.headers.insert(CLIENT_HEADER, client.parse().unwrap());
            }
            caller
        };
        let tap = |caller: Caller, work: &str, q: Option<&str>, answer: &str, unlocked: bool| {
            let mut with = json!({ "answer": answer });
            if let Some(q) = q {
                with["q"] = json!(q);
            }
            let tap =
                Tap { card: format!("work:{work}"), tap: "answer".into(), with: Some(with), value: None, unlocked };
            async move {
                let client = Client::from_headers(&caller.headers);
                let refused = tap_card(talk, timers, &caller, &client, tap).await.err();
                refused.map(|refused| (refused.status.as_u16(), refused.message))
            }
        };
        let closed = Some((409, crate::tr!(works::question_is_closed)));
        let (pill, app) = ("strip/1.0; parts=cap,rows,buttons", "ios/1.0; parts=cap,rows,buttons");
        // Nobody runs these works: an answer that counts ends the question, with nobody to hand it to.
        let taken = |work: &str| talk.works().get(work).unwrap().question.is_none_or(|asked| asked.outcome.is_some());

        let (run, q) = asking(Danger::Command);
        assert_eq!(tap(from("", false), &run, Some("00000000"), "yes", false).await, closed, "an old screen's button");
        assert_eq!(tap(from("", false), &run, Some("00000000"), "no", false).await, closed, "its no too");
        assert_eq!(tap(from("", false), &run, None, "yes", false).await, closed, "a yes with no question named");
        assert!(!taken(&run));
        assert_eq!(tap(from(pill, false), &run, Some(&q), "yes", false).await, None, "the pill's own button");
        assert!(taken(&run));
        let (run, _) = asking(Danger::Command);
        assert_eq!(tap(from("", false), &run, None, "no", false).await, None, "a no needs no name");
        assert!(taken(&run));
        let (run, q) = asking(Danger::Command);
        assert_eq!(tap(from(app, true), &run, Some(&q), "yes", false).await, None, "an ordinary one on a phone");
        assert!(taken(&run));

        let (pay, q) = asking(Danger::Money);
        let asks = Some((403, crate::tr!(works::phone_has_to_ask)));
        assert_eq!(tap(from(app, true), &pay, Some(&q), "yes", false).await, asks);
        assert_eq!(tap(from("", true), &pay, Some(&q), "yes", true).await, asks, "a page cannot say it");
        assert_eq!(tap(from("ear/1.0", true), &pay, Some(&q), "yes", true).await.map(|(status, _)| status), Some(403));
        assert!(!taken(&pay));
        assert_eq!(tap(from(app, true), &pay, Some(&q), "yes", true).await, None, "after the phone's unlock");
        assert!(taken(&pay));
        let (pay, q) = asking(Danger::Money);
        assert_eq!(tap(from("ear/1.0", true), &pay, Some(&q), "no", false).await, None, "a no counts from everywhere");
        assert!(taken(&pay));
        crate::course::flush(&db);
        let filter = crate::course::Filter {
            kinds: vec![crate::course::kinds::WORK_ANSWER_REFUSED.into()],
            ..Default::default()
        };
        let refused = crate::course::read(&db, &filter).unwrap();
        let mut why: Vec<_> = refused.iter().filter_map(|stored| stored.event.field("why")).collect();
        why.sort_unstable();
        assert_eq!(why, ["closed", "closed", "nobody", "not_unlocked", "not_unlocked"], "each yes that did not count");
    }

    /// A work on pause stood in «Готово», on the desk and on a phone, as if it were ready (the phone apps, 23.12). It is
    /// held: it stands in «Идёт» with «Продолжить», as in the list of tasks. Only what is over is in «Готово».
    #[test]
    fn a_work_on_pause_stands_with_those_that_go_and_only_what_is_over_is_done() {
        use crate::core::identity::principal::user_principal;
        use crate::core::identity::Role;
        let db = Arc::new(crate::storage::Db::memory());
        let talk = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let timers = TimersSkill::new(crate::storage::StateStore::open(db, "timers"));
        let admin = user_principal("u-admin", "Аня", Role::Admin, None);
        let stands = |state: WorkState| match state {
            WorkState::Queued => ("going", "queued", "stop"),
            WorkState::Working => ("going", "going", "stop"),
            WorkState::Paused => ("going", "paused", "resume"),
            WorkState::Ready | WorkState::Done => ("done", "done", "panel"),
            WorkState::Unfinished => ("done", "unfinished", "panel"),
            WorkState::Failed | WorkState::Interrupted => ("done", "failed", "panel"),
            WorkState::Stopped => ("done", "stopped", "panel"),
        };
        for state in ["queued", "working", "paused", "ready", "unfinished", "failed", "stopped", "interrupted", "done"]
        {
            let state = WorkState::parse(state).unwrap();
            let work = talk.works().create(crate::talk::works::NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: "system".into(),
                target: None,
                title: "Рейсы в Порту".into(),
                brief: "Сравни рейсы в Порту".into(),
                origin: Origin::computer(Activator::Text).of(&admin),
                again: false,
            });
            talk.works().update(&work.id, |work| work.state = state).unwrap();
            let view = feed(&talk, &timers, &Client::from_headers(&HeaderMap::new()), Some(&admin));
            let id = format!("work:{}", work.id);
            let found: Vec<_> = view
                .sections
                .iter()
                .flat_map(|section| section.cards.iter().map(move |card| (section.id, card)))
                .filter(|(_, card)| card.id == id)
                .map(|(section, card)| (section, card.state, card.verb.as_ref().unwrap()["tap"].as_str().unwrap()))
                .collect();
            assert_eq!(found, [stands(state)], "{state:?}");
        }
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
            task: "1".into(),
            said: None,
            language: "ru".into(),
            due_at: None,
            asked: Default::default(),
            made: Vec::new(),
            lines: Vec::new(),
            plan: None,
            rules: None,
            paused_from: None,
        };
        let named = |notes: WorkNotes| WorkNotes { name: work.title.clone(), ..notes };
        let card = card_of(&work, false, named(WorkNotes::default()), &panel);
        let buttons = card.card["buttons"].as_array().expect("buttons");
        assert_eq!(buttons.len(), 1, "no «Открыть в …» for a system that does not open its works");
        assert_eq!((buttons[0]["text"].as_str(), buttons[0]["tap"].as_str()), (Some("Весь ответ"), Some("panel")));
        let opened = named(WorkNotes { opens: Some("Claude Code".into()), ..WorkNotes::default() });
        let card = card_of(&work, false, opened, &panel);
        assert_eq!(
            (card.card["buttons"][0]["tap"].as_str(), card.card["buttons"][1]["tap"].as_str()),
            (Some("open"), Some("panel"))
        );
        let without = Work { result: Some(crate::talk::works::WorkResult::default()), ..work };
        let card = card_of(&without, false, WorkNotes::default(), &panel).card;
        assert!(card.get("buttons").is_none(), "nothing more to show");
    }

    #[test]
    fn a_tap_carries_a_word_an_option_or_words() {
        let tap = |with: Value, value: Option<Value>| Tap {
            card: "work:1".into(),
            tap: "answer".into(),
            with: Some(with),
            value,
            unlocked: false,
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
