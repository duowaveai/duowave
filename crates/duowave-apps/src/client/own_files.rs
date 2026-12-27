//! A changed file of the person's own folder: what the buttons «Заменить в папке», «Положить рядом» and «Вернуть
//! прежний» say and do (docs/plans/file-marks.md, section 10; docs/plans/phone-tasks/README.md, section 8a).
//!
//! - `POST /api/v1/talk/results/{id}/put {version, with?: [id…], anyway?}` → the result again. 409 with words: the person
//!   changed the file there meanwhile (`anyway` puts it all the same); 423: it is open in another program, or an agent
//!   changes it now; 507: no room to keep the one before.
//! - `POST …/{id}/beside {version, with?}` → the same with `put: {address, name}`, where the copy lies.
//! - `POST …/{id}/unput` → the result again.
//!
//! **Only a person's press comes here**, never an agent. **Rights:** whoever may change the result and sees the folder
//! from where they are, never a guest. It goes by the disk, so a file's size has no limit.

use std::path::Path;
use std::sync::Arc;

use axum::extract;
use axum::http::StatusCode;
use axum::routing::post;
use axum::Router;
use serde::{Deserialize, Serialize};

use super::results::{aside, drawn, Held, RouteNeeds};
use crate::bus::providers::files::{places, Files};
use crate::bus::{Bus, BusFolders};
use crate::core::identity::roles::Role;
use crate::files::diff::{self, Row};
use crate::files::No;
use crate::gateway::media::engine::sniff_file;
use crate::gateway::media::probe;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::talk::own_files::{Pressed, Refused};
use crate::talk::result_view::ResultView;
use crate::talk::results::{is_file, name_in};
use crate::talk::TalkLayer;
use crate::utils::preview;

/// What changed is said in this many lines at most.
const ROWS: usize = 3;
/// Files of one press, at most.
const MOST: usize = 500;

pub(super) fn routes<S: RouteNeeds>() -> Router<S> {
    let of_it = |act: &str| format!("/api/v1/talk/results/{{id}}/{act}");
    Router::new()
        .route(&of_it("put"), post(put))
        .route(&of_it("beside"), post(beside))
        .route(&of_it("unput"), post(unput))
}

/// What waits for a press, for an opened result.
#[derive(Debug, Serialize)]
pub(super) struct Waits {
    /// The folder's name for people.
    folder: String,
    /// What changed, counted by the hub and not told by the agent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rows: Vec<Row>,
    /// How many changes more there are.
    #[serde(skip_serializing_if = "is_none")]
    more: usize,
    /// The other files of its task that wait too: one press takes them all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    with: Vec<With>,
    /// Why this person cannot press here and now.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

#[derive(Debug, Serialize)]
struct With {
    id: String,
    title: String,
    version: u32,
}

/// The buttons under an opened result.
#[derive(Debug, Default)]
pub(super) struct Press {
    pub waits: Option<Waits>,
    pub put: bool,
    pub beside: bool,
    pub unput: bool,
}

/// `change`: the person may change the result.
pub(super) fn press(held: &Held, files: Option<&Files>, change: bool) -> Press {
    let (results, kept) = (&held.results, &held.kept);
    if !is_file(&kept.kind) || kept.removed_at.is_some() {
        return Press::default();
    }
    let closed = match change {
        true => closed(held, files).err().map(|error| error.message),
        false => Some(crate::tr!(works::only_one_who)),
    };
    let may = closed.is_none();
    if !results.waits(kept) {
        return Press { unput: may && results.can_go_back(kept), ..Press::default() };
    }
    let (rows, count) =
        results.both(kept).map(|(was, now)| changes(&was, &now, name_in(&kept.of.id))).unwrap_or_default();
    let with = |other: crate::talk::results::Kept| With { id: other.id, title: other.title, version: other.version };
    let waits = Waits {
        folder: folder_of(&kept.of.id),
        more: count - rows.len(),
        rows,
        with: results.waiting_with(kept).into_iter().map(with).collect(),
        why: closed,
    };
    Press { put: may && results.takes_its_place(kept), beside: may, unput: false, waits: Some(waits) }
}

/// Whether this person writes to the file's folder from where they are; else the words why not.
fn closed(held: &Held, files: Option<&Files>) -> Result<(), ApiError> {
    if held.principal.role == Some(Role::Guest) {
        return Err(ApiError::forbidden(crate::tr!(plugins::folder_is_closed_to_you)));
    }
    held.home_only(files).map(|_| ())
}

/// The name people know the folder of a file by.
fn folder_of(address: &str) -> String {
    let folder = address.rsplit_once('/').map_or(address, |(folder, _)| folder);
    let name = name_in(folder);
    places::label(name).unwrap_or_else(|| name.to_string())
}

/// What changed between two files, in a few words: lines of a text or a table, a picture's size, a film's length.
fn changes(was: &Path, now: &Path, name: &str) -> (Vec<Row>, usize) {
    use crate::talk::result_view::{look_of, Look};
    let one = |was: Option<String>, now: Option<String>| match (was, now) {
        (Some(was), Some(now)) if was != now => (vec![Row { was, now }], 1),
        _ => (Vec::new(), 0),
    };
    match look_of(name) {
        Look::Picture => {
            let size = |file: &Path| preview::size_of(file).map(|(wide, high)| format!("{wide} × {high}"));
            one(size(was), size(now))
        }
        Look::Film | Look::Sound => {
            let length = |file: &Path| probe::duration(file, sniff_file(file)?).map(clock);
            one(length(was), length(now))
        }
        _ => {
            let text = |file: &Path| crate::bus::providers::files::text::text_of(file).ok();
            match (text(was), text(now)) {
                (Some(was), Some(now)) => {
                    let (mut rows, count) = diff::rows(&was, &now, ROWS);
                    if look_of(name) == Look::Markdown {
                        rows = rows.into_iter().map(as_read).collect();
                    }
                    (rows, count)
                }
                _ => (Vec::new(), 0),
            }
        }
    }
}

/// A row of a Markdown text as it is read: without the signs of bold words and of headings. When nothing but the signs
/// changed they are what there is to show.
fn as_read(row: Row) -> Row {
    let read = |text: &str| text.trim_start_matches('#').trim_start().replace("**", "").replace("__", "");
    let (was, now) = (read(&row.was), read(&row.now));
    if was == now {
        row
    } else {
        Row { was, now }
    }
}

/// «1:02:07», «0:48».
fn clock(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// A version's bytes were spoilt on the disk: it goes nowhere.
pub(super) fn spoilt() -> ApiError {
    ApiError::new(StatusCode::GONE, crate::tr!(works::file_version_spoilt))
}

/// Why nothing was done, in words. `many`: the press was of several, and the one that did not go is named.
fn refusal(refused: Refused, many: bool) -> ApiError {
    let words = match &refused.no {
        No::Gone => crate::tr!(works::file_put_gone),
        No::Spoilt => crate::tr!(works::file_version_spoilt),
        No::Changed => crate::tr!(works::file_put_changed),
        No::Other => crate::tr!(works::file_put_other),
        No::NoRoom => crate::tr!(works::file_put_no_room),
        No::Busy => crate::tr!(works::file_put_busy),
        No::Closed => crate::tr!(works::file_put_closed),
        No::Failed(error) => crate::tr!(works::file_put_failed, error = error),
    };
    let words = if many { crate::tr!(works::file_put_of, title = refused.title, why = words) } else { words };
    match refused.no {
        No::Gone => ApiError::not_found(words),
        No::Spoilt => ApiError::new(StatusCode::GONE, words),
        No::NoRoom => ApiError::new(StatusCode::INSUFFICIENT_STORAGE, words),
        No::Closed => ApiError::forbidden(words),
        No::Failed(_) => ApiError::internal(words),
        // The one refusal «Всё равно заменить» answers.
        No::Changed => ApiError::conflict(words),
        No::Other => ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, words),
        No::Busy => ApiError::new(StatusCode::LOCKED, words),
    }
}

#[derive(Debug, Deserialize)]
struct Asked {
    version: u32,
    #[serde(default)]
    with: Vec<String>,
    #[serde(default)]
    anyway: bool,
}

/// The result again, and where its copy lies now.
#[derive(Debug, Serialize)]
struct Done {
    #[serde(flatten)]
    result: ResultView,
    #[serde(skip_serializing_if = "Option::is_none")]
    put: Option<Lies>,
}

#[derive(Debug, Serialize)]
struct Lies {
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,
    name: String,
}

/// The result pressed on with the others named: each this person's to change, in a folder open to them.
fn all_of(
    talk: &TalkLayer,
    caller: &Caller,
    files: Option<&Files>,
    id: &str,
    asked: &Asked,
) -> Result<(Held, Vec<Pressed>), ApiError> {
    if asked.with.len() >= MOST {
        return Err(ApiError::field("with", "500"));
    }
    let first = Held::to_change(talk, caller, id, Some(asked.version))?;
    let mut pressed = vec![Pressed { kept: first.kept.clone(), version: asked.version }];
    let check = |held: &Held| -> Result<(), ApiError> {
        closed(held, files)?;
        if talk.changes_now(&held.kept) {
            return Err(ApiError::new(StatusCode::LOCKED, crate::tr!(works::agent_changes_it_now)));
        }
        Ok(())
    };
    check(&first)?;
    for other in asked.with.iter().filter(|other| *other != id) {
        let held = Held::to_change(talk, caller, other, None)?;
        check(&held)?;
        if pressed.iter().all(|one| one.kept.id != held.kept.id) {
            pressed.push(Pressed { version: held.kept.version, kept: held.kept });
        }
    }
    Ok((first, pressed))
}

async fn put(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    extract::Path(id): extract::Path<String>,
    Body(asked): Body<Asked>,
) -> ApiResult<Done> {
    let done = aside(move || {
        let files = bus.files();
        let (held, pressed) = all_of(&talk, &caller, files.as_deref(), &id, &asked)?;
        let (results, who) = (held.results.clone(), held.who());
        let went = results.put_into_folder(&pressed, asked.anyway, &who);
        went.map_err(|refused| refusal(refused, pressed.len() > 1))?;
        looked_over(&talk, &held);
        Ok::<_, ApiError>(Done { result: again(&talk, &held), put: None })
    });
    Ok(ok(done.await??))
}

async fn beside(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    extract::Path(id): extract::Path<String>,
    Body(asked): Body<Asked>,
) -> ApiResult<Done> {
    let done = aside(move || {
        let files = bus.files();
        let (held, pressed) = all_of(&talk, &caller, files.as_deref(), &id, &asked)?;
        let (results, who) = (held.results.clone(), held.who());
        let went = results.put_beside(&pressed, &crate::tr!(works::file_put_folder), &who);
        let made = went.map_err(|refused| refusal(refused, pressed.len() > 1))?;
        looked_over(&talk, &held);
        // Of several it is the folder they lie in.
        let lies = made.first().and_then(|first| if made.len() > 1 { first.parent() } else { Some(first.as_path()) });
        let put = lies.map(|lies| Lies {
            address: results.address_of_place(lies),
            name: lies.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default(),
        });
        Ok::<_, ApiError>(Done { result: again(&talk, &held), put })
    });
    Ok(ok(done.await??))
}

async fn unput(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    extract::Path(id): extract::Path<String>,
) -> ApiResult<Done> {
    let done = aside(move || {
        let files = bus.files();
        let held = Held::to_change(&talk, &caller, &id, None)?;
        closed(&held, files.as_deref())?;
        held.results.take_back(&held.kept, &held.who()).map_err(|refused| refusal(refused, false))?;
        Ok::<_, ApiError>(Done { result: again(&talk, &held), put: None })
    });
    Ok(ok(done.await??))
}

fn again(talk: &TalkLayer, held: &Held) -> ResultView {
    let kept = held.results.get(&held.kept.id).unwrap_or_else(|| held.kept.clone());
    drawn(talk, &held.results, &held.who(), &kept)
}

/// A press that leaves nothing of the task waiting says «Выполнено» too: whoever took the files has looked at them.
fn looked_over(talk: &TalkLayer, held: &Held) {
    let Some(task) = held.kept.task.as_deref() else { return };
    let results = &held.results;
    let of_task = results.of_task(task);
    // What is no file of a folder of their own is looked over by itself.
    if of_task.iter().all(|kept| results.is_of_own_folder(kept) && !results.waits(kept)) {
        let who = held.who();
        talk.check_task(task, true, &who, &crate::course::person(&who));
    }
}
