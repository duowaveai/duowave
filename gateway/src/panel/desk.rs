//! The panel's desk per person (docs/plans/desk.md): which widgets are on it, where and how wide, the zoom and the
//! view, whether it is pinned — kept on the gateway, so another browser or computer shows the same desk. Nothing kept
//! — the panel lays out its starting desk. A desk per role of the panel: the gateway's white one, the helper's dark
//! one. The panel owns what is inside (shell/widgets.ts); the gateway keeps it whole, up to 64 KB.
//!
//! A project has a desk of its own, shared by everyone who sees the project (docs/plans/widgets-apps.md, stage 2):
//! the key `project:<thread>`. Its writes are told to the open panels (`desk.changed`), and every desk's changes a
//! person made go into the event log (`desk.change`, rule 4). The rows' shape is talk/desks.rs's.
//!
//! An agent's card a person pinned (docs/plans/widgets-apps.md, §9) stands on a desk as the widget `pinned.<id>`; the
//! card is kept beside the desk (talk/pinned.rs), seen by whoever sees that desk:
//!
//! - `POST /api/v1/desk/cards` `{card, title?, agent, desk, from?}` → `{id, key}`: the caller writes that desk;
//! - `GET /api/v1/desk/cards/{id}` → `{id, agent, title?, card, at}`, `DELETE` → 204; 404 for whoever cannot see it.
//!   A deleted card leaves the computer's desktop too, where a person put its widget (screen/floats.rs).
//!
//! - `GET /api/v1/desk/{key}` → `{layout, at}`; `PUT` the layout → `{at}`; `DELETE` → 204. The key is `gateway`,
//!   `helper` or `project:<thread>`. `PUT` and `DELETE` take `?why=move|size|reset|restore|grid&widget=a,b`: why the
//!   panel wrote (a hand move of these widgets, a hand change of their size, «Расставить заново», «Вернуть как было»,
//!   the desk laid on the grid once: docs/plans/desk-widgets.md), for the events. `widget` goes with `move` and `size`
//!   only, comma-separated, 20 at most.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::Router;
use rusqlite::params;
use serde_json::{json, Value};

use crate::app::App;
use crate::core::events::GatewayEvent;
use crate::core::identity::principal::PrincipalKind;
use crate::course::{self, kinds, Event, How};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller};
use crate::screen::floats::Float;
use crate::storage::Db;
use crate::talk::desks::{self, Why, KIND};
use crate::talk::pinned::{self, NewPinned, Pinned};
use crate::utils::time::now_iso;

/// A desk bigger than this is not a layout.
const MAX_BYTES: usize = 64 * 1024;
/// The widgets a hand move names at most.
const MOVED_MAX: usize = 20;

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/desk/cards", post(pin))
        .route("/api/v1/desk/cards/{id}", get(card).delete(unpin))
        .route("/api/v1/desk/{key}", get(read).put(write).delete(reset))
}

/// A desk asked for: its row, its key as given (for the events), who asks, and its project.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    row: String,
    desk: String,
    who: String,
    project: Option<String>,
}

/// The row of the desk a key names, for this caller: a person's own (or the household's, without people) per role,
/// or a project's they see; never a key's.
fn row_of(app: &App, caller: &Caller, key: &str) -> Result<Row, ApiError> {
    let project = key.strip_prefix(desks::PROJECT);
    let personal = key == "gateway" || key == "helper";
    if !personal && project.is_none_or(str::is_empty) {
        return Err(ApiError::not_found(crate::tr!(services::desk_exists_for)));
    }
    let principal = caller.signed_in()?;
    let who = match principal.kind {
        PrincipalKind::User => course::person(&principal.id),
        PrincipalKind::Household => course::HOUSEHOLD.to_string(),
        PrincipalKind::ApiKey | PrincipalKind::System => {
            return Err(ApiError::forbidden(crate::tr!(services::desk_exists_for_people)));
        }
    };
    match project {
        Some(thread) => {
            let thread = app.chat.own_project(principal, thread)?;
            Ok(Row { row: desks::project_row(&thread.id), desk: key.to_string(), who, project: Some(thread.id) })
        }
        None => Ok(Row { row: format!("{key}:{}", principal.id), desk: key.to_string(), who, project: None }),
    }
}

/// The layout kept in a row (`<role>:<person>`), when there is one: the last of the stored list.
pub(super) fn layout_of(db: &Db, row: &str) -> Option<Value> {
    desks::kept(db, row).ok().flatten().map(|(layout, _)| layout).filter(Value::is_object)
}

/// The keys of what a layout has on the desk, in its order: placed, added or in the grid's cells, not taken away. On the
/// grid its order is the cells' reading order. The panel's own rule (shell/widgets.ts, `onDesk`) also counts its
/// starting widgets; those are the panel's, not an app's.
pub(super) fn keys_on(layout: &Value) -> Vec<String> {
    let list = |key: &str| -> Vec<String> {
        layout
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let hidden = list("hidden");
    let order = list("order");
    let cells = desks::reading_order(layout);
    let mut keys: Vec<String> = list("added");
    let places = layout.get("places").and_then(Value::as_object).into_iter().flat_map(|places| places.keys());
    for key in places.cloned().chain(cells.iter().cloned()) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys.retain(|key| !hidden.contains(key));
    // The cells' reading order first, then the order the person set, the rest as they came.
    let at = |list: &[String], key: &String| list.iter().position(|known| known == key).unwrap_or(usize::MAX);
    keys.sort_by_key(|key| (at(&cells, key), at(&order, key)));
    keys
}

/// Why the panel wrote, and the widgets it moved or sized by hand (`?why=move&widget=a,b`, `?why=size&widget=a,b`).
fn why_of(query: &HashMap<String, String>) -> (Option<Why>, Vec<String>) {
    let why = query.get("why").and_then(|why| Why::parse(why.trim()));
    let named = match why {
        Some(why) if why.names_widgets() => query
            .get("widget")
            .map(|list| {
                list.split(',')
                    .map(str::trim)
                    .filter(|key| !key.is_empty())
                    .take(MOVED_MAX)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    (why, named)
}

/// The changes a person made, as events of the log (rule 4).
fn told(app: &App, row: &Row, old: Option<&Value>, new: Option<&Value>, query: &HashMap<String, String>) {
    let (why, named) = why_of(query);
    for change in desks::changes(old, new, why, &named) {
        let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, row.who.clone(), change.how)
            .data(change.data(&row.desk));
        app.db.course().write(event);
    }
}

/// A project's desk was written: the panels showing it read it again (`at` empty — taken away).
fn changed(app: &App, row: &Row, at: &str) {
    if row.project.is_some() {
        app.events.emit(GatewayEvent::DeskChanged { desk: row.desk.clone(), at: at.to_string() });
    }
}

/// The desk as it was kept, and when; `layout: null` — the panel lays out its starting desk.
async fn read(State(app): State<Arc<App>>, caller: Caller, Path(key): Path<String>) -> ApiResult<Value> {
    let row = row_of(&app, &caller, &key)?;
    let (layout, at) = match desks::kept(&app.db, &row.row)? {
        Some((layout, at)) => (layout, Some(at)),
        None => (Value::Null, None),
    };
    Ok(ok(json!({ "layout": layout, "at": at })))
}

/// The desk, whole: what the panel has now.
async fn write(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(key): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    Body(layout): Body<Value>,
) -> ApiResult<Value> {
    let row = row_of(&app, &caller, &key)?;
    if !layout.is_object() {
        return Err(ApiError::bad_request(crate::tr!(services::desk_is_json)));
    }
    // A list of one, as the table keeps its items.
    let items = serde_json::to_string(std::slice::from_ref(&layout))?;
    if items.len() > MAX_BYTES {
        return Err(ApiError::bad_request(crate::tr!(services::desk_is_over)));
    }
    let old = desks::kept(&app.db, &row.row)?.map(|(layout, _)| layout).filter(Value::is_object);
    let at = now_iso();
    app.db.with(|c| {
        c.execute(
            "INSERT INTO state (kind, device, items, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (kind, device) DO UPDATE SET items = excluded.items, updated_at = excluded.updated_at",
            params![KIND, row.row, items, at],
        )
    })?;
    told(&app, &row, old.as_ref(), Some(&layout), &query);
    changed(&app, &row, &at);
    Ok(ok(json!({ "at": at })))
}

/// «Расставить заново» from the start: the kept desk is gone, the panel lays out its starting one.
async fn reset(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(key): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<StatusCode, ApiError> {
    let row = row_of(&app, &caller, &key)?;
    let old = desks::kept(&app.db, &row.row)?.map(|(layout, _)| layout).filter(Value::is_object);
    app.db.with(|c| c.execute("DELETE FROM state WHERE kind = ?1 AND device = ?2", params![KIND, row.row]))?;
    told(&app, &row, old.as_ref(), None, &query);
    changed(&app, &row, "");
    Ok(StatusCode::NO_CONTENT)
}

/// What the panel sends to pin an agent's card: the card as the kit draws it, the agent's system (`agent-<key id>`,
/// a work's `system`), the desk's key, and where the card came from.
#[derive(Debug, serde::Deserialize)]
struct PinBody {
    card: Value,
    #[serde(default)]
    title: Option<String>,
    agent: String,
    desk: String,
    #[serde(default)]
    from: Option<String>,
}

/// The longest agent's id and origin.
const NAME_MAX: usize = 80;

/// A pinned card's desk as this caller sees it: the desk's row, when it is the one the card stands on. Anyone else is
/// told there is no such card.
fn row_of_pinned(app: &App, caller: &Caller, pinned: &Pinned) -> Result<Row, ApiError> {
    let gone = || ApiError::not_found(crate::tr!(services::there_is_no_such_card));
    let key = match pinned.desk.split_once(':') {
        Some(("project", _)) => pinned.desk.clone(),
        Some((role, _)) => role.to_string(),
        None => return Err(gone()),
    };
    match row_of(app, caller, &key) {
        Ok(row) if row.row == pinned.desk => Ok(row),
        Ok(_) => Err(gone()),
        Err(refused) if refused.status == StatusCode::UNAUTHORIZED => Err(refused),
        Err(_) => Err(gone()),
    }
}

fn pinned_or_gone(app: &App, id: &str) -> Result<Pinned, ApiError> {
    pinned::pinned(&app.db, id)?.ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such_card)))
}

/// «Поставить на стол» under an agent's card: kept with its agent, its key added to the desk (a `desk.change`).
async fn pin(State(app): State<Arc<App>>, caller: Caller, Body(body): Body<PinBody>) -> ApiResult<Value> {
    let row = row_of(&app, &caller, &body.desk)?;
    if !body.card.is_object() {
        return Err(ApiError::bad_request(crate::tr!(services::card_must_be)));
    }
    if body.card.to_string().len() > pinned::CARD_MAX {
        return Err(ApiError::bad_request(crate::tr!(services::card_is_over)));
    }
    let problems = crate::bus::cards::check(&body.card);
    if !problems.is_empty() {
        return Err(ApiError::bad_request(problems.join("\n")));
    }
    let agent = body.agent.trim();
    let fine = |text: &str| !text.is_empty() && text.chars().count() <= NAME_MAX && !text.chars().any(char::is_control);
    if !fine(agent) {
        return Err(ApiError::bad_request(crate::tr!(works::field_field_is, field = "agent")));
    }
    let origin = body.from.as_deref().map(str::trim).filter(|from| !from.is_empty());
    if origin.is_some_and(|from| !fine(from)) {
        return Err(ApiError::bad_request(crate::tr!(services::field_field_is, field = "from")));
    }
    let title = body
        .title
        .as_deref()
        .map(|title| title.trim().chars().take(pinned::TITLE_MAX).collect::<String>())
        .filter(|title| !title.is_empty());
    let new = NewPinned {
        agent: pinned::agent_id(agent),
        desk: row.row.clone(),
        title,
        card: body.card,
        origin: origin.map(str::to_string),
        created_by: row.who.clone(),
    };
    let (card, at) = pinned::pin(&app.db, new)?;
    let data = json!({ "desk": row.desk, "what": "pin", "widget": card.key(), "agent": card.agent });
    let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, row.who.clone(), How::Said);
    app.db.course().write(event.data(data));
    changed(&app, &row, &at);
    Ok(created(json!({ "id": card.id, "key": card.key() })))
}

/// A pinned card, for whoever sees its desk.
async fn card(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    let card = pinned_or_gone(&app, &id)?;
    row_of_pinned(&app, &caller, &card)?;
    let mut answer = json!({ "id": card.id, "agent": card.agent, "card": card.card, "at": card.updated_at });
    if let Some(title) = card.title {
        answer["title"] = json!(title);
    }
    Ok(ok(answer))
}

/// A pinned card taken off its desk: it goes, and its key leaves the layout (a `desk.change`).
async fn unpin(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let card = pinned_or_gone(&app, &id)?;
    let row = row_of_pinned(&app, &caller, &card)?;
    let at = pinned::unpin(&app.db, &card.id)?
        .ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such_card)))?;
    let data = json!({ "desk": row.desk, "what": "unpin", "widget": card.key(), "agent": card.agent });
    let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, row.who.clone(), How::Said);
    app.db.course().write(event.data(data));
    for float in app.screen.forget(&card.key()) {
        app.screen.note(row.who.clone(), "off_screen", &float);
    }
    changed(&app, &row, &at);
    Ok(StatusCode::NO_CONTENT)
}

/// The widgets the computer kept on its desktop, without the agents' cards of this home that are deleted: a window of
/// one would stand empty. Another home's cards and a card that could not be read stay.
pub fn still_there(db: &Db, saved: Vec<Float>) -> Vec<Float> {
    let gone = |float: &Float| {
        float.via.is_none()
            && float.widget.strip_prefix(pinned::KEY).is_some_and(|id| matches!(pinned::pinned(db, id), Ok(None)))
    };
    saved.into_iter().filter(|float| !gone(float)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::core::identity::principal::{api_key_principal, household_principal, user_principal};
    use crate::core::identity::Role;

    fn app_in(dir: &std::path::Path) -> Arc<App> {
        let text = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
        let env = Env::from_pairs([
            ("STATE_DIR", String::new()),
            ("PACKAGES_DIR", text("packages")),
            ("DATA_DIR", text("data")),
            ("VOICE_LAB_DIR", text("voice-lab")),
            ("TTS_MODELS_DIR", text("voices")),
        ]);
        App::build(Config::for_tests(&env)).unwrap()
    }

    fn person(app: &Arc<App>, id: &str, name: &str, role: Role) -> Caller {
        Caller::local(app.clone(), Some(user_principal(id, name, role, None)))
    }

    fn no_why() -> Query<HashMap<String, String>> {
        Query(HashMap::new())
    }

    fn why(why: &str, widgets: &str) -> Query<HashMap<String, String>> {
        Query(HashMap::from([("why".to_string(), why.to_string()), ("widget".to_string(), widgets.to_string())]))
    }

    fn status<T>(result: Result<T, ApiError>) -> u16 {
        result.err().map_or(200, |refused| refused.status.as_u16())
    }

    /// A household project (made at a station) and one person's own.
    fn projects(app: &Arc<App>) -> (String, String) {
        let household = crate::core::identity::principal::household_principal(Role::Admin, None);
        let cafe = app.chat.create_project(&household, "Кофейня").unwrap().id;
        let barista = user_principal("u-barista", "Бариста", Role::Member, None);
        let own = app.chat.create_project(&barista, "Своё").unwrap().id;
        (cafe, own)
    }

    /// docs/plans/widgets-apps.md, stage 2: a project's desk is everyone's who sees the project — the home's project
    /// is shared, a person's own is theirs (anyone else, an admin too, is told there is no such project); a key has
    /// none; the personal desks stay as they were.
    #[tokio::test]
    async fn a_project_desk_belongs_to_who_sees_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let (cafe, own) = projects(&app);
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        let cook = || person(&app, "u-cook", "Повар", Role::Member);
        let admin = || person(&app, "u-admin", "Администратор", Role::Admin);
        let desk = json!({ "v": 1, "added": ["core.notes"] });
        let put = |caller: Caller, key: String, layout: Value| {
            write(State(app.clone()), caller, Path(key), no_why(), Body(layout))
        };
        let get = |caller: Caller, key: String| read(State(app.clone()), caller, Path(key));
        let cafe_key = format!("project:{cafe}");
        put(barista(), cafe_key.clone(), desk.clone()).await.unwrap();
        assert_eq!(get(cook(), cafe_key.clone()).await.unwrap().1["layout"], desk, "the home's project: shared");
        let own_key = format!("project:{own}");
        put(barista(), own_key.clone(), desk.clone()).await.unwrap();
        assert_eq!(get(barista(), own_key.clone()).await.unwrap().1["layout"], desk);
        assert_eq!(status(get(cook(), own_key.clone()).await), 404, "another person's project");
        assert_eq!(status(get(admin(), own_key.clone()).await), 404, "an admin's too");
        assert_eq!(status(put(cook(), own_key.clone(), json!({ "v": 1 })).await), 404);
        let key = Caller::local(app.clone(), Some(api_key_principal("k1", "Скрипт", &["station.view".into()])));
        assert_eq!(status(get(key, cafe_key.clone()).await), 403);
        assert_eq!(status(get(barista(), "project:t-000000000000".into()).await), 404, "no such project");
        assert_eq!(status(get(barista(), "project:".into()).await), 404);
        assert_eq!(status(get(Caller::local(app.clone(), None), cafe_key.clone()).await), 401);
        // The personal desks are untouched: the person's own stays empty.
        assert_eq!(get(barista(), "gateway".into()).await.unwrap().1["layout"], Value::Null);
        // The project goes, its desk with it.
        let household = crate::core::identity::principal::household_principal(Role::Admin, None);
        app.chat.delete_project(&household, &cafe).unwrap();
        assert_eq!(status(get(barista(), cafe_key).await), 404);
        assert_eq!(desks::kept(&app.db, &desks::project_row(&cafe)).unwrap(), None);
    }

    #[tokio::test]
    async fn two_people_write_one_desk_and_the_later_write_wins() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let (cafe, _) = projects(&app);
        let key = format!("project:{cafe}");
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        let cook = person(&app, "u-cook", "Повар", Role::Member);
        let first = json!({ "v": 1, "added": ["core.notes"] });
        let second = json!({ "v": 1, "added": ["core.timers"] });
        write(State(app.clone()), barista(), Path(key.clone()), no_why(), Body(first)).await.unwrap();
        let at = write(State(app.clone()), cook, Path(key.clone()), no_why(), Body(second.clone())).await.unwrap().1;
        let kept = read(State(app.clone()), barista(), Path(key)).await.unwrap().1;
        assert_eq!((kept["layout"].clone(), kept["at"].clone()), (second, at["at"].clone()));
    }

    /// Rule 4: each change a person made on a desk is a `desk.change` event, with who made it; the desk's own places,
    /// the zoom and the view are none.
    #[tokio::test]
    async fn each_change_is_a_desk_change_event_with_who() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let (cafe, _) = projects(&app);
        let key = format!("project:{cafe}");
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        let put = |layout: Value, query: Query<HashMap<String, String>>| {
            write(State(app.clone()), barista(), Path(key.clone()), query, Body(layout))
        };
        let card = "package.p-0123456789ab.card.sales";
        let mut desk =
            json!({ "v": 1, "added": ["core.notes"], "hidden": [], "places": { "core.notes": { "x": 0, "y": 0 } } });
        put(desk.clone(), no_why()).await.unwrap();
        // Landed from «Примерка».
        desk["added"] = json!(["core.notes", card]);
        desk["fresh"] = json!({ card: 1 });
        put(desk.clone(), no_why()).await.unwrap();
        // The desk's own place for it, a zoom and a view: nothing.
        desk["places"][card] = json!({ "x": 340, "y": 0 });
        desk["zoom"] = json!(0.9);
        desk["pan"] = json!({ "x": 5, "y": 5 });
        put(desk.clone(), no_why()).await.unwrap();
        // Moved by hand; made full width, normal again; locked.
        desk["places"]["core.notes"] = json!({ "x": 0, "y": 300 });
        put(desk.clone(), why("move", "core.notes")).await.unwrap();
        desk["places"][card] = json!({ "x": -660, "y": 0, "full": true });
        put(desk.clone(), no_why()).await.unwrap();
        desk["places"][card] = json!({ "x": -660, "y": 0 });
        desk["locked"] = json!(true);
        put(desk.clone(), no_why()).await.unwrap();
        // Laid out again; put back; removed.
        put(json!({ "v": 1, "added": ["core.notes", card], "locked": true }), why("reset", "")).await.unwrap();
        put(desk.clone(), why("restore", "")).await.unwrap();
        desk["added"] = json!([card]);
        desk["hidden"] = json!(["core.notes"]);
        put(desk.clone(), no_why()).await.unwrap();
        // Taken away whole, by the household's panel on the personal desk.
        let household = || {
            let principal = crate::core::identity::principal::household_principal(Role::Admin, None);
            Caller::local(app.clone(), Some(principal))
        };
        let timers = json!({ "v": 1, "added": ["core.timers"] });
        write(State(app.clone()), household(), Path("gateway".into()), no_why(), Body(timers)).await.unwrap();
        reset(State(app.clone()), household(), Path("gateway".into()), why("reset", "")).await.unwrap();

        let filter = course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
        let events = course::read(&app.db, &filter).unwrap();
        let seen: Vec<String> = events
            .iter()
            .map(|event| {
                let event = &event.event;
                let data = event.data.clone().unwrap_or_default();
                let widget = data["widget"].as_str().map(|widget| format!(":{widget}")).unwrap_or_default();
                format!(
                    "{} {} {}{widget} {}",
                    event.who,
                    data["desk"].as_str().unwrap_or_default(),
                    data["what"].as_str().unwrap_or_default(),
                    serde_json::to_value(event.how).unwrap().as_str().unwrap_or_default()
                )
            })
            .collect();
        let project = |what: &str, how: &str| format!("person-u-barista {key} {what} {how}");
        assert_eq!(
            seen,
            [
                project("add:core.notes", "said"),
                project(&format!("land:{card}"), "seen"),
                project("move:core.notes", "said"),
                project(&format!("full:{card}"), "said"),
                project(&format!("normal:{card}"), "said"),
                project("lock", "said"),
                project("reset", "said"),
                project("restore", "said"),
                project("remove:core.notes", "said"),
                "household gateway add:core.timers said".to_string(),
                "household gateway reset said".to_string(),
            ]
        );
    }

    /// docs/plans/desk-widgets.md: the conversion to the grid is one `grid` event, a hand size change is `resized`
    /// with the size, the phone's own with `phone`, and a move on the grid is a new cell; each with who.
    #[tokio::test]
    async fn the_grid_s_conversion_sizes_and_moves_are_desk_change_events() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        let put = |layout: Value, query: Query<HashMap<String, String>>| {
            write(State(app.clone()), barista(), Path("gateway".into()), query, Body(layout))
        };
        let card = "package.p-0123456789ab.card.sales";
        let canvas = json!({ "v": 1, "added": [card], "hidden": [], "places": { card: { "x": 0, "y": 0 } } });
        put(canvas.clone(), no_why()).await.unwrap();
        let mut grid = canvas.clone();
        grid["grid"] = json!(1);
        grid["cells"] = json!({ "core.hub": { "col": 0, "row": 0, "size": "large" }, card: { "col": 4, "row": 0, "size": "wide" } });
        put(grid.clone(), why("grid", "")).await.unwrap();
        grid["cells"][card]["size"] = json!("small");
        put(grid.clone(), why("size", card)).await.unwrap();
        grid["phone"] = json!({ "sizes": { card: "wide" } });
        put(grid.clone(), why("size", card)).await.unwrap();
        grid["cells"][card]["row"] = json!(4);
        put(grid.clone(), why("move", &format!("{card},core.hub"))).await.unwrap();

        let filter = course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
        let seen: Vec<Value> = course::read(&app.db, &filter)
            .unwrap()
            .iter()
            .map(|stored| {
                let mut data = stored.event.data.clone().unwrap_or_default();
                data["how"] = serde_json::to_value(stored.event.how).unwrap();
                data["who"] = json!(stored.event.who);
                data
            })
            .collect();
        let who = "person-u-barista";
        assert_eq!(
            seen,
            [
                json!({ "desk": "gateway", "what": "add", "widget": card, "how": "said", "who": who }),
                json!({ "desk": "gateway", "what": "grid", "how": "seen", "who": who }),
                json!({ "desk": "gateway", "what": "resized", "widget": card, "size": "small", "how": "said", "who": who }),
                json!({ "desk": "gateway", "what": "resized", "widget": card, "size": "wide", "phone": true,
                    "how": "said", "who": who }),
                json!({ "desk": "gateway", "what": "move", "widget": card, "how": "said", "who": who }),
            ]
        );
        // What stands on it, in the cells' reading order.
        assert_eq!(keys_on(&grid), ["core.hub", card]);
    }

    #[tokio::test]
    async fn a_project_desk_write_is_told_to_the_panels() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let (cafe, _) = projects(&app);
        let key = format!("project:{cafe}");
        let mut events = app.events.subscribe();
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        write(State(app.clone()), barista(), Path("gateway".into()), no_why(), Body(json!({ "v": 1 }))).await.unwrap();
        let at =
            write(State(app.clone()), barista(), Path(key.clone()), no_why(), Body(json!({ "v": 1 }))).await.unwrap().1;
        reset(State(app.clone()), barista(), Path(key.clone()), no_why()).await.unwrap();
        let told: Vec<(String, String)> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match &*event {
                GatewayEvent::DeskChanged { desk, at } => Some((desk.clone(), at.clone())),
                _ => None,
            })
            .collect();
        let at = at["at"].as_str().unwrap().to_string();
        assert_eq!(told, [(key.clone(), at), (key, String::new())], "the project's desk only, never the layout");
    }

    fn pin_body(desk: &str, card: Value) -> Body<PinBody> {
        Body(PinBody {
            card,
            title: Some("Выручка".into()),
            agent: "agent-a1b2c3d4e5f6".into(),
            desk: desk.into(),
            from: Some("w-0123456789ab".into()),
        })
    }

    fn sales() -> Value {
        json!({ "say": "Выручка за день.", "big": "12 400 ₽", "cap": "Выручка за день" })
    }

    /// docs/plans/widgets-apps.md, §9: «Поставить на стол» keeps the agent's card on that desk, its key in the layout;
    /// whoever sees the desk reads it, anyone else is told there is none; taking it away takes its key too; a
    /// project's pinned cards go with the project.
    #[tokio::test]
    async fn a_deleted_card_leaves_the_computers_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let cook = || person(&app, "u-cook", "Повар", Role::Member);
        app.screen.set_available(true);
        let mut keys = Vec::new();
        for _ in 0..2 {
            let made = pin(State(app.clone()), cook(), pin_body("gateway", sales())).await.unwrap().1;
            keys.push(made["key"].as_str().unwrap().to_string());
            app.screen.pin(&keys[keys.len() - 1], "Выручка", None, None).unwrap();
        }
        app.screen.pin(&keys[0], "Выручка", Some("link:hub"), None).unwrap();
        app.screen.pin("core.clock", "Часы", None, None).unwrap();
        let kept = app.screen.floats();

        let id = keys[0].strip_prefix(pinned::KEY).unwrap().to_string();
        assert_eq!(unpin(State(app.clone()), cook(), Path(id)).await.unwrap(), StatusCode::NO_CONTENT);
        let on = |floats: &[Float]| floats.iter().map(|float| float.widget.clone()).collect::<Vec<_>>();
        let left = [keys[1].clone(), keys[0].clone(), "core.clock".to_string()];
        assert_eq!(on(&app.screen.floats()), left, "the other home's card of the same key stays");
        let filter = course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
        let seen = course::read(&app.db, &filter).unwrap();
        let off = seen.iter().filter_map(|event| event.event.data.clone()).filter(|data| data["what"] == "off_screen");
        assert_eq!(off.count(), 1, "the one event log says it left the screen");

        // A list kept before the card was deleted: the next start gives back only what is there.
        assert_eq!(on(&still_there(&app.db, kept)), left);
    }

    #[tokio::test]
    async fn an_agents_card_pinned_to_a_desk_is_seen_by_whoever_sees_the_desk() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let (cafe, own) = projects(&app);
        let barista = || person(&app, "u-barista", "Бариста", Role::Member);
        let cook = || person(&app, "u-cook", "Повар", Role::Member);
        let admin = || person(&app, "u-admin", "Администратор", Role::Admin);
        let cafe_key = format!("project:{cafe}");
        let mut events = app.events.subscribe();

        let pinned = pin(State(app.clone()), barista(), pin_body(&cafe_key, sales())).await.unwrap();
        assert_eq!(pinned.0, StatusCode::CREATED);
        let id = pinned.1["id"].as_str().unwrap().to_string();
        assert_eq!(pinned.1, json!({ "id": id, "key": format!("pinned.{id}") }));
        let layout = read(State(app.clone()), cook(), Path(cafe_key.clone())).await.unwrap().1;
        assert_eq!(layout["layout"]["added"], json!([format!("pinned.{id}")]));
        assert!(
            std::iter::from_fn(|| events.try_recv().ok())
                .any(|event| matches!(&*event, GatewayEvent::DeskChanged { desk, .. } if *desk == cafe_key)),
            "the panels showing the project's desk read it again"
        );
        // The home's project: everyone reads it.
        let got = card(State(app.clone()), cook(), Path(id.clone())).await.unwrap().1;
        let at = got["at"].clone();
        assert!(at.is_string());
        assert_eq!(
            got,
            json!({ "id": id, "agent": "agent-a1b2c3d4e5f6", "title": "Выручка", "card": sales(), "at": at })
        );

        // A person's own desk and own project: theirs alone, an admin too is told there is none.
        let mine = pin(State(app.clone()), barista(), pin_body("gateway", sales())).await.unwrap().1;
        let mine = mine["id"].as_str().unwrap().to_string();
        let in_own = pin(State(app.clone()), barista(), pin_body(&format!("project:{own}"), sales())).await.unwrap().1;
        let in_own = in_own["id"].as_str().unwrap().to_string();
        for other in [cook(), admin()] {
            assert_eq!(status(card(State(app.clone()), other, Path(mine.clone())).await), 404);
        }
        assert_eq!(status(card(State(app.clone()), cook(), Path(in_own.clone())).await), 404);
        assert_eq!(status(unpin(State(app.clone()), cook(), Path(mine.clone())).await), 404);
        assert_eq!(status(card(State(app.clone()), barista(), Path(mine.clone())).await), 200);
        let key = Caller::local(app.clone(), Some(api_key_principal("k1", "Скрипт", &["station.view".into()])));
        assert_eq!(status(card(State(app.clone()), key, Path(id.clone())).await), 404);
        assert_eq!(status(card(State(app.clone()), Caller::local(app.clone(), None), Path(id.clone())).await), 401);
        // Pinning on a desk one cannot write, or a card the kit does not draw.
        let refused = pin(State(app.clone()), cook(), pin_body(&format!("project:{own}"), sales())).await;
        assert_eq!(status(refused), 404);
        let unknown = pin(State(app.clone()), barista(), pin_body("gateway", json!({ "hologram": 1 }))).await;
        assert_eq!(status(unknown), 400);
        assert_eq!(status(pin(State(app.clone()), barista(), pin_body("gateway", json!([1]))).await), 400);

        // Taken away: gone, and its key leaves the layout.
        assert_eq!(unpin(State(app.clone()), cook(), Path(id.clone())).await.unwrap(), StatusCode::NO_CONTENT);
        assert_eq!(status(card(State(app.clone()), barista(), Path(id.clone())).await), 404);
        let layout = read(State(app.clone()), cook(), Path(cafe_key.clone())).await.unwrap().1;
        assert_eq!(layout["layout"]["added"], json!([]));

        // The project goes, its pinned cards with it.
        app.chat.delete_project(&user_principal("u-barista", "Бариста", Role::Member, None), &own).unwrap();
        assert_eq!(pinned::pinned(&app.db, &in_own).unwrap(), None);
        assert!(pinned::pinned(&app.db, &mine).unwrap().is_some(), "a personal desk's stays");

        // Rule 4: the pin and the unpin are `desk.change` events with who; never the card.
        let filter = course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
        let seen: Vec<String> = course::read(&app.db, &filter)
            .unwrap()
            .iter()
            .map(|event| {
                let data = event.event.data.clone().unwrap_or_default();
                assert!(data.get("card").is_none());
                format!("{} {} {}", event.event.who, data["what"].as_str().unwrap(), data["agent"].as_str().unwrap())
            })
            .collect();
        assert_eq!(
            seen,
            [
                "person-u-barista pin agent-a1b2c3d4e5f6",
                "person-u-barista pin agent-a1b2c3d4e5f6",
                "person-u-barista pin agent-a1b2c3d4e5f6",
                "person-u-cook unpin agent-a1b2c3d4e5f6",
            ]
        );
    }

    #[tokio::test]
    async fn keeps_each_persons_desk_per_role_whole_and_forgets_it_on_reset() {
        let dir = tempfile::tempdir().unwrap();
        let app = app_in(dir.path());
        let anya = || Caller::local(app.clone(), Some(user_principal("u1", "Аня", Role::Member, None)));
        let borya = || Caller::local(app.clone(), Some(user_principal("u2", "Боря", Role::Admin, None)));
        let read_of = |caller: Caller, role: &str| read(State(app.clone()), caller, Path(role.into()));

        // Nothing kept: the panel lays out its starting desk.
        assert_eq!(read_of(anya(), "gateway").await.unwrap().1, json!({ "layout": null, "at": null }));

        let desk = json!({ "v": 1, "hidden": ["core.recent"], "places": { "core.mode": { "x": 10, "y": 20 } }, "locked": true });
        let saved =
            write(State(app.clone()), anya(), Path("gateway".into()), Query(HashMap::new()), Body(desk.clone()))
                .await
                .unwrap()
                .1;
        assert!(saved["at"].is_string());
        let kept = read_of(anya(), "gateway").await.unwrap().1;
        assert_eq!((kept["layout"].clone(), kept["at"].clone()), (desk.clone(), saved["at"].clone()));
        // Another person, the other role: their own desks.
        assert_eq!(read_of(borya(), "gateway").await.unwrap().1["layout"], Value::Null);
        assert_eq!(read_of(anya(), "helper").await.unwrap().1["layout"], Value::Null);
        // The household, without people, keeps one too.
        let household = Caller::local(app.clone(), Some(household_principal(Role::Admin, None)));
        write(State(app.clone()), household, Path("helper".into()), Query(HashMap::new()), Body(json!({ "v": 1 })))
            .await
            .unwrap();

        // A key has no desk; an unknown role, a list or a huge desk are refused.
        let key = Caller::local(app.clone(), Some(api_key_principal("k1", "Скрипт", &["station.view".into()])));
        assert_eq!(read_of(key, "gateway").await.err().unwrap().status, StatusCode::FORBIDDEN);
        assert_eq!(read_of(anya(), "kitchen").await.err().unwrap().status, StatusCode::NOT_FOUND);
        let list =
            write(State(app.clone()), anya(), Path("gateway".into()), Query(HashMap::new()), Body(json!([1, 2]))).await;
        assert_eq!(list.err().unwrap().status, StatusCode::BAD_REQUEST);
        let huge = json!({ "v": 1, "note": "щ".repeat(40_000) });
        let huge = write(State(app.clone()), anya(), Path("gateway".into()), Query(HashMap::new()), Body(huge)).await;
        assert_eq!(huge.err().unwrap().status, StatusCode::BAD_REQUEST);
        assert_eq!(read_of(anya(), "gateway").await.unwrap().1["layout"], desk, "a refused write keeps the desk");

        // Reset: back to the starting desk.
        let reset = reset(State(app.clone()), anya(), Path("gateway".into()), Query(HashMap::new())).await.unwrap();
        assert_eq!(reset, StatusCode::NO_CONTENT);
        assert_eq!(read_of(anya(), "gateway").await.unwrap().1["layout"], Value::Null);
        // Without signing in — nothing.
        let nobody = Caller::local(app.clone(), None);
        assert_eq!(read_of(nobody, "gateway").await.err().unwrap().status, StatusCode::UNAUTHORIZED);
    }
}
