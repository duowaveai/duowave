//! The work folders (docs/plans/router-and-works.md, block A, 6; decisions 9 and 13): folders on this computer the
//! owner added in the panel for the helper to work in. Kept in the setting `work_folders`, local — a path stays on its
//! computer. Added only in the panel, by the admin: a folder with git (its top), not the gateway's data folder, not
//! the home folder itself. The rest of the gateway knows a folder only by its id and its name.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::git;
use super::workspace::inside;
use crate::core::events::Actor;
use crate::platform::http::ApiError;
use crate::router::budgets::{Budget, Measure};
use crate::settings::definitions::{WorkFolder, WORK_FOLDERS};
use crate::settings::SettingsService;

/// What a folder may say of itself at most: names, commands, rules.
const NAME: usize = 60;
const COMMANDS: usize = 20;
const COMMAND: usize = 500;
/// A card's other names at most, and what is read of a project's own notes.
const NAMES: usize = 8;
const READ: u64 = 8 * 1024;
const ABOUT_LINES: usize = 2;
const ABOUT_LINE: usize = 160;

pub fn list(settings: &SettingsService) -> Vec<WorkFolder> {
    settings.get(&WORK_FOLDERS, None).unwrap_or_default()
}

pub fn get(settings: &SettingsService, id: &str) -> Option<WorkFolder> {
    list(settings).into_iter().find(|folder| folder.id == id)
}

/// The folder a project is tied to: by its id, or by its path. Until 24.12 a project's window asked for a path in words
/// and kept it as it was typed («~/Projects/site»), which no lookup by an id ever found.
pub fn tied(settings: &SettingsService, home: Option<&Path>, named: &str) -> Option<WorkFolder> {
    get(settings, named).or_else(|| {
        let path = match (named.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => PathBuf::from(named),
        };
        // `Path` compares by its parts, so a slash at the end changes nothing.
        list(settings).into_iter().find(|folder| Path::new(&folder.path) == path)
    })
}

/// A folder as the panel sends it: everything but its id.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub name: Option<String>,
    pub path: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    /// The folder's set; empty — none.
    pub set: Option<String>,
    /// Stage 3's ceiling, read from stage 2 as the folder's budget in dollars: more than 0 sets its limit, 0 takes it
    /// away.
    pub max_usd: Option<f64>,
    /// The folder's budget `{measure, limit, steps}`; `null` takes it away.
    #[serde(default, deserialize_with = "some_value")]
    pub budget: Option<serde_json::Value>,
    pub prepare: Option<Vec<String>>,
    pub checks: Option<Vec<String>>,
    pub allow: Option<Vec<String>>,
    /// The card's other names (step 2 of docs/plans/works-context.md).
    pub names: Option<Vec<String>>,
    /// A found card: `true` confirms it, `false` hides it.
    pub confirm: Option<bool>,
}

/// Where the gateway itself keeps things: a folder there is never one to work in.
pub struct Guarded {
    pub data: Vec<PathBuf>,
    pub home: Option<PathBuf>,
}

/// A new folder: its path checked — there, with git at its top, not the gateway's, not the home folder itself.
pub async fn add(
    settings: &SettingsService,
    guarded: &Guarded,
    asked: Asked,
    actor: Option<Actor>,
) -> Result<WorkFolder, ApiError> {
    let path = checked_path(asked.path.as_deref().unwrap_or_default(), guarded).await?;
    let mut folders = list(settings);
    if let Some(there) = folders.iter_mut().find(|folder| Path::new(&folder.path) == path) {
        // A card found by itself, or hidden: added by hand, it is the person's now.
        if !(there.found || there.hidden) {
            return Err(ApiError::field("path", crate::tr!(works::this_folder_is)));
        }
        there.found = false;
        there.hidden = false;
        apply(there, Asked { path: None, ..asked })?;
        let confirmed = there.clone();
        settings.set(&WORK_FOLDERS, &folders, actor)?;
        return Ok(confirmed);
    }
    let name = asked
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| path.file_name().map(|name| name.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "folder".into());
    let base = git::slug(&name);
    let mut id = base.clone();
    let mut n = 2;
    while folders.iter().any(|folder| folder.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    let mut folder = WorkFolder {
        id,
        name: String::new(),
        path: path.display().to_string(),
        kind: "git".into(),
        agent: None,
        model: None,
        max_usd: None,
        budget: None,
        set: None,
        prepare: Vec::new(),
        checks: Vec::new(),
        allow: Vec::new(),
        names: Vec::new(),
        about: None,
        found: false,
        hidden: false,
        used_at: None,
    };
    apply(&mut folder, Asked { name: Some(name), path: None, ..asked })?;
    folders.push(folder.clone());
    settings.set(&WORK_FOLDERS, &folders, actor)?;
    Ok(folder)
}

/// A folder changed: its name, agent, model, ceiling, commands. Its path does not change: another folder is added anew.
pub fn update(
    settings: &SettingsService,
    id: &str,
    asked: Asked,
    actor: Option<Actor>,
) -> Result<WorkFolder, ApiError> {
    if asked.path.is_some() {
        return Err(ApiError::field("path", crate::tr!(works::folder_s_path)));
    }
    let mut folders = list(settings);
    let folder = folders
        .iter_mut()
        .find(|folder| folder.id == id)
        .ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such_work)))?;
    apply(folder, asked)?;
    let changed = folder.clone();
    settings.set(&WORK_FOLDERS, &folders, actor)?;
    Ok(changed)
}

pub fn remove(settings: &SettingsService, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
    let mut folders = list(settings);
    let before = folders.len();
    folders.retain(|folder| folder.id != id);
    if folders.len() == before {
        return Err(ApiError::not_found(crate::tr!(services::there_is_no_such_work)));
    }
    settings.set(&WORK_FOLDERS, &folders, actor)
}

/// The agent's card is gone: the folders that had it go back to the seat «Исполнитель». Their names, for the words.
pub fn forget_agent(settings: &SettingsService, agent: &str) -> Vec<String> {
    let mut folders = list(settings);
    let mut named = Vec::new();
    for folder in folders.iter_mut().filter(|folder| folder.agent.as_deref() == Some(agent)) {
        folder.agent = None;
        folder.model = None;
        named.push(folder.name.clone());
    }
    if !named.is_empty() {
        if let Err(error) = settings.set(&WORK_FOLDERS, &folders, None) {
            tracing::warn!(target: "works", "the folders still name the agent {agent}: {error:?}");
        }
    }
    named
}

/// The work folders' seats as a package's removal frees them (plugins/routes.rs: an agent's card removed).
pub struct Seats(pub std::sync::Arc<SettingsService>);

impl crate::plugins::routes::AgentSeats for Seats {
    fn forget_agent(&self, agent: &str) -> Vec<String> {
        forget_agent(&self.0, agent)
    }
}

fn apply(folder: &mut WorkFolder, asked: Asked) -> Result<(), ApiError> {
    if let Some(name) = asked.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::field("name", crate::tr!(works::folder_needs_name)));
        }
        folder.name = name.chars().take(NAME).collect();
    }
    if let Some(agent) = asked.agent {
        folder.agent = Some(agent.trim().to_string()).filter(|agent| !agent.is_empty());
    }
    if let Some(model) = asked.model {
        folder.model = Some(model.trim().to_string()).filter(|model| !model.is_empty());
    }
    if let Some(set) = asked.set {
        folder.set = Some(set.trim().to_string()).filter(|set| !set.is_empty());
    }
    let budget_touched = asked.max_usd.is_some() || asked.budget.is_some();
    if let Some(usd) = asked.max_usd {
        if !usd.is_finite() || usd < 0.0 || usd > 1000.0 {
            return Err(ApiError::field("maxUsd", crate::tr!(works::folder_s_budget)));
        }
        // The panel of stage 3 sends its dollars: the folder's budget in dollars, its steps as they were. Its empty
        // field (0) takes a budget in dollars away and leaves one in tokens, which it does not show.
        let had = budget_of(folder);
        folder.budget = match had {
            Some(budget) if usd > 0.0 && budget.measure == Measure::Usd => Some(Budget { limit: usd, ..budget }),
            _ if usd > 0.0 => Some(Budget::usd(usd)),
            Some(budget) if budget.measure == Measure::Tokens => Some(budget),
            _ => None,
        };
    }
    if let Some(budget) = asked.budget {
        folder.budget = match budget {
            serde_json::Value::Null => None,
            given => {
                let budget: Budget = serde_json::from_value(given)
                    .map_err(|_| ApiError::field("budget", crate::tr!(services::budget_is_object)))?;
                budget.check().map_err(|why| ApiError::field("budget", why))?;
                Some(budget)
            }
        };
    }
    if budget_touched {
        // Stage 3's field follows the budget's dollars, for the panel that shows it.
        folder.max_usd =
            folder.budget.as_ref().filter(|budget| budget.measure == Measure::Usd).map(|budget| budget.limit);
    }
    if let Some(prepare) = asked.prepare {
        folder.prepare = commands("prepare", prepare)?;
    }
    if let Some(checks) = asked.checks {
        folder.checks = commands("checks", checks)?;
    }
    if let Some(allow) = asked.allow {
        folder.allow = commands("allow", allow)?;
    }
    if let Some(names) = asked.names {
        folder.names = other_names(&folder.name, names);
    }
    if let Some(yes) = asked.confirm {
        folder.found = false;
        folder.hidden = !yes;
    }
    Ok(())
}

/// A card's other names: trimmed, short, none twice, not its own name.
fn other_names(name: &str, names: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for other in names {
        let other: String = other.trim().chars().take(NAME).collect();
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        if other.is_empty() || same(&other, name) || kept.iter().any(|kept| same(kept, &other)) {
            continue;
        }
        kept.push(other);
    }
    kept.truncate(NAMES);
    kept
}

/// The folders a phrase may name: all but the hidden ones (found cards too — their first work asks).
pub fn offered(settings: &SettingsService) -> Vec<WorkFolder> {
    list(settings).into_iter().filter(|folder| !folder.hidden).collect()
}

/// A found card confirmed (`true`) or hidden (`false`): by voice, «Работать в папке …? Да или нет».
pub fn confirm(settings: &SettingsService, id: &str, yes: bool) -> Result<WorkFolder, ApiError> {
    update(settings, id, Asked { confirm: Some(yes), ..Asked::default() }, None)
}

/// A work began in the folder: when, for its card.
pub fn used(settings: &SettingsService, id: &str, at: u64) {
    let mut folders = list(settings);
    let Some(folder) = folders.iter_mut().find(|folder| folder.id == id) else { return };
    folder.used_at = Some(at);
    if let Err(error) = settings.set(&WORK_FOLDERS, &folders, None) {
        tracing::warn!(target: "works", "the folder {id}: when it was used is not kept: {error:?}");
    }
}

/// Project cards found by themselves (step 2 of docs/plans/works-context.md): the folders work systems' sessions run
/// in, once a folder was seen in two of them (`places`). A folder is a card when it could be added by hand — git at
/// its top, not the home folder, none of the gateway's — and is not a card yet, hidden ones included. Its names and a
/// few lines come from its own `CLAUDE.md` or `AGENTS.md`. Returns the new cards.
pub async fn find(settings: &SettingsService, guarded: &Guarded, places: &[String]) -> Vec<WorkFolder> {
    let mut found = Vec::new();
    for place in places {
        let Ok(path) = checked_path(place, guarded).await else { continue };
        let known = list(settings);
        if known.iter().any(|folder| Path::new(&folder.path) == path) {
            continue;
        }
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "folder".into());
        let (names, about) = card_of(&path, &name);
        let Ok(mut folder) = add(
            settings,
            guarded,
            Asked { path: Some(path.display().to_string()), names: Some(names), ..Asked::default() },
            None,
        )
        .await
        else {
            continue;
        };
        folder.found = true;
        folder.about = about;
        let mut folders = list(settings);
        if let Some(kept) = folders.iter_mut().find(|kept| kept.id == folder.id) {
            *kept = folder.clone();
        }
        if settings.set(&WORK_FOLDERS, &folders, None).is_ok() {
            tracing::info!(target: "works", "a project card found: {}", folder.id);
            found.push(folder);
        }
    }
    found
}

/// What a project says of itself: its `CLAUDE.md` or `AGENTS.md` — the first heading as another name, when it names
/// the project and not the file, and a few short lines after it. Never the whole file.
pub fn card_of(path: &Path, name: &str) -> (Vec<String>, Option<String>) {
    let text = ["CLAUDE.md", "AGENTS.md"].iter().find_map(|file| {
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path.join(file)).ok()?;
        std::io::Read::read_to_end(&mut std::io::Read::take(file, READ), &mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    });
    let Some(text) = text else { return (Vec::new(), None) };
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let heading = lines.by_ref().find(|line| line.starts_with('#')).map(|line| line.trim_start_matches('#').trim());
    let names = heading
        .filter(|heading| names_a_project(heading))
        .map(|heading| other_names(name, vec![heading.to_string()]))
        .unwrap_or_default();
    let mut code = false;
    let about: Vec<&str> = lines
        .take_while(|line| !line.starts_with('#'))
        .filter(|line| {
            // No code: a fence and what is inside it are left out.
            if line.starts_with("```") {
                code = !code;
                return false;
            }
            !code && line.chars().count() <= ABOUT_LINE
        })
        .take(ABOUT_LINES)
        .collect();
    let about = Some(about.join(" ")).filter(|about| !about.is_empty());
    (names, about)
}

/// A heading that names the project, not the file or its kind: «Сайт DuoWave», not «CLAUDE.md» or «Project rules».
fn names_a_project(heading: &str) -> bool {
    let lower = heading.to_lowercase();
    let generic = [
        "claude",
        "agents",
        "agent",
        "instructions",
        "guidelines",
        "rules",
        "readme",
        "notes",
        "overview",
        "правила",
        "инструкции",
        "заметки",
        "описание",
    ];
    !heading.is_empty()
        && heading.chars().count() <= NAME
        && !lower.split(|c: char| !c.is_alphanumeric()).any(|word| generic.contains(&word))
}

/// A folder's budget: its own, else stage 3's ceiling of one run read as a budget in dollars with the default steps —
/// an older folder keeps its dollars.
pub fn budget_of(folder: &WorkFolder) -> Option<Budget> {
    folder.budget.clone().or_else(|| folder.max_usd.filter(|usd| *usd > 0.0).map(Budget::usd))
}

/// A field that may be `null`: given (`Some(Null)`) is not the same as left out (`None`).
fn some_value<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(deserializer).map(Some)
}

fn commands(field: &str, list: Vec<String>) -> Result<Vec<String>, ApiError> {
    let list: Vec<String> =
        list.into_iter().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect();
    if list.len() > COMMANDS || list.iter().any(|line| line.len() > COMMAND || line.contains('\n')) {
        return Err(ApiError::field(field, crate::tr!(works::at_most_20)));
    }
    Ok(list)
}

/// The folder's path as it is on disk: there, a folder, the top of a git work tree, none of the gateway's own.
async fn checked_path(asked: &str, guarded: &Guarded) -> Result<PathBuf, ApiError> {
    let asked = asked.trim();
    if asked.is_empty() {
        return Err(ApiError::field("path", crate::tr!(works::give_folder_s)));
    }
    let expanded = match (asked.strip_prefix("~/"), &guarded.home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(asked),
    };
    if !expanded.is_absolute() {
        return Err(ApiError::field("path", crate::tr!(works::folder_s_full)));
    }
    let path = crate::utils::files::canonical(&expanded)
        .map_err(|_| ApiError::field("path", crate::tr!(works::there_is_no_such_folder)))?;
    if !path.is_dir() {
        return Err(ApiError::field("path", crate::tr!(works::this_is_file)));
    }
    let home = guarded.home.as_ref().and_then(|home| crate::utils::files::canonical(home).ok());
    if path.parent().is_none() || home.as_deref() == Some(path.as_path()) {
        return Err(ApiError::field("path", crate::tr!(works::home_folder_and)));
    }
    if guarded.data.iter().any(|data| inside(&path, data) || inside(data, &path)) {
        return Err(ApiError::field("path", crate::tr!(works::this_is_duowave)));
    }
    // Only with git (decision 9): the work's result is a branch.
    let Some(top) = git::toplevel(&path).await else {
        return Err(ApiError::field("path", crate::tr!(works::this_folder_has)));
    };
    let top = crate::utils::files::canonical(&top).unwrap_or(top);
    if top != path {
        return Err(ApiError::field("path", crate::tr!(works::this_folder_is_part, top = top.display())));
    }
    if git::head_commit(&path).await.is_none() {
        return Err(ApiError::field("path", crate::tr!(works::repository_has_no)));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::storage::Db;
    use std::sync::Arc;

    #[tokio::test]
    async fn only_a_folder_with_git_and_none_of_the_gateways_is_added() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(&dir.path().join("state"))).unwrap());
        let settings = SettingsService::new(db, EventBus::new());
        let home = dir.path().join("home");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let guarded = Guarded { data: vec![data.clone()], home: Some(home.clone()) };
        let plain = home.join("notes");
        std::fs::create_dir_all(&plain).unwrap();
        let asked = |path: &Path| Asked { path: Some(path.display().to_string()), ..Asked::default() };
        let refused = add(&settings, &guarded, asked(&plain), None).await.unwrap_err();
        assert!(format!("{refused:?}").contains("git"), "{refused:?}");
        assert!(add(&settings, &guarded, asked(&home), None).await.is_err(), "the home folder itself");
        assert!(add(&settings, &guarded, asked(&data), None).await.is_err(), "the gateway's own");
        assert!(add(&settings, &guarded, asked(Path::new("relative/x")), None).await.is_err());
        let site = home.join("Сайт");
        std::fs::create_dir_all(site.join("src")).unwrap();
        git::git(&site, &["init", "--quiet", "-b", "main"]).await.unwrap();
        assert!(add(&settings, &guarded, asked(&site), None).await.is_err(), "no commit yet");
        std::fs::write(site.join("a.txt"), "a").unwrap();
        git::git(&site, &["add", "-A"]).await.unwrap();
        git::git(&site, &["-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-qm", "a"]).await.unwrap();
        assert!(add(&settings, &guarded, asked(&site.join("src")), None).await.is_err(), "a part of the repository");
        let added =
            add(&settings, &guarded, Asked { checks: Some(vec!["npm test".into(), " ".into()]), ..asked(&site) }, None)
                .await
                .unwrap();
        assert_eq!((added.id.as_str(), added.name.as_str(), added.kind.as_str()), ("sayt", "Сайт", "git"));
        assert_eq!(added.checks, vec!["npm test".to_string()]);
        // A project names it by its id; one tied before 24.12, by the path as it was typed.
        let project = |named: &str| {
            tied(&settings, Some(&crate::utils::files::canonical(&home).unwrap()), named).map(|folder| folder.id)
        };
        assert_eq!(project("sayt").as_deref(), Some("sayt"));
        assert_eq!(project("~/Сайт/").as_deref(), Some("sayt"));
        assert_eq!(project(&added.path).as_deref(), Some("sayt"));
        assert_eq!(project("~/notes"), None);
        assert!(add(&settings, &guarded, asked(&site), None).await.is_err(), "added already");
        let changed = update(
            &settings,
            "sayt",
            Asked { allow: Some(vec!["Bash(git push:*)".into()]), max_usd: Some(3.0), ..Asked::default() },
            None,
        )
        .unwrap();
        assert_eq!((changed.allow.len(), changed.max_usd), (1, Some(3.0)));
        // Stage 3's dollars are the folder's budget now.
        assert_eq!(changed.budget, Some(Budget::usd(3.0)));
        let tokens = serde_json::json!({"measure": "tokens", "limit": 200000, "steps": [{"at": 1, "do": "stop"}]});
        let changed = update(&settings, "sayt", Asked { budget: Some(tokens), ..Asked::default() }, None).unwrap();
        assert_eq!(
            (changed.budget.as_ref().map(|budget| budget.measure), changed.max_usd),
            (Some(Measure::Tokens), None)
        );
        let wrong = serde_json::json!({"limit": -1});
        assert!(update(&settings, "sayt", Asked { budget: Some(wrong), ..Asked::default() }, None).is_err());
        let changed =
            update(&settings, "sayt", Asked { budget: Some(serde_json::Value::Null), ..Asked::default() }, None)
                .unwrap();
        assert_eq!((changed.budget.clone(), budget_of(&changed)), (None, None));
        // A folder of stage 3 kept its ceiling: read as a budget in dollars.
        let old = WorkFolder { max_usd: Some(2.5), budget: None, ..changed };
        assert_eq!(budget_of(&old), Some(Budget::usd(2.5)));
        assert_eq!(list(&settings).len(), 1);
        remove(&settings, "sayt", None).unwrap();
        assert!(list(&settings).is_empty());
    }

    /// Step 2 of docs/plans/works-context.md: a folder sessions ran in becomes a found card, named also by its own
    /// notes' heading; «нет» hides it for good, adding it by hand makes it the person's.
    #[tokio::test]
    async fn a_sessions_folder_becomes_a_found_card_and_the_answer_confirms_or_hides_it() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(&dir.path().join("state"))).unwrap());
        let settings = SettingsService::new(db, EventBus::new());
        let home = dir.path().join("home");
        let guarded = Guarded { data: vec![dir.path().join("data")], home: Some(home.clone()) };
        let site = home.join("landing");
        std::fs::create_dir_all(&site).unwrap();
        std::fs::write(
            site.join("CLAUDE.md"),
            "# Сайт продукта\n\nЛендинг и блог.\n```\nnpm run dev\n```\nСобирается Astro.\n\n## Правила\nНе пушить.\n",
        )
        .unwrap();
        git::git(&site, &["init", "--quiet", "-b", "main"]).await.unwrap();
        git::git(&site, &["add", "-A"]).await.unwrap();
        git::git(&site, &["-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-qm", "a"]).await.unwrap();
        let notes = home.join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        let places = vec![site.display().to_string(), notes.display().to_string(), home.display().to_string()];

        let found = find(&settings, &guarded, &places).await;
        assert_eq!(found.len(), 1, "only a folder that could be added by hand: git, not the home folder");
        let card = &found[0];
        assert_eq!((card.name.as_str(), card.found, card.hidden), ("landing", true, false));
        assert_eq!(card.names, vec!["Сайт продукта".to_string()]);
        assert_eq!(card.about.as_deref(), Some("Лендинг и блог. Собирается Astro."), "a few lines, no code");
        assert_eq!(offered(&settings).len(), 1, "a found card is offered: its first work asks");
        assert!(find(&settings, &guarded, &places).await.is_empty(), "once");

        confirm(&settings, &card.id, false).unwrap();
        assert!(offered(&settings).is_empty(), "hidden");
        assert!(find(&settings, &guarded, &places).await.is_empty(), "a hidden card is not found again");
        let asked = Asked { path: Some(site.display().to_string()), ..Asked::default() };
        let mine = add(&settings, &guarded, asked, None).await.unwrap();
        assert_eq!((mine.id.as_str(), mine.found, mine.hidden), (card.id.as_str(), false, false), "the person's now");
        assert_eq!(list(&settings).len(), 1);
        used(&settings, &mine.id, 42);
        assert_eq!(get(&settings, &mine.id).and_then(|folder| folder.used_at), Some(42));
    }

    #[test]
    fn a_heading_of_the_file_or_of_rules_is_not_a_name() {
        let dir = tempfile::tempdir().unwrap();
        for heading in ["# CLAUDE.md", "# Project instructions", "# Правила работы", "# AGENTS"] {
            std::fs::write(dir.path().join("CLAUDE.md"), format!("{heading}\nО проекте.\n")).unwrap();
            let (names, about) = card_of(dir.path(), "site");
            assert!(names.is_empty(), "{heading}");
            assert_eq!(about.as_deref(), Some("О проекте."));
        }
        std::fs::write(dir.path().join("CLAUDE.md"), "# site\n").unwrap();
        assert_eq!(card_of(dir.path(), "site"), (Vec::new(), None), "its own name is not another one");
        std::fs::remove_file(dir.path().join("CLAUDE.md")).unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "# Бот погоды\n").unwrap();
        assert_eq!(card_of(dir.path(), "bot").0, vec!["Бот погоды".to_string()]);
    }
}
