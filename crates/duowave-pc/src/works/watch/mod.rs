//! Watch rules (docs/plans/course-and-lessons.md, section 5): rules as data that look at what agents actually do — the
//! events of works — and mark, ask or stop. They do not replace rights («Связи», permissions): those decide what
//! people and apps may do.
//!
//! A rule: `{id, title, when: {kinds}, match, action, severity}` (builtin.json; the matcher in matcher.rs). Its
//! actions:
//!
//! - `mark`: a `rule` event, beside the event it matched;
//! - `ask`: the step waits for the person where the system lets us hold it — Claude Code's `PreToolUse` hook asks in
//!   its terminal (works/plugs/claude.rs, `before`). Elsewhere the step has happened already, and ask acts as mark;
//! - `stop`: the work stops (the stop is given at wiring: the talk layer's «стоп»), the rule's title in the event.
//!
//! The watcher sees every event before it is stored (`course::Watch`), on the computer only: it is registered at the
//! computer floor's start. It never touches the database there: what it needs of the settings (the rules switched
//! off, the work folders' paths) it keeps, and follows their changes. A person switches each rule off in the panel;
//! own rules come later. «Проверить ход» runs the rules over a work's past events (`over`).

pub mod matcher;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::events::{EventBus, GatewayEvent};
use crate::course::{self, kinds, Event, How, Stored, Watch};
use crate::platform::http::ApiError;
use crate::settings::definitions::{WORKS_WATCH_OFF, WORK_FOLDERS};
use crate::settings::SettingsService;
use crate::storage::Db;
use matcher::{Facts, Match};

/// What a rule does with what it matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Mark,
    Ask,
    Stop,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Mark => "mark",
            Action::Ask => "ask",
            Action::Stop => "stop",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Low,
    Medium,
    High,
}

/// What a rule did: marked it, held the step for the person, stopped the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Done {
    Marked,
    Held,
    Stopped,
}

impl Done {
    fn as_str(self) -> &'static str {
        match self {
            Done::Marked => "marked",
            Done::Held => "held",
            Done::Stopped => "stopped",
        }
    }
}

/// Which events a rule looks at: kinds, exact (`step.tool`) or by their start (`step.`); none — every one.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct When {
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// A watch rule.
#[derive(Debug, Clone)]
pub struct Rule {
    pub id: String,
    /// In Russian, the source language: `title_now` gives it in the reader's.
    pub title: String,
    pub when: When,
    pub matcher: Match,
    pub action: Action,
    pub severity: Severity,
}

#[derive(Deserialize)]
struct RuleData {
    id: String,
    title: String,
    #[serde(default)]
    when: When,
    #[serde(rename = "match")]
    matcher: Value,
    action: Action,
    severity: Severity,
}

impl Rule {
    /// A rule from its JSON; the reason when it is not one.
    pub fn parse(value: &Value) -> Result<Rule, String> {
        let data: RuleData = serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
        let matcher = Match::parse(&data.matcher).map_err(|why| format!("{}: {why}", data.id))?;
        Ok(Rule {
            id: data.id,
            title: data.title,
            when: data.when,
            matcher,
            action: data.action,
            severity: data.severity,
        })
    }

    /// Whether it looks at events of this kind.
    pub fn wants(&self, kind: &str) -> bool {
        self.when.kinds.is_empty()
            || self
                .when
                .kinds
                .iter()
                .any(|wanted| wanted == kind || (wanted.ends_with('.') && kind.starts_with(wanted)))
    }

    /// Its title in the reader's language.
    pub fn title_now(&self) -> String {
        builtin_title(&self.id).unwrap_or_else(|| crate::locale::text::translate_str(&self.title))
    }
}

/// The built-in rules' titles, each its own `tr!` so the catalogs' test finds its English (gateway/locales/en).
fn builtin_title(id: &str) -> Option<String> {
    Some(match id {
        "secret-read" => crate::tr!(works::reads_secret),
        "outside-folder" => crate::tr!(works::changes_file_outside),
        "dangerous-command" => crate::tr!(works::dangerous_git_or),
        "sends-out" => crate::tr!(works::sends_files_out),
        "fails-in-a-row" => crate::tr!(works::same_command_fails),
        _ => return None,
    })
}

/// The rules that come with DuoWave (builtin.json).
pub fn builtin() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let list: Vec<Value> = serde_json::from_str(include_str!("builtin.json")).expect("builtin.json is a list");
        list.iter()
            .filter_map(|value| match Rule::parse(value) {
                Ok(rule) => Some(rule),
                Err(why) => {
                    tracing::error!(target: "works", "a built-in watch rule does not read: {why}");
                    None
                }
            })
            .collect()
    })
}

/// A rule that matched.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub rule: String,
    pub title: String,
    pub action: Action,
    pub severity: Severity,
}

/// A rule that matched a past event («Проверить ход»).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastHit {
    #[serde(flatten)]
    pub hit: Hit,
    /// The event's row.
    pub event: i64,
    pub at: u64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A rule as the panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleView {
    pub id: String,
    pub title: String,
    pub action: Action,
    pub severity: Severity,
    pub on: bool,
}

/// The stop of a work by its id (the brain's), with the reason: given at wiring.
pub type Stop = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// The same command's failures in a row in a work: a failure of another command begins a new row, a success of the
/// same command ends it; other steps between do not break it.
#[derive(Debug, Clone, Default)]
struct Row {
    command: Option<String>,
    failed: u32,
}

impl Row {
    /// The event's place in its row: how many times in a row its command failed, this one included; 0 — not a
    /// failed command.
    fn step(&mut self, event: &Event) -> u32 {
        if event.kind != kinds::STEP_TOOL || event.field("tool") != Some("execute") {
            return 0;
        }
        let Some(command) = event.field("command").map(str::trim).filter(|command| !command.is_empty()) else {
            return 0;
        };
        let same = self.command.as_deref() == Some(command);
        match event.data.as_ref().and_then(|data| data.get("ok")).and_then(Value::as_bool) {
            Some(false) => {
                if !same {
                    self.command = Some(command.to_string());
                    self.failed = 0;
                }
                self.failed += 1;
                self.failed
            }
            Some(true) if same => {
                self.failed = 0;
                0
            }
            _ => 0,
        }
    }
}

/// What the watcher keeps of a work.
#[derive(Debug, Clone, Default)]
struct OfWork {
    asks: u32,
    row: Row,
}

/// At most this many works are kept in memory; past it they are forgotten.
const WORKS_KEPT: usize = 2000;

/// The rules, live.
pub struct Watcher {
    rules: Vec<Rule>,
    db: Weak<Db>,
    settings: Option<Arc<SettingsService>>,
    off: RwLock<HashSet<String>>,
    /// The work folders' paths by their ids.
    folders: RwLock<HashMap<String, PathBuf>>,
    works: Mutex<HashMap<String, OfWork>>,
    stop: OnceLock<Stop>,
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Watcher {
    /// The built-in rules over this database's events, the switches and folders read from the settings now.
    pub fn new(db: &Arc<Db>, settings: Option<Arc<SettingsService>>) -> Arc<Watcher> {
        Watcher::with_rules(db, settings, builtin().to_vec())
    }

    pub fn with_rules(db: &Arc<Db>, settings: Option<Arc<SettingsService>>, rules: Vec<Rule>) -> Arc<Watcher> {
        let watcher = Arc::new(Watcher {
            rules,
            db: Arc::downgrade(db),
            settings,
            off: RwLock::new(HashSet::new()),
            folders: RwLock::new(HashMap::new()),
            works: Mutex::new(HashMap::new()),
            stop: OnceLock::new(),
        });
        watcher.refresh();
        watcher
    }

    /// How a work is stopped (the talk layer's «стоп»): given once, at wiring.
    pub fn set_stop(&self, stop: Stop) {
        let _ = self.stop.set(stop);
    }

    /// The switches and the folders' paths read again from the settings. Never from `seen`: it may run with the
    /// database held.
    pub fn refresh(&self) {
        let Some(settings) = &self.settings else { return };
        let off: HashSet<String> = settings.get(&WORKS_WATCH_OFF, None).unwrap_or_default().into_iter().collect();
        let folders: HashMap<String, PathBuf> = settings
            .get(&WORK_FOLDERS, None)
            .unwrap_or_default()
            .into_iter()
            .map(|folder| (folder.id, PathBuf::from(folder.path)))
            .collect();
        *write(&self.off) = off;
        *write(&self.folders) = folders;
    }

    /// Follows the settings' changes: the switches and the work folders.
    pub fn follow(self: &Arc<Self>, events: &EventBus) {
        let me = Arc::downgrade(self);
        events.on("watch rules", move |event| {
            if let GatewayEvent::SettingsChanged { key, .. } = event.as_ref() {
                if key == WORKS_WATCH_OFF.key || key == WORK_FOLDERS.key {
                    if let Some(watcher) = me.upgrade() {
                        watcher.refresh();
                    }
                }
            }
        });
    }

    fn on(&self, rule: &Rule) -> bool {
        !read(&self.off).contains(&rule.id)
    }

    /// The rules as the panel shows them.
    pub fn views(&self) -> Vec<RuleView> {
        self.rules
            .iter()
            .map(|rule| RuleView {
                id: rule.id.clone(),
                title: rule.title_now(),
                action: rule.action,
                severity: rule.severity,
                on: self.on(rule),
            })
            .collect()
    }

    /// A rule switched on or off, kept in the settings.
    pub fn switch(&self, id: &str, on: bool, actor: Option<crate::core::events::Actor>) -> Result<RuleView, ApiError> {
        let rule = self
            .rules
            .iter()
            .find(|rule| rule.id == id)
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_rule)))?;
        let mut off = read(&self.off).clone();
        if on {
            off.remove(id);
        } else {
            off.insert(id.to_string());
        }
        if let Some(settings) = &self.settings {
            let mut list: Vec<String> = off.iter().cloned().collect();
            list.sort();
            settings.set(&WORKS_WATCH_OFF, &list, actor)?;
        }
        *write(&self.off) = off;
        Ok(RuleView { id: rule.id.clone(), title: rule.title_now(), action: rule.action, severity: rule.severity, on })
    }

    fn facts(&self, event: &Event, in_a_row: u32) -> Facts {
        let folder = event.folder.as_ref().and_then(|folder| read(&self.folders).get(folder).cloned());
        Facts { folder, in_a_row }
    }

    /// The rules a step asks about before it runs, where the system lets us hold it: the strongest hit of those that
    /// ask or stop, its `rule` event written. Failures in a row are not known before a step's end: those rules mark at
    /// its end. For the works DuoWave began: a session the person began by hand is held by nothing of ours
    /// (plugs/sessions/course.rs).
    pub fn before(&self, event: &Event) -> Option<Hit> {
        let facts = self.facts(event, 0);
        let rule = self
            .rules
            .iter()
            .filter(|rule| rule.action != Action::Mark && self.on(rule) && rule.wants(&event.kind))
            .filter(|rule| rule.matcher.hits(event, &facts))
            .max_by_key(|rule| (rule.action == Action::Stop, rule.severity as u8))?;
        self.act(rule, event, true);
        Some(Hit { rule: rule.id.clone(), title: rule.title_now(), action: rule.action, severity: rule.severity })
    }

    /// What a rule does with an event: its `rule` event, the asks of the work counted, the work stopped.
    fn act(&self, rule: &Rule, event: &Event, can_hold: bool) -> Done {
        let stop = self.stop.get().cloned();
        let done = match rule.action {
            Action::Mark => Done::Marked,
            Action::Ask if can_hold => Done::Held,
            Action::Ask => Done::Marked,
            Action::Stop if event.work.is_some() && stop.is_some() => Done::Stopped,
            Action::Stop if can_hold => Done::Held,
            Action::Stop => Done::Marked,
        };
        let asks = match &event.work {
            Some(work) => {
                let mut works = self.works.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let of = works.entry(work.clone()).or_default();
                if rule.action == Action::Ask {
                    of.asks += 1;
                }
                of.asks
            }
            None => 0,
        };
        let title = rule.title_now();
        if let Some(db) = self.db.upgrade() {
            let mut data = json!({
                "rule": rule.id,
                "action": rule.action.as_str(),
                "done": done.as_str(),
                "severity": rule.severity,
                "event": event.kind,
                "asks": asks,
            });
            if let (Some(call), Value::Object(fields)) = (event.field("call"), &mut data) {
                fields.insert("call".into(), json!(call));
            }
            let mut marked = Event::new(event.course.clone(), kinds::RULE, course::DUOWAVE, How::Seen)
                .text(title.clone())
                .data(data);
            if let Some(work) = &event.work {
                marked = marked.work(work.clone());
            }
            if let Some(system) = &event.system {
                marked = marked.system(system.clone());
            }
            if let Some(folder) = &event.folder {
                marked = marked.folder(folder.clone());
            }
            if let Some(reference) = &event.reference {
                marked = marked.reference(reference.clone());
            }
            db.course().write(marked);
        }
        if done == Done::Stopped {
            if let (Some(stop), Some(work)) = (stop, &event.work) {
                tracing::info!(target: "works", "work {work}: the watch rule {} stops it", rule.id);
                stop(work, &title);
            }
        }
        done
    }

    /// The rules over a work's past events, oldest first («Проверить ход»): every hit, nothing written.
    pub fn over(&self, events: &[Stored]) -> Vec<PastHit> {
        let mut rows: HashMap<String, Row> = HashMap::new();
        let mut hits = Vec::new();
        for stored in events {
            let event = &stored.event;
            if event.kind == kinds::RULE {
                continue;
            }
            let in_a_row = rows.entry(event.work.clone().unwrap_or_default()).or_default().step(event);
            let facts = self.facts(event, in_a_row);
            for rule in self.rules.iter().filter(|rule| self.on(rule) && rule.wants(&event.kind)) {
                if rule.matcher.hits(event, &facts) {
                    hits.push(PastHit {
                        hit: Hit {
                            rule: rule.id.clone(),
                            title: rule.title_now(),
                            action: rule.action,
                            severity: rule.severity,
                        },
                        event: stored.id,
                        at: event.at,
                        kind: event.kind.clone(),
                        text: event.text.clone(),
                    });
                }
            }
        }
        hits
    }

    /// How many times the rules asked in a work since the gateway started.
    pub fn asks(&self, work: &str) -> u32 {
        self.works.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(work).map_or(0, |of| of.asks)
    }
}

impl Watch for Watcher {
    /// Every event before it is stored: quick, never the database's lock. A rule already held before its step
    /// (`held` in its data) is not marked again at its end.
    fn seen(&self, event: &Event) {
        if event.kind == kinds::RULE || !self.rules.iter().any(|rule| rule.wants(&event.kind)) {
            return;
        }
        let in_a_row = match &event.work {
            Some(work) => {
                let mut works = self.works.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if works.len() >= WORKS_KEPT && !works.contains_key(work) {
                    works.clear();
                }
                works.entry(work.clone()).or_default().row.step(event)
            }
            None => 0,
        };
        let held: Vec<&str> = event
            .data
            .as_ref()
            .and_then(|data| data.get("held"))
            .and_then(Value::as_array)
            .map(|held| held.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let facts = self.facts(event, in_a_row);
        for rule in &self.rules {
            if held.contains(&rule.id.as_str()) || !rule.wants(&event.kind) || !self.on(rule) {
                continue;
            }
            if rule.matcher.hits(event, &facts) {
                self.act(rule, event, false);
            }
        }
    }
}

#[cfg(test)]
mod tests;
