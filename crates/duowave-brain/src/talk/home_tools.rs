//! The home's projects, chats and works for agents on the home line (docs/plans/agent-first.md, §7, the groups
//! «Projects and talk» by `agent.threads` and «Works» by `agent.works`). The face has its own ways to these (the talk
//! rules, «Сейчас», `find`), so these tools are the line's only.
//!
//! An agent works for the home, not for one person: it reads and makes what the household sees (the home's shared
//! chat and the projects made at a station), never a person's own chats.
//!
//! - `projects_list` (read), `thread_read` (read), `project_create` (change);
//! - `works_list` (read), `work_status` (read), `work_start`, `work_tell`, `work_stop` (change). An agent starts a
//!   work as the home's admin would type it in «Работы»: `agent.works` is the right to; the folder's or the home's
//!   system takes it unless one is named (`who_gets`). It never hands a work to itself.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use crate::core::capabilities::CapabilityName;
use crate::core::identity::permissions::{AGENT_DESK, AGENT_SCREEN, AGENT_THREADS, AGENT_WORKS};
use crate::core::identity::principal::household_principal;
use crate::core::identity::{Principal, Role};
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorState, ConnectorStatus, LineUse, Mark, ToolContext,
    ToolContribution, ToolRun, LINE_ONLY,
};
use crate::dialog::llm::LlmTool;

use super::chat::Chat;
use super::desks;
use super::folder::NamedTask;
use super::threads::{Thread, ThreadKind};
use super::TalkLayer;

/// At most this many lines of a chat in one read.
const LINES_MAX: usize = 50;
/// At most this many works in a list.
const WORKS_MAX: usize = 30;

/// Whom an agent reads and makes as: the household.
fn home() -> Principal {
    household_principal(Role::Member, None)
}

pub struct HomeToolsConnector {
    chat: Weak<Chat>,
    talk: Weak<TalkLayer>,
}

impl HomeToolsConnector {
    pub fn new(chat: &Arc<Chat>, talk: &Arc<TalkLayer>) -> HomeToolsConnector {
        HomeToolsConnector { chat: Arc::downgrade(chat), talk: Arc::downgrade(talk) }
    }
}

fn text<'a>(input: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn thread_line(thread: &Thread) -> Value {
    json!({
        "id": thread.id,
        "title": thread.title,
        "kind": if thread.kind == ThreadKind::Project { "project" } else { "chat" },
        "folder": thread.folder,
    })
}

/// A thread by its id, «main» for the home's shared chat, or a project's title as said.
fn thread_named(chat: &Chat, named: &str) -> anyhow::Result<Thread> {
    let reader = home();
    if named == "main" {
        return chat.main_of(&reader).map_err(|error| anyhow::anyhow!(error.to_string()));
    }
    if let Ok(thread) = chat.thread_for(&reader, Some(named)) {
        return Ok(thread);
    }
    chat.project_said(None, named)
        .filter(|thread| chat.sees(&reader, thread))
        .ok_or_else(|| anyhow::anyhow!("no chat or project «{named}» the home shares"))
}

/// The field of the tools for works that names the agent's own task: its call may need the person's answer, and that is
/// the task they are asked in (docs/plans/home-questions.md).
pub const FROM: &str = "from_task";

type Later = BoxFuture<'static, anyhow::Result<String>>;

type NowAct = fn(&Chat, &TalkLayer, &Map<String, Value>, &ToolContext) -> anyhow::Result<String>;
type WaitAct = fn(Arc<Chat>, Arc<TalkLayer>, Map<String, Value>, ToolContext) -> Later;

/// A tool's work: done at once, or one that waits (a work's executor).
#[derive(Clone, Copy)]
enum Act {
    Now(NowAct),
    Wait(WaitAct),
}

fn run(chat: &Weak<Chat>, talk: &Weak<TalkLayer>, act: Act) -> ToolRun {
    let (chat, talk) = (chat.clone(), talk.clone());
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> Later {
        let (chat, talk) = (chat.clone(), talk.clone());
        Box::pin(async move {
            let stopping = || anyhow::anyhow!("the gateway is stopping");
            let chat = chat.upgrade().ok_or_else(stopping)?;
            let talk = talk.upgrade().ok_or_else(stopping)?;
            match act {
                Act::Now(act) => act(&chat, &talk, &input, &context),
                Act::Wait(act) => act(chat, talk, input, context).await,
            }
        })
    })
}

fn projects_list(
    chat: &Chat,
    _talk: &TalkLayer,
    _input: &Map<String, Value>,
    _context: &ToolContext,
) -> anyhow::Result<String> {
    let threads = chat.threads_of(&home()).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let listed: Vec<Value> = threads.iter().filter(|thread| !thread.archived).map(thread_line).collect();
    Ok(json!({ "threads": listed }).to_string())
}

fn thread_read(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    _context: &ToolContext,
) -> anyhow::Result<String> {
    let thread = thread_named(chat, text(input, "thread").unwrap_or("main"))?;
    let limit = input.get("limit").and_then(Value::as_u64).map_or(20, |limit| limit as usize).clamp(1, LINES_MAX);
    let ids = chat.view_of(&home(), &thread).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let mut lines = chat.lines(&ids, None, limit).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    lines.sort_by_key(|line| (line.at, line.id));
    let said: Vec<String> = lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .map(|line| format!("{}: {}", line.who.as_str(), line.text.trim()))
        .collect();
    Ok(format!("«{}», the last {} lines:\n{}", thread.title, said.len(), said.join("\n")))
}

fn project_create(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    _context: &ToolContext,
) -> anyhow::Result<String> {
    let title = text(input, "title").ok_or_else(|| anyhow::anyhow!("the field title is needed"))?;
    let made = chat.create_project(&home(), title).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(json!({ "made": thread_line(&made) }).to_string())
}

fn works_list(
    _chat: &Chat,
    talk: &TalkLayer,
    input: &Map<String, Value>,
    _context: &ToolContext,
) -> anyhow::Result<String> {
    let going_only = input.get("going").and_then(Value::as_bool).unwrap_or(false);
    let mut works = talk.works().all(None, None);
    works.sort_by_key(|work| std::cmp::Reverse(work.updated_at));
    let listed: Vec<Value> = works
        .iter()
        .filter(|work| !going_only || work.going())
        .take(WORKS_MAX)
        .map(|work| {
            let mut line = json!({
                "id": work.id,
                "title": work.title,
                "state": work.state.as_str(),
                "system": work.system.as_deref().unwrap_or(work.executor.as_str()),
                "result": work.result.as_ref().map(|result| result.line.clone()),
                "asks": work.question.as_ref().map(|question| question.text.clone()),
            });
            words_of_work(talk, work, &mut line);
            line
        })
        .collect();
    Ok(json!({ "works": listed }).to_string())
}

/// The longest `work_status` waits for a work, in seconds: as long as a call of the line waits for a person
/// (home_line.rs, `ON_PERSON`), so the harness of an agent DuoWave runs gives up on neither.
const WAIT_MOST: u64 = 300;
/// How often a waiting call looks at the work.
const LOOK: Duration = Duration::from_millis(250);

/// One work in full; with `wait` told the moment it ends, is held or asks something new (31.12: an agent that needed a
/// work's end slept a minute by its own clock, and the end had come fifteen seconds in).
fn work_status(_chat: Arc<Chat>, talk: Arc<TalkLayer>, input: Map<String, Value>, _context: ToolContext) -> Later {
    Box::pin(async move {
        let work = work_named(&talk, &input)?;
        let wait = Duration::from_secs(input.get("wait").and_then(Value::as_u64).unwrap_or(0).min(WAIT_MOST));
        let asks = |work: &super::works::Work| work.question.as_ref().map(|question| question.id.clone());
        let (id, asked, until) = (work.id.clone(), asks(&work), tokio::time::Instant::now() + wait);
        let goes_on = |work: &super::works::Work| {
            let new = asks(work).is_some_and(|question| Some(&question) != asked.as_ref());
            (work.going() || work.state.queued()) && !new
        };
        let mut now = work;
        while goes_on(&now) && tokio::time::Instant::now() < until {
            tokio::time::sleep(LOOK).await;
            now = talk.works().get(&id).ok_or_else(|| anyhow::anyhow!("no work {id}"))?;
        }
        Ok(told_whole(&talk, &now))
    })
}

fn told_whole(talk: &TalkLayer, work: &super::works::Work) -> String {
    let notes: Vec<String> = work.notes.iter().rev().take(5).rev().map(|note| note.text.clone()).collect();
    let mut told = json!({
        "id": work.id,
        "title": work.title,
        "state": work.state.as_str(),
        "system": work.system.as_deref().unwrap_or(work.executor.as_str()),
        "brief": work.brief,
        "last_steps": notes,
        "result": work.result.as_ref().map(|result| json!({ "line": result.line, "summary": result.summary })),
        "asks": work.question.as_ref().map(|question| question.text.clone()),
    });
    words_of_work(talk, work, &mut told);
    told.to_string()
}

/// Whether a work takes words now, as `work_tell` would find, and why it does not: an agent that sees it promises
/// nothing it cannot do, and tells the person the true reason (29.12: it learned of a session nobody hears only from
/// the refusal, after it had offered to pass the words on).
fn words_of_work(talk: &TalkLayer, work: &super::works::Work, line: &mut Value) {
    let takes = talk.takes_words(work);
    line["takes_words"] = takes.into();
    if let Some(why) = talk.why_unheard(work) {
        line["why_no_words"] = why.into();
    }
}

/// Where an agent's work actions come from: typed on the computer, by the agent, with the right its grant gives.
fn agent_origin(context: &ToolContext) -> super::Origin {
    let mut origin = super::Origin::computer(super::Activator::Text).by(Some(context.principal.name.clone()));
    origin.role = Some(Role::Admin);
    origin.call = context.told.call().map(str::to_string);
    origin
}

fn said_or(refusal: super::work_tools::Refusal, talk: &TalkLayer) -> anyhow::Error {
    anyhow::anyhow!(refusal.for_person(super::pack::of(talk.lang(crate::core::origin::COMPUTER))))
}

fn work_start(
    chat: &Chat,
    talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let task = text(input, "task").ok_or_else(|| anyhow::anyhow!("the field task is needed"))?;
    // A project of the home (docs/plans/projects-board.md, §11): the work goes on its board and in its talk, and gets
    // the project's work folder when none is named.
    let mut origin = agent_origin(context);
    let mut folder = text(input, "folder").map(str::to_string);
    if let Some(named) = text(input, "thread") {
        let thread = thread_named(chat, named)?;
        if thread.kind != ThreadKind::Project {
            anyhow::bail!("«{named}» is a chat, not a project");
        }
        origin.thread = Some(thread.id.clone());
        if folder.is_none() {
            folder = talk.project_work_folder(&origin);
        }
    }
    let system = text(input, "system");
    // Its own system is not another's hands: a work it gives itself would only loop.
    let own = crate::talk::pinned::agent_id(&context.principal.id);
    if system.is_some_and(|system| system == own || talk.agent_id_named(system).is_some_and(|named| named == own)) {
        anyhow::bail!("a work for yourself is your own task: do it");
    }
    let before = crate::utils::time::now_ms();
    let said = talk
        .start_folder_by(
            origin,
            NamedTask { words: task, title: text(input, "title") },
            folder.as_deref(),
            system,
            Some(&own),
        )
        .map_err(|refusal| said_or(refusal, talk))?;
    let started = talk
        .works()
        .all(None, None)
        .into_iter()
        .filter(|work| work.started_at >= before && work.brief.contains(task))
        .max_by_key(|work| work.started_at);
    Ok(json!({ "said": said, "work": started.map(|work| work.id) }).to_string())
}

/// `wait_for_computer` (docs/plans/agent-first.md, §6): a part that needs a computer waits for the home's first agent
/// that has one.
fn wait_for_computer(
    _chat: &Chat,
    talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let task = text(input, "task").ok_or_else(|| anyhow::anyhow!("the field task is needed"))?;
    let executor = talk.systems().ok_or_else(|| anyhow::anyhow!("no agents here"))?;
    let work =
        executor.wait_for_computer(agent_origin(context), task, text(input, "work")).map_err(anyhow::Error::msg)?;
    let agent = work.system.clone().unwrap_or_default();
    let waits = work.state == super::works::WorkState::Queued;
    Ok(json!({ "work": work.id, "agent": agent, "state": if waits { "waits for the computer" } else { "started" } })
        .to_string())
}

/// A work the agent names by its id.
fn work_named(talk: &TalkLayer, input: &Map<String, Value>) -> anyhow::Result<super::works::Work> {
    let id = text(input, "work").ok_or_else(|| anyhow::anyhow!("the field work is needed"))?;
    talk.works().get(id).ok_or_else(|| anyhow::anyhow!("no work {id}; works_list names them"))
}

fn work_tell(chat: Arc<Chat>, talk: Arc<TalkLayer>, input: Map<String, Value>, context: ToolContext) -> Later {
    let _ = chat;
    Box::pin(async move {
        let work = work_named(&talk, &input)?;
        let said = text(&input, "text").ok_or_else(|| anyhow::anyhow!("the field text is needed"))?.to_string();
        let done = talk.add(agent_origin(&context), &said, Some(&work.id), false).await;
        done.map_err(|refusal| said_or(refusal, &talk))
    })
}

fn work_stop(chat: Arc<Chat>, talk: Arc<TalkLayer>, input: Map<String, Value>, context: ToolContext) -> Later {
    let _ = chat;
    Box::pin(async move {
        let work = work_named(&talk, &input)?;
        // The one task it does now, read of in the chat as another's: stopped, its own answer was lost (26.12: «работа 37
        // ждёт Агента», and the agent that did it called it off).
        let own = crate::talk::pinned::agent_id(&context.principal.id);
        let its = |work: &super::works::Work| work.going() && work.system.as_deref() == Some(own.as_str());
        if its(&work) && talk.works().all(None, None).iter().filter(|work| its(work)).count() == 1 {
            anyhow::bail!("work {} is the task you are doing now, nobody else does it: finish it", work.id);
        }
        let done = talk.act(&agent_origin(&context), "stop", Some(&work.id)).await;
        done.map_err(|refusal| said_or(refusal, &talk))
    })
}

/// A desk an agent may touch, by the name `desks_list` gives: a project's the home sees (`project:<thread>`), or a
/// person's own on the hub or a Turbo (`gateway:<person>`, `helper:<person>`). Its row, and its key as the panel names
/// it.
fn desk_named(chat: &Chat, named: &str) -> anyhow::Result<(String, String)> {
    let named = named.trim();
    if let Some(thread) = named.strip_prefix(desks::PROJECT) {
        let thread = thread_named(chat, thread)?;
        if thread.kind != ThreadKind::Project {
            anyhow::bail!("«{named}» is a chat, not a project");
        }
        return Ok((desks::project_row(&thread.id), format!("{}{}", desks::PROJECT, thread.id)));
    }
    let Some((role, person)) =
        named.split_once(':').filter(|(role, person)| matches!(*role, "gateway" | "helper") && !person.is_empty())
    else {
        anyhow::bail!("no desk «{named}»; desks_list names them");
    };
    let row = format!("{role}:{person}");
    if desks::kept(chat.db(), &row)?.is_none() {
        anyhow::bail!("no desk «{named}»; desks_list names them");
    }
    Ok((row, role.to_string()))
}

/// A widget's key as the panel names it: `core.<name>` or an app's `package.<app>.<…>`.
fn widget_of(input: &Map<String, Value>) -> anyhow::Result<String> {
    let widget = text(input, "widget").ok_or_else(|| anyhow::anyhow!("the field widget is needed"))?;
    let plain = widget.chars().all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter));
    let known = widget.starts_with("core.") || widget.starts_with("package.");
    if !plain || !known || widget.len() > 120 {
        anyhow::bail!("«{widget}» is no widget: a widget is core.<name> or package.<app>.<…>, as desks_list shows");
    }
    Ok(widget.to_string())
}

/// What a layout shows: added, placed or in the grid's cells, not taken away, with its place and its cell. The panel's
/// own starting widgets stand too until hidden.
fn widgets_on(layout: &Value) -> Vec<Value> {
    let list = |field: &str| -> Vec<String> {
        layout
            .get(field)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let hidden = list("hidden");
    let places = layout.get("places").and_then(Value::as_object).cloned().unwrap_or_default();
    let cells = layout.get("cells").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut keys = list("added");
    for key in places.keys().cloned().chain(desks::reading_order(layout)) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    // Its cells on the grid (docs/plans/desk-widgets.md); one not laid on the grid yet gets them when the desk opens.
    keys.into_iter()
        .filter(|key| !hidden.contains(key))
        .map(|key| {
            let mut widget = json!({ "widget": key });
            if let Some(cell) = cells.get(&key) {
                widget["cell"] = cell.clone();
            }
            widget
        })
        .collect()
}

/// A widget's cells from the input (docs/plans/desk-widgets.md): its column and row from the desk's top left, the ones
/// it stands in when the input has none, and its size, the one it has, else wide. None for a widget with no cells yet
/// and no column and row in the input. The panel turns a size the widget does not take into the nearest it takes and
/// moves a widget off cells taken by another.
fn cell_of(input: &Map<String, Value>, old: Option<&Value>) -> Option<Value> {
    let whole = |value: Option<&Value>| {
        value
            .and_then(Value::as_f64)
            .filter(|number| number.is_finite() && (0.0..=400.0).contains(number))
            .map(f64::round)
    };
    let old_number = |field: &str| whole(old.and_then(|cell| cell.get(field)));
    let col = whole(input.get("col")).or_else(|| old_number("col"))?;
    let row = whole(input.get("row")).or_else(|| old_number("row"))?;
    let known = |value: Option<&Value>| -> Option<&'static str> {
        let word = value?.as_str()?;
        desks::SIZES.into_iter().find(|size| *size == word)
    };
    let size = known(input.get("size")).or_else(|| known(old.and_then(|cell| cell.get("size")))).unwrap_or("wide");
    Some(json!({ "col": col as u64, "row": row as u64, "size": size }))
}

/// The cells a widget stands in on a layout, if it has them.
fn cell_in(layout: &Value, widget: &str) -> Option<Value> {
    layout.get("cells").and_then(|cells| cells.get(widget)).cloned()
}

/// A desk written by an agent: the open panels read it again, and each change is a `desk.change` with who (rule 4).
fn written(
    chat: &Chat,
    desk: &str,
    old: Option<&Value>,
    new: &Value,
    at: &str,
    context: &ToolContext,
    moved: &[String],
) {
    use crate::course::{self, kinds, Event};
    chat.desk_written(desk, at);
    let why = if moved.is_empty() { None } else { Some(desks::Why::Move) };
    for change in desks::changes(old, Some(new), why, moved) {
        let who = course::agent(&context.principal.id);
        let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, who, change.how)
            .data(change.data(desk));
        chat.db().course().write(event);
    }
}

fn desks_list(
    chat: &Chat,
    _talk: &TalkLayer,
    _input: &Map<String, Value>,
    _context: &ToolContext,
) -> anyhow::Result<String> {
    let projects = chat.threads_of(&home()).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let mut listed = Vec::new();
    for (row, layout) in desks::rows(chat.db())? {
        let widgets = widgets_on(&layout);
        if let Some(thread) = row.strip_prefix(desks::PROJECT) {
            // Only the projects the home sees.
            let Some(project) = projects.iter().find(|project| project.id == thread) else { continue };
            listed.push(json!({ "desk": row, "project": project.title, "widgets": widgets }));
        } else if row.starts_with("gateway:") || row.starts_with("helper:") {
            listed.push(json!({ "desk": row, "widgets": widgets }));
        }
    }
    Ok(json!({ "desks": listed, "note": "A desk also shows the panel's own starting widgets until one is removed." })
        .to_string())
}

fn widget_place(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let (row, desk) = desk_named(chat, text(input, "desk").unwrap_or_default())?;
    let widget = widget_of(input)?;
    let placed = input.contains_key("col") && input.contains_key("row");
    let (old, new, at) = desks::rewrite(chat.db(), &row, |layout| {
        let mut layout = super::pinned::with_key(layout, &widget);
        if let Some(cell) = cell_of(input, cell_in(&layout, &widget).as_ref()).filter(|_| placed) {
            layout["cells"][&widget] = cell;
        }
        layout
    })?;
    written(chat, &desk, old.as_ref(), &new, &at, context, &[]);
    Ok(format!("placed {widget} on {row}"))
}

fn widget_move(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let (row, desk) = desk_named(chat, text(input, "desk").unwrap_or_default())?;
    let widget = widget_of(input)?;
    let kept = desks::kept(chat.db(), &row)?.map(|(layout, _)| layout);
    if cell_of(input, kept.as_ref().and_then(|layout| cell_in(layout, &widget)).as_ref()).is_none() {
        anyhow::bail!("the fields col and row are needed: the widget has no cells on this desk yet");
    }
    let (old, new, at) = desks::rewrite(chat.db(), &row, |layout| {
        let mut layout = super::pinned::with_key(layout, &widget);
        if let Some(cell) = cell_of(input, cell_in(&layout, &widget).as_ref()) {
            layout["cells"][&widget] = cell;
        }
        layout
    })?;
    written(chat, &desk, old.as_ref(), &new, &at, context, std::slice::from_ref(&widget));
    Ok(format!("moved {widget} on {row}"))
}

fn widget_remove(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let (row, desk) = desk_named(chat, text(input, "desk").unwrap_or_default())?;
    let widget = widget_of(input)?;
    let (old, new, at) = desks::rewrite(chat.db(), &row, |layout| {
        let mut layout = super::pinned::without_key(super::pinned::with_key(layout, &widget), &widget);
        // A starting widget is hidden, not forgotten: the panel would show it again.
        if widget.starts_with("core.") {
            if let Some(hidden) = layout.get_mut("hidden").and_then(Value::as_array_mut) {
                hidden.push(json!(widget));
            }
        }
        layout
    })?;
    written(chat, &desk, old.as_ref(), &new, &at, context, &[]);
    Ok(format!("removed {widget} from {row}"))
}

fn desk_show(
    chat: &Chat,
    _talk: &TalkLayer,
    input: &Map<String, Value>,
    context: &ToolContext,
) -> anyhow::Result<String> {
    let (row, desk) = desk_named(chat, text(input, "desk").unwrap_or_default())?;
    let place = match desk.strip_prefix(desks::PROJECT) {
        Some(thread) => format!("desk:{thread}"),
        None => "desk".to_string(),
    };
    let device = context
        .origin
        .as_ref()
        .map_or_else(|| crate::core::origin::COMPUTER.to_string(), |origin| origin.device.clone());
    Ok(if chat.show_place(&device, &place) {
        format!("showing {row}")
    } else {
        "not shown: no panel or window is open".to_string()
    })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> LlmTool {
    LlmTool {
        name: name.into(),
        description: description.into(),
        parameters: json!({ "type": "object", "properties": properties, "required": required,
            "additionalProperties": false }),
    }
}

impl Connector for HomeToolsConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "home-tools".into(),
            // Not listed: nothing to set up; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::projects_and_works),
            description: crate::tr!(services::home_s_chats),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Chat]),
            setup: None,
        }
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async { ConnectorStatus::new(ConnectorState::Ready, None) })
    }

    fn listed(&self) -> bool {
        false
    }

    fn tools(&self) -> Vec<ToolContribution> {
        if self.chat.upgrade().is_none() || self.talk.upgrade().is_none() {
            return Vec::new();
        }
        let given = |tool: LlmTool, act: Act, grant: &'static str, mark: Mark| ToolContribution {
            tool,
            app: None,
            permission: LINE_ONLY.to_string(),
            run: run(&self.chat, &self.talk, act),
            read_only: mark == Mark::Read,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
            line: Some(LineUse { grant, mark }),
        };
        let thread = json!({ "type": "string", "description": "A chat's or project's id, a project's title, or \
            «main» for the home's shared chat (the default)." });
        let work = json!({ "type": "string", "description": "The work's id, from works_list." });
        let from = json!({ "type": "string", "description": "Your own task's id in DuoWave (dw-…), as its note says: the \
            home may have a question about this call, and the person answers it there." });
        let desk = json!({ "type": "string", "description": "The desk, as desks_list names it: project:<id> or \
            gateway:<person>." });
        let widget = json!({ "type": "string", "description": "The widget's key, as desks_list shows it." });
        let col = json!({ "type": "integer", "description": "The column from the desk's left, 0 first. A widget takes 2 \
            columns (small, tall) or 4 (wide, large)." });
        let row = json!({ "type": "integer", "description": "The row from the desk's top, 0 first. A widget takes 2 rows \
            (small, wide) or 4 (tall, large)." });
        let size = json!({ "type": "string", "enum": desks::SIZES, "description": "small 2×2 cells, wide 4×2, tall 2×4, \
            large 4×4. A widget takes only its own sizes: another is turned into the nearest it takes." });
        vec![
            given(
                tool(
                    "projects_list",
                    "The home's shared chat and its projects, each with its id and folder.",
                    json!({}),
                    &[],
                ),
                Act::Now(projects_list),
                AGENT_THREADS,
                Mark::Read,
            ),
            given(
                tool(
                    "thread_read",
                    "The last lines of the home's shared chat or of a project, oldest first.",
                    json!({ "thread": thread, "limit": { "type": "integer", "description": "1 to 50; 20 by default." } }),
                    &[],
                ),
                Act::Now(thread_read),
                AGENT_THREADS,
                Mark::Read,
            ),
            given(
                tool(
                    "project_create",
                    "Start a project of the home: its chat and its folder.",
                    json!({ "title": { "type": "string", "description": "A short title." } }),
                    &["title"],
                ),
                Act::Now(project_create),
                AGENT_THREADS,
                Mark::Change,
            ),
            given(
                tool(
                    "works_list",
                    "The home's works, the latest first: each with its id, title, state, system, result and question. \
                     `takes_words`: whether work_tell reaches it; false — `why_no_words` says why.",
                    json!({ "going": { "type": "boolean", "description": "Only the ones going now." } }),
                    &[],
                ),
                Act::Now(works_list),
                AGENT_WORKS,
                Mark::Read,
            ),
            given(
                tool(
                    "work_status",
                    "One work in full: its brief, last steps, result, question and whether work_tell reaches it. With \
                     `wait` the answer comes the moment it ends or asks something: never sleep or ask again and again.",
                    json!({ "work": { "type": "string", "description": "The work's id, from works_list." },
                        "wait": { "type": "integer", "minimum": 0, "maximum": WAIT_MOST, "description": "Seconds to \
                            wait for that at most, under your own limit for one call; none: as it is now." } }),
                    &["work"],
                ),
                Act::Wait(work_status),
                AGENT_WORKS,
                Mark::Read,
            ),
            given(
                tool(
                    "work_start",
                    "Start a work: a task for an agent of the home, in a work folder or with none. The folder's or the \
                     home's agent takes it unless one is named. The answer has the work's id once it is started. The \
                     home may need the person's answer first: it asks them itself, and `state` says what became of it. \
                     With no `work` in the answer nothing is begun: never say it is. It goes on by itself and DuoWave \
                     tells the person its end, so finish your turn; only when your own task needs what it makes, wait \
                     for it with work_status.",
                    json!({ "task": { "type": "string", "description": "The whole task, as a person would give it." },
                        "title": { "type": "string", "description": "Its short name for the person, in their language: \
                            what is made, not an order, as «Страница контактов»." },
                        "folder": { "type": "string", "description": "A work folder's name or id: one of the projects home_brief \
                            names as where a work can begin; none: no folder." },
                        "system": { "type": "string", "description": "The agent to take it, by its name; none: the \
                            folder's or the home's." },
                        "thread": { "type": "string", "description": "A project, by its name or id from \
                            projects_list: the work belongs to it and gets its work folder; none: no project." },
                        "from_task": from }),
                    &["task"],
                ),
                Act::Now(work_start),
                AGENT_WORKS,
                Mark::Change,
            ),
            given(
                tool(
                    "wait_for_computer",
                    "Leave a part of your task that needs a computer (a terminal, files, packages, building or running \
                     code) to the home's first agent with one: it starts when that agent is back. Call it only when \
                     your task's note says the first agent is away.",
                    json!({ "task": { "type": "string", "description": "The part to do, whole, as a person would give \
                            it: what, where, and what is done already." },
                        "work": { "type": "string", "description": "Your task's id in DuoWave (dw-…), as its note \
                            says." } }),
                    &["task"],
                ),
                Act::Now(wait_for_computer),
                AGENT_WORKS,
                Mark::Change,
            ),
            given(
                tool(
                    "work_tell",
                    "Add to a work going on: its agent takes it in between its steps. To a finished work: a new version.",
                    json!({ "work": work, "text": { "type": "string", "description": "What to add." },
                        "from_task": from }),
                    &["work", "text"],
                ),
                Act::Wait(work_tell),
                AGENT_WORKS,
                Mark::Change,
            ),
            given(
                tool("work_stop", "Stop a work going on.", json!({ "work": work, "from_task": from }), &["work"]),
                Act::Wait(work_stop),
                AGENT_WORKS,
                Mark::Change,
            ),
            given(
                tool(
                    "desks_list",
                    "The home's desks: each project's and each person's on the hub or a Turbo, with the widgets they \
                     show and their cells on the desk's grid.",
                    json!({}),
                    &[],
                ),
                Act::Now(desks_list),
                AGENT_DESK,
                Mark::Read,
            ),
            given(
                tool(
                    "widget_place",
                    "Put a widget on a desk: an app's (package.<app>.card.<card>, package.<app>.window) or the panel's \
                     own (core.<name>). With col and row it stands in those cells; without, the desk finds it free \
                     cells. A widget on cells another took moves to the nearest free ones.",
                    json!({ "desk": desk, "widget": widget, "col": col, "row": row, "size": size }),
                    &["desk", "widget"],
                ),
                Act::Now(widget_place),
                AGENT_SCREEN,
                Mark::Change,
            ),
            given(
                tool(
                    "widget_move",
                    "Move a widget to other cells of a desk, or change its size. A field left out stays as it is.",
                    json!({ "desk": desk, "widget": widget, "col": col, "row": row, "size": size }),
                    &["desk", "widget"],
                ),
                Act::Now(widget_move),
                AGENT_SCREEN,
                Mark::Change,
            ),
            given(
                tool(
                    "widget_remove",
                    "Take a widget off a desk. It can be put back with widget_place.",
                    json!({ "desk": desk, "widget": widget }),
                    &["desk", "widget"],
                ),
                Act::Now(widget_remove),
                AGENT_SCREEN,
                Mark::Change,
            ),
            given(
                tool(
                    "desk_show",
                    "Open a desk on the computer's screen.",
                    json!({ "desk": desk }),
                    &["desk"],
                ),
                Act::Now(desk_show),
                AGENT_SCREEN,
                Mark::Change,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::storage::Db;

    fn layer() -> (Arc<Chat>, Arc<TalkLayer>) {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        (Chat::new(db, events, talk.clone(), None), talk)
    }

    fn call(connector: &HomeToolsConnector, name: &str, input: Value) -> anyhow::Result<String> {
        let tools = connector.tools();
        let tool = tools.iter().find(|tool| tool.tool.name == name).expect("the tool");
        let input = input.as_object().cloned().unwrap_or_default();
        let context = ToolContext {
            principal: home(),
            cancel: tokio_util::sync::CancellationToken::new(),
            ear: None,
            origin: None,
            told: Default::default(),
        };
        futures::executor::block_on((tool.run)(input, context))
    }

    #[test]
    fn the_tools_are_the_lines_only_each_by_its_grant_and_mark() {
        let (chat, talk) = layer();
        let connector = HomeToolsConnector::new(&chat, &talk);
        let tools = connector.tools();
        assert_eq!(tools.len(), 14);
        for tool in &tools {
            assert_eq!(tool.permission, LINE_ONLY, "{} is not the face's", tool.tool.name);
        }
        let mark = |name: &str| tools.iter().find(|tool| tool.tool.name == name).and_then(|tool| tool.line).unwrap();
        assert!(mark("project_create").grant == AGENT_THREADS && mark("project_create").mark == Mark::Change);
        assert!(mark("works_list").grant == AGENT_WORKS && mark("works_list").mark == Mark::Read);
        assert!(mark("wait_for_computer").grant == AGENT_WORKS && mark("wait_for_computer").mark == Mark::Change);
    }

    /// An agent learns which works take words before it offers to pass any on, with the true reason (29.12).
    #[tokio::test]
    async fn the_list_says_which_works_take_words_and_why_not() {
        use crate::talk::system::stand_in::StandIn;
        use crate::talk::systems::{SystemExecutor, Systems};
        let (_chat, talk) = layer();
        let systems = Systems::new();
        let system = Arc::new(StandIn::full("claude-code"));
        systems.add(system.clone());
        let _executor = SystemExecutor::new(&talk, &systems, false);
        system.begin_outside("Слышит");
        system.begin_watched("Не слышит");
        let shown = || talk.works().all(None, None);
        for _ in 0..200 {
            if shown().len() == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let told = |title: &str| {
            let work = shown().into_iter().find(|work| work.title == title).expect("the work");
            let mut line = json!({});
            words_of_work(&talk, &work, &mut line);
            line
        };
        assert_eq!(told("Слышит"), json!({ "takes_words": true }));
        let watched = json!({ "takes_words": false, "why_no_words": "Этот сеанс не слышит DuoWave." });
        assert_eq!(told("Не слышит"), watched);
    }

    #[test]
    fn an_agent_makes_a_project_lists_it_and_reads_it() {
        let (chat, talk) = layer();
        let connector = HomeToolsConnector::new(&chat, &talk);
        let made = call(&connector, "project_create", json!({ "title": "Сад" })).unwrap();
        assert!(made.contains("\"kind\":\"project\""), "{made}");
        let listed = call(&connector, "projects_list", json!({})).unwrap();
        assert!(listed.contains("Сад"), "{listed}");
        let read = call(&connector, "thread_read", json!({ "thread": "Сад" })).unwrap();
        assert!(read.starts_with("«Сад»"), "{read}");
        assert!(call(&connector, "thread_read", json!({ "thread": "нет такого" })).is_err());
        assert!(call(&connector, "work_status", json!({ "work": "w-none" })).is_err());
        assert!(call(&connector, "works_list", json!({})).unwrap().contains("\"works\""));
    }

    #[test]
    fn an_agents_work_actions_name_their_work_and_never_hand_a_work_to_itself() {
        let (chat, talk) = layer();
        let connector = HomeToolsConnector::new(&chat, &talk);
        let own = format!("agent-{}", home().id);
        let refused = call(&connector, "work_start", json!({ "task": "купить билеты", "system": own })).unwrap_err();
        assert!(refused.to_string().contains("your own task"), "{refused}");
        // No computer with folders and no agent here: the layer's own phrase, never a work.
        let none = call(&connector, "work_start", json!({ "task": "сравнить три ноутбука" }));
        assert!(none.is_err() || none.as_ref().unwrap().contains("\"work\":null"), "{none:?}");
        assert!(call(&connector, "work_tell", json!({ "work": "w-none", "text": "ещё" }))
            .unwrap_err()
            .to_string()
            .contains("works_list"));
        assert!(call(&connector, "work_stop", json!({ "work": "w-none" })).is_err());
        // Nor stops the one it does itself.
        let work = talk.works().create(crate::talk::works::NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: "system".into(),
            target: None,
            title: "Обрезать ролик".into(),
            brief: "обрежь ролик".into(),
            origin: crate::talk::Origin::computer(crate::talk::Activator::Text),
            again: false,
        });
        talk.works().update(&work.id, |work| work.system = Some(own.clone())).unwrap();
        let refused = call(&connector, "work_stop", json!({ "work": work.id })).unwrap_err().to_string();
        assert!(refused.contains("you are doing now"), "{refused}");
        assert!(talk.works().get(&work.id).unwrap().going());
    }

    /// 31.12: an agent that needed a work's end slept a minute for it, and the end had come fifteen seconds in.
    #[tokio::test]
    async fn a_look_at_a_work_waits_for_its_end_or_its_question_and_no_longer() {
        use crate::talk::works::{Question, WorkState};
        let (chat, talk) = layer();
        let work = talk.works().create(crate::talk::works::NewWork {
            kind: crate::talk::works::SYSTEM,
            face: None,
            executor: "system".into(),
            target: None,
            title: "Обрезать ролик".into(),
            brief: "обрежь ролик".into(),
            origin: crate::talk::Origin::computer(crate::talk::Activator::Text),
            again: false,
        });
        let look = |wait: u64| {
            let input = json!({ "work": work.id, "wait": wait }).as_object().cloned().unwrap();
            let context = ToolContext {
                principal: home(),
                cancel: tokio_util::sync::CancellationToken::new(),
                ear: None,
                origin: None,
                told: Default::default(),
            };
            let told = work_status(chat.clone(), talk.clone(), input, context);
            async { serde_json::from_str::<Value>(&told.await.unwrap()).unwrap() }
        };
        assert_eq!(look(0).await["asks"], Value::Null, "as it is now, at once");
        let began = std::time::Instant::now();
        let later = |change: Box<dyn Fn(&mut crate::talk::works::Work) + Send>| {
            let (talk, id) = (talk.clone(), work.id.clone());
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(60)).await;
                talk.works().update(&id, |work| change(work)).unwrap();
            })
        };
        let asks = later(Box::new(|work| {
            work.question = Some(Question::new("Какой кусок оставить?".into(), 0, crate::talk::asked::Kind::Question));
        }));
        assert_eq!(look(60).await["asks"], json!("Какой кусок оставить?"));
        asks.await.unwrap();
        // The same question still open is no news: the next look waits for the end.
        let ends = later(Box::new(|work| work.state = WorkState::Done));
        assert_eq!(look(60).await["state"], json!("done"));
        ends.await.unwrap();
        assert_eq!(look(60).await["state"], json!("done"), "over: nothing to wait for");
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    }

    #[test]
    fn an_agent_places_moves_and_removes_a_widget_on_a_project_desk_and_each_change_is_written() {
        let (chat, talk) = layer();
        let connector = HomeToolsConnector::new(&chat, &talk);
        let made: Value =
            serde_json::from_str(&call(&connector, "project_create", json!({ "title": "Сад" })).unwrap()).unwrap();
        let desk = format!("project:{}", made["made"]["id"].as_str().unwrap());
        let widget = "package.p-000000000001.card.weather";
        call(&connector, "widget_place", json!({ "desk": desk, "widget": widget })).unwrap();
        // docs/plans/desk-widgets.md: the grid's cells, not the old canvas's points.
        assert!(call(&connector, "widget_move", json!({ "desk": desk, "widget": widget, "size": "large" })).is_err());
        call(&connector, "widget_move", json!({ "desk": desk, "widget": widget, "col": 4, "row": 2 })).unwrap();
        call(&connector, "widget_move", json!({ "desk": desk, "widget": widget, "size": "large" })).unwrap();
        call(&connector, "widget_move", json!({ "desk": desk, "widget": widget, "size": "huge", "row": 3.2 })).unwrap();
        let listed = call(&connector, "desks_list", json!({})).unwrap();
        assert!(listed.contains(widget) && listed.contains("Сад"), "{listed}");
        assert!(listed.contains(r#""cell":{"col":4,"row":3,"size":"large"}"#) && !listed.contains("place"), "{listed}");
        call(&connector, "widget_remove", json!({ "desk": desk, "widget": widget })).unwrap();
        call(&connector, "widget_remove", json!({ "desk": desk, "widget": "core.notes" })).unwrap();
        let (layout, _) = desks::kept(chat.db(), &desk).unwrap().unwrap();
        assert!(!layout.to_string().contains(widget), "{layout}");
        assert_eq!(layout["hidden"], json!(["core.notes"]), "a starting widget is hidden");

        assert!(call(&connector, "widget_place", json!({ "desk": desk, "widget": "rm -rf" })).is_err());
        assert!(call(&connector, "widget_place", json!({ "desk": "gateway:u-nobody", "widget": widget })).is_err());
        assert!(call(&connector, "widget_place", json!({ "desk": "project:main", "widget": widget })).is_err());

        crate::course::flush(chat.db());
        let filter = crate::course::Filter { kinds: vec!["desk.change".into()], ..Default::default() };
        let logged = crate::course::read(chat.db(), &filter).unwrap();
        let whats: Vec<String> = logged
            .iter()
            .filter_map(|stored| stored.event.data.as_ref())
            .map(|data| data["what"].to_string())
            .collect();
        assert!(whats.iter().any(|what| what == "\"add\"") && whats.iter().any(|what| what == "\"move\""), "{whats:?}");
        assert!(whats.iter().any(|what| what == "\"resized\""), "{whats:?}");
        assert!(logged.iter().all(|stored| stored.event.who == format!("agent-{}", home().id)));
    }
}
