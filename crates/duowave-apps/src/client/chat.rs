//! The chat's routes (docs/plans/own-agent/home-agent.md, stages 6 and 8): what the panel's «Чат» and «Проекты» draw.
//! The lines are the talk's (src/talk/chat.rs); a work's line carries the same card as «Сейчас» and the phone
//! (`card_of`, this protocol's), drawn as the work is now. The latest line of a work is drawn whole; its earlier lines
//! fold into one line each. A thing the workshop makes is drawn live beside its card, and a key it needs gets a field:
//! the key goes straight into the safe, never into the chat's words and never to the model.
//!
//! - `GET /api/v1/talk/threads` → `{main, projects}`: the person's general chat (their own and the home's shared one
//!   drawn as one) and their projects, the latest first, each with its last line and how many of its works wait for
//!   the person or go on.
//! - `POST /api/v1/talk/threads {title}` — a new project, with its folder `Projects/<name>` in DuoWave's home folder.
//! - `PATCH /api/v1/talk/threads/{id} {title?, archived?}` — a project renamed, archived or brought back.
//! - `DELETE /api/v1/talk/threads/{id}` — a project goes with its chat; its folder stays.
//! - `GET /api/v1/talk/threads/{id}/messages?before=&limit=` → `{thread, lines, more, kept}`: the newest lines
//!   before a line, in time order; `kept` false — the memory is paused, the chat keeps no words now.
//! - `POST /api/v1/talk/threads/{id}/key {draft, key, value}` — a key a thing of the workshop needs, into the safe;
//!   the chat gets the line «Ключ … сохранён».
//!
//! - `PUT /api/v1/talk/focus {thread}` — the project the panel shows (null — none): the computer's own ear says its
//!   phrases there for 10 minutes; the panel says it again while the project stays open.
//! - `POST /api/v1/talk/offers/{line} {start: n | decline: true | resume: true}` — the person's answer to a card of
//!   things to do an app put into their chat (docs/plans/day-offers.md, src/talk/offers.rs), once. «Начать» says the
//!   item's phrase first, as typed, then answers here.
//!
//! A phrase is said into a chat by `POST /api/v1/talk` with `thread` (src/talk/routes.rs). The live channel's
//! `talk.changed` says a chat changed. The right is the talk's (`use:chat`); a key is the admin's (`plugins.manage`).

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{card_of, Client, ClientCard};
use crate::bus::{Bus, BusFolders};
use crate::core::identity::permissions::{use_of, PLUGINS_MANAGE};
use crate::core::identity::Principal;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::plugins::workshop::Workshop;
use crate::plugins::PluginHost;
use crate::skills::capabilities::CapabilityName;
use crate::stations::StationsService;
use crate::talk::chat::{Chat, ProjectFolders};
use crate::talk::threads::{self, Message, NewMessage, Thread, ThreadKind, Who};
use crate::talk::works::{Work, WORKSHOP};
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

crate::route_needs!(Arc<Chat>, Arc<TalkLayer>, Arc<Workshop>, Arc<PluginHost>, Arc<StationsService>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/threads", get(list).post(create))
        .route("/api/v1/talk/threads/{id}", axum::routing::patch(update).delete(remove))
        .route("/api/v1/talk/threads/{id}/messages", get(lines))
        .route("/api/v1/talk/threads/{id}/key", post(key))
        .route("/api/v1/talk/focus", axum::routing::put(focus))
        .route("/api/v1/talk/offers/{line}", post(offer_answer))
}

/// A page of lines at most.
const PAGE: usize = 60;
/// A line's words in the list of projects.
const LAST_CHARS: usize = 120;

/// A project's folder in the home folder: `Projects/<name>`, the name made safe for a disk.
pub struct HomeProjects(pub Arc<Bus>);

impl ProjectFolders for HomeProjects {
    fn make(&self, name: &str) -> Result<String, String> {
        let files = self.0.files().ok_or_else(|| "the home folder is not up".to_string())?;
        let safe = folder_name(name);
        std::fs::create_dir_all(files.places().projects().join(&safe)).map_err(|error| error.to_string())?;
        Ok(safe)
    }
}

/// A name a folder can bear on any disk: no slashes, colons, control characters or leading dots; not empty.
pub fn folder_name(name: &str) -> String {
    let cleaned: String =
        name.chars()
            .map(|c| {
                if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = joined.trim_start_matches('.').trim().chars().take(60).collect::<String>();
    if trimmed.is_empty() {
        "Project".into()
    } else {
        trimmed
    }
}

/// A thread for the panel: its words, its last line, its works.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadView {
    pub id: String,
    pub kind: ThreadKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub archived: bool,
    pub created_at: u64,
    pub updated_at: u64,
    /// The last line, short: «Письмо хозяину ждёт вашего «да»».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// Its works that wait for the person, and that go on.
    pub waiting: usize,
    pub going: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Threads {
    pub main: ThreadView,
    pub projects: Vec<ThreadView>,
}

/// A line for the panel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub id: i64,
    pub at: u64,
    pub who: Who,
    pub text: String,
    /// Where it was said: `speaker`, `computer`, `phone`, `telegram`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The station's name, for a phrase said to a station: «Кухня».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// Who said it, when the home knows and it is not the person reading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<LineCard>,
}

/// What a line carries.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LineCard {
    /// A work's card: whole on its latest line, folded on the earlier ones (`folded`).
    #[serde(rename_all = "camelCase")]
    Work {
        work: String,
        title: String,
        /// Its state when the line was written: `working`, `ready`, `done`, `failed`…
        then: String,
        /// Folded: a later line carries this work, or the work is gone.
        folded: bool,
        /// The card as «Сейчас» draws it now; none on a folded line.
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Box<ClientCard>>,
        /// The workshop's draft it makes: the panel draws it live («Примерить», «На стол»).
        #[serde(skip_serializing_if = "Option::is_none")]
        draft: Option<Box<DraftCard>>,
        /// Where a workshop thing is now, read when the line is drawn: `desk` (installed), `draft` (only its draft:
        /// taken off the desk or never put there), `gone` (deleted). The chat follows it, not what the work recorded.
        #[serde(skip_serializing_if = "Option::is_none")]
        placed: Option<&'static str>,
    },
    /// A day of the general chat in one line.
    Day { day: String },
    /// A key saved by the chat's card: its name only.
    Key { title: String },
    /// The files a person's message carried (docs/plans/chat-attach.md): drawn as thumbnails under the words, a tap
    /// opens one in «Папки».
    Files { files: Vec<Value> },
    /// Things to do today from an app (docs/plans/day-offers.md): a row each with «Начать», then «Не сегодня» and
    /// «Настроить»; or, with `ask: "resume"`, the silence card with «Включить снова».
    #[serde(rename_all = "camelCase")]
    Offers {
        /// The app's id: «Настроить» opens its page.
        app: String,
        title: String,
        day: String,
        items: Vec<OfferItem>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ask: Option<String>,
        /// The person's answer, once: `{started: n}`, `{declined: true}`, `{resume: true}`, or `{skipped: true}` when
        /// the app's next card came first. None — it waits.
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<Value>,
    },
    /// The window of an MCP tool's call, under the answer (docs/plans/mcp-apps.md, stage 2): the panel opens the view
    /// (`/mcp-view/<view>`) while it is `alive`; once it is gone (closed, an hour passed) the line shows the tool's
    /// text and «Окно закрыто».
    View { view: String, server: String, tool: String, text: String, alive: bool },
    /// A line of the outbox (docs/plans/always-on.md, section 5): «Промолчал» with «Это надо было сказать», a
    /// suggested wish with «Да», «Распределитель»'s question with «Да», «Нет», «Всегда так» (`card.ask`). The tap's
    /// answer stays in `reaction`, so the buttons do not come back.
    Outbox {
        id: String,
        source: String,
        quiet: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reaction: Option<String>,
    },
}

/// One thing to do on a card. Its chat is read when the line is drawn: a renamed project shows its new name.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferItem {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What «Начать» says into the chat, as if typed.
    pub phrase: String,
    pub thread: String,
    /// The project's name; none — the general chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_title: Option<String>,
    /// The chat is closed now: `archived` or `gone`. No «Начать» then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<&'static str>,
}

/// A draft of the workshop as the chat draws it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftCard {
    pub id: String,
    /// `working`, `ready`, `installed`, `parked`, `failed`…
    pub stage: String,
    /// `widget`, `skill`, `game`, `theme`.
    pub face: String,
    /// Changes when the draft does: the preview reads it again.
    pub nonce: u64,
    /// The keys it waits for: a field each.
    pub keys: Vec<KeyNeed>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyNeed {
    pub key: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub thread: ThreadView,
    pub lines: Vec<LineView>,
    /// Older lines are there.
    pub more: bool,
    /// The words are kept now (the memory is on and not paused).
    pub kept: bool,
}

/// The works of each thread a person sees: how many wait for them and how many go on.
fn counts(chat: &Chat, talk: &TalkLayer, principal: &Principal) -> HashMap<String, (usize, usize)> {
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    let mine = chat.main_of(principal).ok().map(|thread| thread.id);
    let home = chat.household().ok().map(|thread| thread.id);
    let mut counted: HashMap<String, (usize, usize)> = HashMap::new();
    for work in talk.works().all(None, None) {
        let thread = work.origin.thread.clone().or_else(|| home.clone()).unwrap_or_default();
        // The home's shared general chat is drawn as the person's own.
        let thread = if Some(&thread) == home.as_ref() { mine.clone().unwrap_or(thread) } else { thread };
        let entry = counted.entry(thread).or_default();
        if asking.contains(&work.id) {
            entry.0 += 1;
        } else if work.going() || work.state.queued() {
            entry.1 += 1;
        }
    }
    counted
}

fn view_of(chat: &Chat, thread: Thread, counted: &HashMap<String, (usize, usize)>) -> ThreadView {
    let last = threads::last_line(chat.db(), &thread.id)
        .ok()
        .flatten()
        .map(|line| line.text.chars().take(LAST_CHARS).collect::<String>())
        .filter(|text| !text.is_empty());
    let (waiting, going) = counted.get(&thread.id).copied().unwrap_or_default();
    ThreadView {
        id: thread.id,
        kind: thread.kind,
        title: thread.title,
        folder: thread.folder,
        archived: thread.archived,
        created_at: thread.created_at,
        updated_at: thread.updated_at,
        last,
        waiting,
        going,
    }
}

fn signed_in(caller: &Caller) -> Result<Principal, ApiError> {
    Ok(caller.permitted(&use_of(CapabilityName::Chat))?.clone())
}

async fn list(Uses(chat): Uses<Arc<Chat>>, Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller) -> ApiResult<Threads> {
    let principal = signed_in(&caller)?;
    let counted = counts(&chat, &talk, &principal);
    let mine = chat.main_of(&principal)?;
    let mut projects: Vec<ThreadView> = chat
        .threads_of(&principal)?
        .into_iter()
        .filter(|thread| thread.kind == ThreadKind::Project)
        .map(|thread| view_of(&chat, thread, &counted))
        .collect();
    projects.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
    Ok(ok(Threads { main: view_of(&chat, mine, &counted), projects }))
}

#[derive(Debug, Deserialize)]
struct Named {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    archived: Option<bool>,
}

async fn create(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<ThreadView> {
    let principal = signed_in(&caller)?;
    let named: Named = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let thread = chat.create_project(&principal, named.title.as_deref().unwrap_or_default())?;
    Ok(ok(view_of(&chat, thread, &counts(&chat, &talk, &principal))))
}

async fn update(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ThreadView> {
    let principal = signed_in(&caller)?;
    let named: Named = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let thread = chat.update_project(&principal, &id, named.title.as_deref(), named.archived)?;
    Ok(ok(view_of(&chat, thread, &counts(&chat, &talk, &principal))))
}

async fn remove(Uses(chat): Uses<Arc<Chat>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    chat.delete_project(&principal, &id)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Default, Deserialize)]
struct Before {
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    limit: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
async fn lines(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(stations): Uses<Arc<StationsService>>,
    caller: Caller,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<Before>,
) -> ApiResult<Page> {
    let principal = signed_in(&caller)?;
    let thread = chat.thread_for(&principal, Some(&id))?;
    let threads = chat.view_of(&principal, &thread)?;
    let limit = query.limit.unwrap_or(PAGE).clamp(1, 200);
    let found = chat.lines(&threads, query.before, limit + 1)?;
    let more = found.len() > limit;
    let found: Vec<Message> = found.into_iter().skip(usize::from(more)).collect();
    let client = Client::from_headers(&headers);
    let drawn = draw(&chat, &talk, &workshop, &stations, &principal, &client, &found);
    let counted = counts(&chat, &talk, &principal);
    Ok(ok(Page { thread: view_of(&chat, thread, &counted), lines: drawn, more, kept: chat.words_kept() }))
}

/// The lines as the panel draws them: a work's latest line whole, its earlier ones folded.
fn draw(
    chat: &Chat,
    talk: &TalkLayer,
    workshop: &Workshop,
    stations: &StationsService,
    principal: &Principal,
    client: &Client,
    found: &[Message],
) -> Vec<LineView> {
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    let latest: HashMap<String, i64> =
        found.iter().filter_map(|line| work_of_line(line).map(|(work, _)| (work, line.id))).collect();
    // A work whose later line is past this page is folded here too.
    let later = |work: &str, id: i64| -> bool {
        threads::work_lines(chat.db(), work).map(|lines| lines.iter().any(|line| line.id > id)).unwrap_or(false)
    };
    let me = principal.name.clone();
    found
        .iter()
        .map(|line| {
            let card = match line.card.as_ref().and_then(|card| card.get("kind")).and_then(Value::as_str) {
                Some("work") => work_of_line(line).map(|(id, started)| {
                    let work = talk.works().get(&id).filter(|work| started.is_none_or(|at| at == work.started_at));
                    let folded = work.is_none() || latest.get(&id) != Some(&line.id) || later(&id, line.id);
                    let then = line
                        .card
                        .as_ref()
                        .and_then(|card| card.get("state"))
                        .and_then(Value::as_str)
                        .unwrap_or("working")
                        .to_string();
                    let title = work.as_ref().map(|work| work.title.clone()).unwrap_or_default();
                    let drawn = work.as_ref().filter(|_| !folded).map(|work| {
                        let (step, opens) = talk.work_notes(work);
                        card_of(work, asking.contains(&work.id), step, opens, client)
                    });
                    let draft = work.as_ref().filter(|_| !folded).and_then(|work| draft_of(workshop, work));
                    let placed = work.as_ref().filter(|_| !folded).and_then(|work| placed_of(workshop, work));
                    LineCard::Work {
                        work: id,
                        title,
                        then,
                        folded,
                        card: drawn.map(Box::new),
                        draft: draft.map(Box::new),
                        placed,
                    }
                }),
                Some("day") => line
                    .card
                    .as_ref()
                    .and_then(|card| card.get("day"))
                    .and_then(Value::as_str)
                    .map(|day| LineCard::Day { day: day.to_string() }),
                Some("key") => line
                    .card
                    .as_ref()
                    .and_then(|card| card.get("title"))
                    .and_then(Value::as_str)
                    .map(|title| LineCard::Key { title: title.to_string() }),
                Some(crate::talk::offers::KIND) => offers_of(chat, line),
                Some(crate::talk::chat::VIEW) => view_of_line(chat, line),
                Some("outbox") => outbox_of_line(line),
                Some(crate::talk::attach::CARD) => line
                    .card
                    .as_ref()
                    .and_then(|card| card.get("files"))
                    .and_then(Value::as_array)
                    .map(|files| LineCard::Files { files: files.clone() }),
                _ => None,
            };
            let place = (line.channel.as_deref() == Some("speaker"))
                .then(|| line.device.as_deref().and_then(|device| stations.find(device)).map(|station| station.name))
                .flatten();
            let by = line.said_by.clone().filter(|by| line.who == Who::Person && *by != me);
            LineView {
                id: line.id,
                at: line.at,
                who: line.who,
                text: line.text.clone(),
                channel: line.channel.clone(),
                place,
                by,
                card,
            }
        })
        .collect()
}

/// A card of things to do as the panel draws it: each item's chat as it is now.
fn offers_of(chat: &Chat, line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let items = card
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    let thread = text(item, "thread").unwrap_or_default();
                    let found = threads::thread(chat.db(), &thread).ok().flatten();
                    let closed = match &found {
                        None => Some("gone"),
                        Some(found) if found.archived => Some("archived"),
                        Some(_) => None,
                    };
                    OfferItem {
                        title: text(item, "title").unwrap_or_default(),
                        why: text(item, "why"),
                        phrase: text(item, "phrase").unwrap_or_default(),
                        thread_title: found.filter(|found| found.kind == ThreadKind::Project).map(|found| found.title),
                        thread,
                        closed,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Some(LineCard::Offers {
        app: text(card, "app").unwrap_or_default(),
        title: text(card, "title").unwrap_or_default(),
        day: text(card, "day").unwrap_or_default(),
        items,
        note: text(card, "note"),
        ask: text(card, "ask"),
        answer: card.get("answer").filter(|answer| !answer.is_null()).cloned(),
    })
}

/// The person's answer to a card of things to do: written into the card once; the card comes back.
async fn offer_answer(
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(line): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    let line: i64 = line.parse().map_err(|_| ApiError::not_found(crate::tr!("Такой карточки нет.")))?;
    let answer = crate::talk::offers::Answer::of(&body)
        .ok_or_else(|| ApiError::bad_request(crate::tr!("Ответ карточки: start, decline или resume.")))?;
    Ok(ok(crate::talk::offers::answer(&chat, &principal, line, answer, now_ms())?))
}

/// A window's line as the panel draws it: its view, and whether the view is still open.
fn view_of_line(chat: &Chat, line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let view = text("view");
    if view.is_empty() {
        return None;
    }
    Some(LineCard::View {
        alive: chat.view_alive(&view),
        view,
        server: text("server"),
        tool: text("tool"),
        text: text("text"),
    })
}

/// An outbox line as the panel draws it: its item, whether it was kept quiet, its card and the person's answer.
fn outbox_of_line(line: &Message) -> Option<LineCard> {
    let card = line.card.as_ref()?;
    let text = |key: &str| card.get(key).and_then(Value::as_str).map(str::to_string);
    Some(LineCard::Outbox {
        id: text("id")?,
        source: text("source").unwrap_or_default(),
        quiet: card.get("quiet").and_then(Value::as_bool).unwrap_or(false),
        card: card.get("card").filter(|inner| !inner.is_null()).cloned(),
        reaction: text("reaction"),
    })
}

/// The work a line carries, and when it began (a work's id can come again after a month).
fn work_of_line(line: &Message) -> Option<(String, Option<u64>)> {
    let card = line.card.as_ref()?;
    let id = card.get("work").and_then(Value::as_str)?.to_string();
    Some((id, card.get("startedAt").and_then(Value::as_u64)))
}

/// The workshop's draft a work makes, as the chat draws it.
fn draft_of(workshop: &Workshop, work: &Work) -> Option<DraftCard> {
    if work.executor != WORKSHOP {
        return None;
    }
    let id = work.target.as_deref()?;
    let draft = workshop.draft(id).ok()?;
    let stage = serde_json::to_value(draft.meta.stage).ok().and_then(|stage| stage.as_str().map(str::to_string))?;
    let face = serde_json::to_value(draft.meta.kind).ok().and_then(|face| face.as_str().map(str::to_string))?;
    // Only the keys not in the safe: one typed here, in the app's settings or kept from before takes its field away
    // (07.12: «Ключ … нужен» stayed after the key was given).
    let secrets = workshop.host().secrets();
    let keys = draft
        .needs
        .iter()
        .filter(|need| need.secret && need.required)
        .filter(|need| !secrets.has(&crate::secrets::plugin_secret(id, &need.key)))
        .map(|need| KeyNeed { key: need.key.clone(), title: need.title.clone(), description: need.description.clone() })
        .collect();
    Some(DraftCard { id: id.to_string(), stage, face, nonce: draft.meta.updated, keys })
}

/// Where a workshop work's thing is now: on the desk, only a draft, or gone. None for another executor's work.
fn placed_of(workshop: &Workshop, work: &Work) -> Option<&'static str> {
    if work.executor != WORKSHOP {
        return None;
    }
    let id = work.target.as_deref()?;
    Some(if workshop.host().installed(id).is_some() {
        "desk"
    } else if workshop.draft(id).is_ok() {
        "draft"
    } else {
        "gone"
    })
}

async fn focus(Uses(chat): Uses<Arc<Chat>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    chat.set_focus(&principal, body.get("thread").and_then(Value::as_str))?;
    Ok(ok(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
struct KeyBody {
    draft: String,
    key: String,
    value: String,
}

async fn key(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(plugins): Uses<Arc<PluginHost>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let principal = caller.permitted(PLUGINS_MANAGE)?.clone();
    let thread = chat.thread_for(&principal, Some(&id))?;
    let body: KeyBody = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    let value = body.value.trim();
    if value.is_empty() {
        return Err(ApiError::field("value", crate::tr!("Вставьте ключ.")));
    }
    let draft = workshop.draft(&body.draft)?;
    let need = draft
        .needs
        .iter()
        .find(|need| need.key == body.key && need.secret)
        .ok_or_else(|| ApiError::field("key", crate::tr!("Такого ключа этой вещи не нужно.")))?;
    let checked = crate::plugins::controller::CheckedSettings {
        plain: Vec::new(),
        private: vec![(need.key.clone(), Some(value.to_string()))],
    };
    plugins.keep_settings(&draft.id, &checked, None)?;
    // The chat keeps that a key was saved, never the key.
    let title = need.title.clone();
    threads::append(
        chat.db(),
        NewMessage {
            thread: thread.id.clone(),
            at: now_ms(),
            who: Some(Who::System),
            text: crate::tr!("Ключ «{title}» сохранён.", title = title),
            card: Some(json!({ "kind": "key", "title": title })),
            ..NewMessage::default()
        },
    )
    .map_err(ApiError::internal)?;
    chat.changed(&thread.id);
    Ok(ok(json!({ "saved": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_name_fits_any_disk() {
        assert_eq!(folder_name("Переезд"), "Переезд");
        assert_eq!(folder_name("  ../Ремонт: кухня/ванная  "), "Ремонт кухня ванная");
        assert_eq!(folder_name("..."), "Project");
        assert_eq!(folder_name("a\u{0}b"), "a b");
        assert_eq!(folder_name(&"я".repeat(90)).chars().count(), 60);
    }

    /// docs/plans/mcp-apps.md, stage 2: a window's line opens its view while it is open; once it is gone (closed, an
    /// hour passed, the gateway started again), the line shows the tool's text.
    #[test]
    fn a_windows_line_shows_the_tools_text_once_its_view_is_gone() {
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let chat = Chat::new(db.clone(), events.clone(), TalkLayer::new(Some(db), events), None);
        let card = json!({ "kind": "view", "view": "v1", "server": "Charts", "tool": "Chart", "text": "chart done" });
        let mut gone = card.clone();
        gone["alive"] = json!(false);
        let line = Message {
            id: 1,
            thread: "t".into(),
            at: 1,
            who: Who::Character,
            text: String::new(),
            card: Some(card),
            channel: None,
            device: None,
            said_by: None,
            request: None,
            episode_id: None,
        };
        let drawn = |chat: &Chat| serde_json::to_value(view_of_line(chat, &line)).unwrap();
        assert_eq!(drawn(&chat), gone);
        chat.set_view_alive(Arc::new(|id: &str| id == "v1"));
        assert_eq!(drawn(&chat)["alive"], json!(true));
    }

    /// Hand check 05.12: the outbox's line «Это надолго. Поручить агенту?» came without its buttons, because the
    /// panel got no card of kind `outbox`. Its parts reach the panel as they are.
    #[test]
    fn an_outbox_line_keeps_its_card_for_the_buttons() {
        let line = |card: Value| Message {
            id: 2,
            thread: "t".into(),
            at: 1,
            who: Who::Character,
            text: "Агент может заняться этим в фоне и написать, когда закончит. Поручить?".into(),
            card: Some(card),
            channel: None,
            device: None,
            said_by: None,
            request: None,
            episode_id: None,
        };
        let asked = line(json!({ "kind": "outbox", "id": "o1", "source": "dispatch", "card": { "ask": "dispatch" } }));
        assert_eq!(
            serde_json::to_value(outbox_of_line(&asked)).unwrap(),
            json!({ "kind": "outbox", "id": "o1", "source": "dispatch", "quiet": false, "card": { "ask": "dispatch" } })
        );
        let quiet = line(
            json!({ "kind": "outbox", "id": "o2", "source": "agent-k1", "quiet": true, "card": null, "reaction": "should_have_said" }),
        );
        assert_eq!(
            serde_json::to_value(outbox_of_line(&quiet)).unwrap(),
            json!({ "kind": "outbox", "id": "o2", "source": "agent-k1", "quiet": true, "reaction": "should_have_said" })
        );
        assert!(outbox_of_line(&line(json!({ "kind": "outbox" }))).is_none(), "no id, no card");
    }
}
