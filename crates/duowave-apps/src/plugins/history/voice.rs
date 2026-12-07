//! The history by voice (docs/plans/package-history.md, «Голосом»): the router's rule beside the plugins' phrases.
//!
//! - «верни погоду как было вчера / позавчера / утром / до последнего изменения», «откати погоду» — the code alone
//!   (decision 22); when the kind of the data changed on the way, the station asks «вернуть и данные?».
//! - «отмени последнее изменение в погоде» — to the version before the newest.
//! - «верни список покупок на вчера» — the data alone; the station asks first: what came after goes (and the step back
//!   can be undone — decision 21: a spoken «да» is enough).
//! - «верни как было» right after a step back — that step back undone; right after a new version a device's voice put
//!   on the desk at once (src/talk/ready.rs, the last fifteen minutes) — that version undone, on that device only.
//! - «что поменялось в погоде?» — the last records in a few words.
//!
//! Rights the running version does not have are never voice's: the admin's «ок» in the panel (decision 10).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use futures::future::BoxFuture;
use regex::Regex;
use serde_json::json;

use super::restore::local_time;
use super::{Author, History, Record, RecordKind, What, Who, INSTALLED};
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands::say;
use crate::skills::quick_commands::QuickMatch;
use crate::skills::router::{ExtraRules, EXECUTOR};
use crate::skills::skill::{ContinuationRequest, ExecutionContext, Outcome};
use crate::skills::text::{alike, normalize};

/// The rule's name in the journal.
const RULE: &str = "history:voice";
/// How long the station waits for «да» or «нет».
const CONFIRM_MS: u64 = 60_000;
/// «Верни как было» undoes a step back made this recently.
const UNDO_MS: i64 = 15 * 60_000;

static RESTORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        "^(?:верни|откати|восстанови) (?P<app>.+?) (?:как (?:было|была|были|раньше)|к тому что было) (?P<when>вчера|позавчера|сегодня утром|утром|до последнего изменения|до последней правки|до обновления)$",
    )
    .expect("a valid pattern")
});
static ROLLBACK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^(?:откати (?P<a>.+)|верни прежнюю версию (?P<b>.+)|отмени последнее изменение (?:в|у) (?P<c>.+))$")
        .expect("a valid pattern")
});
static DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^верни (?:данные )?(?P<app>.+?) на (?P<when>вчера|позавчера|утро|сегодняшнее утро)$")
        .expect("a valid pattern")
});
static CHANGED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^что (?:поменялось|изменилось|нового) (?:в|у) (?P<app>.+)$").expect("a valid pattern")
});
static UNDO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^(?:верни как было|отмени возврат|верни обратно)$").expect("a valid pattern"));
static YES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^(?:да|давай|верни|возвращай|конечно|ага|да верни)$").expect("a valid pattern"));
static NO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^(?:нет|не надо|не нужно|отмена|отмени|стоп|не возвращай)$").expect("a valid pattern")
});

/// A step back waiting for «да».
#[derive(Debug, Clone)]
struct Pending {
    app: String,
    title: String,
    record: String,
    /// «да» does this, «нет» that (None — nothing).
    yes: What,
    no: Option<What>,
}

pub struct VoiceHistory {
    history: Arc<History>,
    pending: Mutex<HashMap<String, Pending>>,
    /// The app whose new version a device's voice put on the desk lately (the talk layer's), for «верни как было».
    recent_edit: std::sync::OnceLock<RecentEdit>,
}

/// The app a device's voice changed on the desk in the last minutes.
pub type RecentEdit = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The installed app named by these words: (id, title).
fn find_app(history: &History, words: &str) -> Option<(String, String)> {
    let host = history.host()?;
    let said: Vec<&str> = words.split(' ').filter(|word| !word.is_empty()).collect();
    let mut best: Option<(usize, String, String)> = None;
    for package in host.visible_all() {
        let title = package.manifest.title.clone();
        let normalized = normalize(&title);
        let title_words: Vec<&str> = normalized.split(' ').filter(|word| word.chars().count() > 1).collect();
        if title_words.is_empty() {
            continue;
        }
        let matched = title_words.iter().filter(|word| said.iter().any(|said| alike(said, word))).count();
        let whole = matched == title_words.len() || said.iter().any(|said| *said == package.manifest.id);
        if whole && best.as_ref().is_none_or(|(score, _, _)| title_words.len() > *score) {
            best = Some((title_words.len(), package.manifest.id.clone(), title));
        }
    }
    best.map(|(_, id, title)| (id, title))
}

/// The moment a word of time means, in ms: «вчера» — the start of today, and so on.
fn cutoff(when: &str) -> Option<i64> {
    use chrono::{Local, TimeZone};
    let today = Local::now().date_naive();
    let at = |date: chrono::NaiveDate, hour: u32| {
        Local.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?).earliest().map(|at| at.timestamp_millis())
    };
    match when {
        "вчера" => at(today, 0),
        "позавчера" => at(today.pred_opt()?, 0),
        "утром" | "сегодня утром" | "утро" | "сегодняшнее утро" => at(today, 12),
        _ => None,
    }
}

fn ms(record: &Record) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&record.at).map(|at| at.timestamp_millis()).unwrap_or(0)
}

fn is_version(record: &Record) -> bool {
    record.kind.installs() || (record.kind == RecordKind::Restore && record.what.is_some_and(What::code))
}

impl VoiceHistory {
    pub fn new(history: Arc<History>) -> Arc<VoiceHistory> {
        Arc::new(VoiceHistory { history, pending: Mutex::new(HashMap::new()), recent_edit: std::sync::OnceLock::new() })
    }

    /// Who knows the device's last new version put on the desk by voice (src/talk/ready.rs).
    pub fn set_recent_edit(&self, recent_edit: RecentEdit) {
        let _ = self.recent_edit.set(recent_edit);
    }

    fn recent_edit(&self, device: &str) -> Option<String> {
        self.recent_edit.get().and_then(|recent| recent(device))
    }

    /// «Верни как было» after a new version a device's voice put on the desk: the version before it comes back.
    async fn rollback(&self, device: &str, app: &str, language: &str) -> Outcome {
        let title = self
            .history
            .host()
            .and_then(|host| host.installed(app))
            .map(|package| package.manifest.title.clone())
            .unwrap_or_else(|| app.to_string());
        let Some((record, _)) = self.version_before(app, "до последнего изменения") else {
            return Outcome::speech(say(language, "history.no_earlier", &[("title", &title)]));
        };
        match self.history.restore_plan(app, &record, What::Code) {
            Ok(plan) if plan.needs_approval => {
                Outcome::speech(say(language, "history.needs_rights", &[("title", &title)]))
            }
            Ok(_) => {
                let _ = device;
                self.run(app, &title, &record, What::Code, language).await
            }
            Err(error) => Outcome::speech(error.message),
        }
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether the intent is the history's: its rule, or the answer of a device it asked.
    pub fn handles(&self, intent: &Intent, device: &str) -> bool {
        intent.action == "history" || (intent.action == "continue" && self.pending().contains_key(device))
    }

    pub fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            let (device, language) = (context.device_tag.clone(), context.language.as_str());
            if intent.action == "continue" {
                let text = intent.params.get("text").and_then(|text| text.as_str()).unwrap_or_default();
                return Ok(self.answer(&device, &normalize(text), language).await);
            }
            let param = |key: &str| intent.params.get(key).and_then(|value| value.as_str()).unwrap_or_default();
            Ok(match param("kind") {
                "restore" => self.restore_code(&device, param("app"), param("when"), language).await,
                "data" => self.restore_data(&device, param("app"), param("when"), language),
                "changed" => self.changed(param("app"), language),
                "undo" => self.undo(language).await,
                "rollback" => self.rollback(&device, param("app"), language).await,
                _ => Outcome::speech(say(language, "history.what_to_restore", &[])),
            })
        })
    }

    /// The version to come back to: before the moment, or the one before the running one.
    fn version_before(&self, app: &str, when: &str) -> Option<(String, Record)> {
        let line = self.history.line(app);
        let installed = self.history.head(app, INSTALLED).map(|(_, record)| record.tree);
        let versions: Vec<&(String, Record)> = line.iter().filter(|(_, record)| is_version(record)).collect();
        match cutoff(when) {
            Some(cut) => versions.iter().rev().find(|(_, record)| ms(record) < cut).map(|found| (*found).clone()),
            // «До последнего изменения»: the newest version with other files than the running one.
            None => versions
                .iter()
                .rev()
                .find(|(_, record)| Some(&record.tree) != installed.as_ref())
                .map(|found| (*found).clone()),
        }
    }

    async fn restore_code(&self, device: &str, words: &str, when: &str, language: &str) -> Outcome {
        let Some((app, title)) = find_app(&self.history, words) else {
            return Outcome::speech(say(language, "history.no_app", &[("words", words)]));
        };
        let Some((record, found)) = self.version_before(&app, when) else {
            return Outcome::speech(say(language, "history.no_earlier", &[("title", &title)]));
        };
        if self.history.head(&app, INSTALLED).is_some_and(|(_, head)| head.tree == found.tree) {
            return Outcome::speech(say(language, "history.already", &[("title", &title)]));
        }
        let plan = match self.history.restore_plan(&app, &record, What::Code) {
            Ok(plan) => plan,
            Err(error) => return Outcome::speech(error.message),
        };
        if plan.needs_approval {
            return Outcome::speech(say(language, "history.needs_rights", &[("title", &title)]));
        }
        if plan.data_version_changed {
            self.pending().insert(
                device.to_string(),
                Pending { app, title: title.clone(), record, yes: What::CodeData, no: Some(What::Code) },
            );
            return asking(say(language, "history.ask_data_too", &[("title", &title)]));
        }
        self.run(&app, &title, &record, What::Code, language).await
    }

    fn restore_data(&self, device: &str, words: &str, when: &str, language: &str) -> Outcome {
        let Some((app, title)) = find_app(&self.history, words) else {
            return Outcome::speech(say(language, "history.no_app", &[("words", words)]));
        };
        let Some(cut) = cutoff(when) else {
            return Outcome::speech(say(language, "history.when_to_restore", &[]));
        };
        let found =
            self.history.line(&app).into_iter().rev().find(|(_, record)| record.data.is_some() && ms(record) < cut);
        let Some((record, snapshot)) = found else {
            return Outcome::speech(say(language, "history.no_snapshot", &[("title", &title)]));
        };
        self.pending()
            .insert(device.to_string(), Pending { app, title: title.clone(), record, yes: What::Data, no: None });
        asking(say(language, "history.ask_data", &[("title", &title), ("when", &local_time(&snapshot.at))]))
    }

    async fn answer(&self, device: &str, text: &str, language: &str) -> Outcome {
        let Some(pending) = self.pending().remove(device) else {
            return Outcome::speech(say(language, "history.nothing_pending", &[]));
        };
        // The history's own words («верни», «не возвращай»), else the yes and no of the answer's language.
        let words = &crate::skills::commands::pack_or_english(language).words;
        if YES.is_match(text) || words.says_yes(text) {
            return self.run(&pending.app, &pending.title, &pending.record, pending.yes, language).await;
        }
        if NO.is_match(text) || words.says_no(text) {
            return match pending.no {
                Some(what) => self.run(&pending.app, &pending.title, &pending.record, what, language).await,
                None => Outcome::speech(say(language, "history.left", &[])),
            };
        }
        self.pending().insert(device.to_string(), pending);
        asking(say(language, "history.yes_or_no", &[]))
    }

    async fn run(&self, app: &str, title: &str, record: &str, what: What, language: &str) -> Outcome {
        let by = Author { who: Who::Voice, name: None, via: Some("voice".into()) };
        match self.history.restore_installed(app, record, what, false, by, None).await {
            Ok(report) if report.restored => {
                let id = match what {
                    What::Data => "history.data_back",
                    What::CodeData => "history.all_back",
                    What::Code => "history.version_back",
                };
                Outcome::speech(say(language, id, &[("title", title)]))
            }
            Ok(_) => Outcome::speech(say(language, "history.needs_panel", &[])),
            Err(error) => Outcome::speech(say(language, "history.failed", &[("error", &error.message)])),
        }
    }

    /// The newest step back of the last minutes: its app and record.
    fn recent_restore(&self) -> Option<(String, Record)> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut newest: Option<(String, Record)> = None;
        for app in self.history.store().apps() {
            let Some((_, record)) = self.history.head(&app, INSTALLED) else { continue };
            if record.kind == RecordKind::Restore
                && now - ms(&record) < UNDO_MS
                && newest.as_ref().is_none_or(|(_, other)| ms(&record) > ms(other))
            {
                newest = Some((app, record));
            }
        }
        newest
    }

    /// «Верни как было»: the newest step back of the last minutes, undone.
    async fn undo(&self, language: &str) -> Outcome {
        let Some((app, record)) = self.recent_restore() else {
            return Outcome::speech(say(language, "history.no_recent", &[]));
        };
        let Some(before) = record.parents.first().cloned() else {
            return Outcome::speech(say(language, "history.gone", &[]));
        };
        let title = self
            .history
            .host()
            .and_then(|host| host.installed(&app))
            .map(|package| package.manifest.title.clone())
            .unwrap_or_else(|| app.clone());
        self.run(&app, &title, &before, record.what.unwrap_or(What::Code), language).await
    }

    fn changed(&self, words: &str, language: &str) -> Outcome {
        let Some((app, title)) = find_app(&self.history, words) else {
            return Outcome::speech(say(language, "history.no_app", &[("words", words)]));
        };
        let feed = self.history.feed(&app, None, 6);
        let lines: Vec<String> = feed
            .records
            .iter()
            .filter(|view| view.record.kind != RecordKind::Data)
            .take(3)
            .map(|view| {
                let record = &view.record;
                let what = match (&record.asked, record.kind) {
                    (Some(asked), _) => say(language, "history.asked", &[("asked", asked)]),
                    (None, RecordKind::Install) => {
                        let version = record.version.clone().unwrap_or_default();
                        say(language, "history.installed", &[("version", &version)])
                    }
                    (None, RecordKind::Catalog) => say(language, "history.catalog", &[]),
                    (None, RecordKind::Restore) => say(language, "history.restored", &[]),
                    (None, RecordKind::Merge) => say(language, "history.merged", &[]),
                    (None, _) => record.note.clone().unwrap_or_else(|| say(language, "history.edit", &[])),
                };
                say(language, "history.change", &[("at", &local_time(&record.at)), ("what", &what)])
            })
            .collect();
        if lines.is_empty() {
            return Outcome::speech(say(language, "history.nothing_yet", &[("title", &title)]));
        }
        Outcome::speech(say(language, "history.changes", &[("title", &title), ("lines", &lines.join(" "))]))
    }
}

fn asking(text: String) -> Outcome {
    Outcome {
        speech: Some(text),
        listen: true,
        continuation: Some(ContinuationRequest { capability: CapabilityName::Plugins, ttl_ms: CONFIRM_MS }),
        ..Outcome::default()
    }
}

/// The history's phrases for the router.
impl ExtraRules for VoiceHistory {
    fn matched_with(&self, normalized: &str, input: &crate::skills::router::RouteInput) -> Option<QuickMatch> {
        // «Верни как было» right after a new version this device's voice put on the desk.
        if UNDO.is_match(normalized) && self.recent_restore().is_none() {
            let app = self.recent_edit(&input.device_tag)?;
            let mut intent = Intent::new(CapabilityName::Plugins, "history");
            intent.params.insert(EXECUTOR.into(), json!(CapabilityName::Plugins.as_str()));
            intent.params.insert("kind".into(), json!("rollback"));
            intent.params.insert("app".into(), json!(app));
            return Some(QuickMatch::new(intent, RULE));
        }
        self.matched(normalized)
    }

    fn matched(&self, normalized: &str) -> Option<QuickMatch> {
        let mut intent = Intent::new(CapabilityName::Plugins, "history");
        intent.params.insert(EXECUTOR.into(), json!(CapabilityName::Plugins.as_str()));
        let mut set = |kind: &str, app: Option<&str>, when: Option<&str>| {
            intent.params.insert("kind".into(), json!(kind));
            if let Some(app) = app {
                intent.params.insert("app".into(), json!(app));
            }
            if let Some(when) = when {
                intent.params.insert("when".into(), json!(when));
            }
        };
        // Only what names an installed app (or undoes a step back just made) is the history's: anything else goes on
        // to the other rules and to Alice.
        let known = |app: Option<&str>| app.is_some_and(|app| find_app(&self.history, app).is_some());
        if let Some(found) = RESTORE.captures(normalized) {
            let app = found.name("app").map(|m| m.as_str());
            if !known(app) {
                return None;
            }
            set("restore", app, found.name("when").map(|m| m.as_str()));
        } else if let Some(found) = ROLLBACK.captures(normalized) {
            let app = found.name("a").or(found.name("b")).or(found.name("c")).map(|m| m.as_str());
            if !known(app) {
                return None;
            }
            set("restore", app, Some("до последнего изменения"));
        } else if let Some(found) = DATA.captures(normalized) {
            let app = found.name("app").map(|m| m.as_str());
            if !known(app) {
                return None;
            }
            set("data", app, found.name("when").map(|m| m.as_str()));
        } else if let Some(found) = CHANGED.captures(normalized) {
            let app = found.name("app").map(|m| m.as_str());
            if !known(app) {
                return None;
            }
            set("changed", app, None);
        } else if UNDO.is_match(normalized) && self.recent_restore().is_some() {
            set("undo", None, None);
        } else {
            return None;
        }
        Some(QuickMatch::new(intent, RULE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_a_step_back_by_its_words_and_the_apps_name_with_its_ending() {
        let found = RESTORE.captures("верни погоду как было вчера").unwrap();
        assert_eq!((&found["app"], &found["when"]), ("погоду", "вчера"));
        let found = RESTORE.captures("откати список покупок как было до последнего изменения").unwrap();
        assert_eq!(&found["app"], "список покупок");
        let found = ROLLBACK.captures("отмени последнее изменение в погоде").unwrap();
        assert_eq!(found.name("c").map(|m| m.as_str()), Some("погоде"));
        let found = DATA.captures("верни список покупок на вчера").unwrap();
        assert_eq!((&found["app"], &found["when"]), ("список покупок", "вчера"));
        assert!(CHANGED.is_match("что поменялось в погоде") && UNDO.is_match("верни как было"));
        assert!(!RESTORE.is_match("верни погоду") && !DATA.is_match("верни мне музыку"));
        assert!(alike("погоду", "погода") && alike("погоде", "погода") && alike("покупок", "покупок"));
        assert!(!alike("погода", "пол") && !alike("радио", "рассказ"));
        assert!(YES.is_match("да") && NO.is_match("не надо"));
        assert!(cutoff("вчера").is_some() && cutoff("до последнего изменения").is_none());
    }
}
