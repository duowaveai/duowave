//! Sets (docs/plans/connections.md, §4): a package of kind `set` brings skills for the home's agents, names the apps
//! it installs and the services it works with.
//!
//! - Its skills are text: the agents read them, they switch on and off one by one or together, and they go with the
//!   set. The skill store finds them in the set's folder (`skills/<name>/`), as it finds a skill package's.
//! - Its apps install as packages of their own, each once, each with its own rights; a connection it works with is
//!   added from its card. What a set brought is kept in `catalog_set_members` (migration 0034): «Удалить набор и его
//!   приложения» takes away only that, and only what no other set of this home names.
//! - Its skills may say `~~project tracker` instead of a service's name: the words its `connectors` list maps to a
//!   category, and the skill store adds what this home has connected for each (`agent_skills.rs`, «~~ block»).
//! - Its history goes to the event log as `set.change` (rule 4); `skill.change` stays each skill's.
//! - A plugin made for Claude comes in as a set a person added (`import.rs`, §5).

pub mod import;

use std::path::Path;
use std::sync::{Arc, OnceLock, Weak};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_skills::{self, SkillStore};
use crate::core::events::Actor;
use crate::mcp::McpService;
use crate::platform::http::ApiError;
use crate::plugins::catalog::PackageCatalog;
use crate::plugins::controller::PluginHost;
use crate::plugins::manifest::PackageKind;
use crate::plugins::registry::{Origin, Package};
use crate::storage::Db;
use crate::utils::time::now_iso;

/// A set's skills, each in a folder of its own under this one.
pub const SKILLS: &str = "skills";
const MAX_SKILLS: usize = 64;
const MAX_APPS: usize = 16;
const MAX_WORKS_WITH: usize = 14;
const MAX_CONNECTORS: usize = 32;
const MAX_CARDS: usize = 16;
const MAX_SERVERS: usize = 24;
const MAX_ARGS: usize = 16;

/// What a set's folder may hold beside `skills/` and `assets/`.
const TOP: [&str; 9] = [
    "manifest.json",
    "CONNECTORS.md",
    "LICENSE",
    "LICENSE.md",
    "LICENSE.txt",
    "NOTICE",
    "NOTICE.md",
    "NOTICE.txt",
    "README.md",
];
/// The files a skill of a set may hold: text only (§4 «Text only»).
const TEXT: [&str; 7] = ["md", "txt", "csv", "json", "yaml", "yml", "tsv"];

/// A set's list as its manifest has it (`set`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SetList {
    pub skills: Vec<String>,
    /// The catalog ids of the apps it installs.
    pub apps: Vec<String>,
    pub works_with: Vec<WorksWith>,
    /// The words its skills use for a kind of service, and the category each means.
    pub connectors: Vec<Connector>,
    /// Servers it names that no card has (a Claude plugin's `.mcp.json`, §5): offered as «Свой сервер», the person
    /// sees each and adds it or not; a program only on a computer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<OwnServer>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnServer {
    pub name: String,
    /// A remote server's address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A program's command and arguments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorksWith {
    pub category: String,
    /// The connection cards that fit, DuoWave's first.
    pub cards: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connector {
    /// `~~project tracker`.
    pub placeholder: String,
    pub category: String,
}

impl SetList {
    /// A set's list as a manifest or a feed gives it, checked.
    pub fn read(value: &Value) -> Result<SetList, String> {
        let list: SetList = serde_json::from_value(value.clone()).map_err(|error| format!("set: {error}"))?;
        list.check()?;
        Ok(list)
    }

    fn check(&self) -> Result<(), String> {
        if self.skills.is_empty() || self.skills.len() > MAX_SKILLS {
            return Err(format!("set.skills: 1 to {MAX_SKILLS} skills"));
        }
        if let Some(name) = self.skills.iter().find(|name| !agent_skills::plain_name(name)) {
            return Err(format!("set.skills: «{name}» is no skill's name"));
        }
        if self.apps.len() > MAX_APPS || self.apps.iter().any(|id| !crate::plugins::manifest::valid_id(id)) {
            return Err(format!("set.apps: up to {MAX_APPS} package ids"));
        }
        let categories = crate::mcp::mcp_cards::CATEGORIES;
        if self.works_with.len() > MAX_WORKS_WITH {
            return Err(format!("set.worksWith: up to {MAX_WORKS_WITH} categories"));
        }
        for works in &self.works_with {
            if !categories.contains(&works.category.as_str()) {
                return Err(format!("set.worksWith: «{}» is no category", works.category));
            }
            if works.cards.len() > MAX_CARDS || works.cards.iter().any(|id| !crate::plugins::manifest::valid_id(id)) {
                return Err(format!("set.worksWith.cards: up to {MAX_CARDS} card ids"));
            }
        }
        self.check_servers()?;
        if self.connectors.len() > MAX_CONNECTORS {
            return Err(format!("set.connectors: up to {MAX_CONNECTORS}"));
        }
        for connector in &self.connectors {
            let words = connector.placeholder.strip_prefix("~~").unwrap_or_default();
            if !plain_placeholder(words) || !categories.contains(&connector.category.as_str()) {
                return Err(format!("set.connectors: «{}»", connector.placeholder));
            }
        }
        Ok(())
    }

    /// Each «Свой сервер» offer an address or a program, plain lines.
    fn check_servers(&self) -> Result<(), String> {
        if self.servers.len() > MAX_SERVERS {
            return Err(format!("set.servers: up to {MAX_SERVERS}"));
        }
        let line = |text: &str, max: usize| {
            !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
        };
        for server in &self.servers {
            let address = server
                .url
                .as_deref()
                .is_some_and(|url| line(url, 500) && (url.starts_with("https://") || url.starts_with("http://")));
            let program = server.command.as_deref().is_some_and(|command| line(command, 200))
                && server.args.len() <= MAX_ARGS
                && server.args.iter().all(|arg| arg.chars().count() <= 300 && !arg.chars().any(char::is_control));
            if !line(&server.name, 64) || address == program {
                return Err(format!("set.servers: «{}»", server.name));
            }
        }
        Ok(())
    }
}

/// The words after `~~`: letters, digits, spaces and `-&/`, at most 40.
fn plain_placeholder(words: &str) -> bool {
    !words.trim().is_empty() && words.len() <= 40 && words.chars().all(|c| c.is_alphanumeric() || " -&/".contains(c))
}

/// A set's list from its folder's manifest: none when the folder is not a whole set's.
pub fn list_of(dir: &Path) -> Option<SetList> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_str(&text).ok()?;
    if manifest.get("kind").and_then(Value::as_str) != Some("set") {
        return None;
    }
    SetList::read(manifest.get("set")?).ok()
}

/// Where a person's set came from: its manifest's `imported`.
fn imported_of(dir: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_str(&text).ok()?;
    manifest.get("imported").filter(|imported| imported.is_object()).cloned()
}

/// Whether a set's folder is whole (§4): its list; each skill a whole skill (`check_package`) named as its folder and
/// listed; nothing but text beside them. Its list.
pub fn check(dir: &Path) -> Result<SetList, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "no manifest.json".to_string())?;
    let manifest: Value = serde_json::from_str(&text).map_err(|error| format!("manifest.json: {error}"))?;
    let list = SetList::read(manifest.get("set").ok_or("no set list")?)?;
    for entry in std::fs::read_dir(dir).map_err(|error| error.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let fits = if folder { name == SKILLS || name == "assets" } else { TOP.contains(&name.as_str()) };
        if !fits && !name.starts_with('.') {
            return Err(format!("«{name}»: a set holds its skills and texts only (no hooks, agents or scripts)"));
        }
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir.join(SKILLS)).map_err(|_| "no skills folder".to_string())?.flatten() {
        let folder = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if !folder.is_dir() {
            return Err(format!("{SKILLS}/{name}: a skill is a folder"));
        }
        let named = agent_skills::check_package(&folder).map_err(|why| format!("{SKILLS}/{name}: {why}"))?;
        if named != name {
            return Err(format!("{SKILLS}/{name}: its SKILL.md names «{named}»"));
        }
        text_only(&folder, &format!("{SKILLS}/{name}"))?;
        found.push(name);
    }
    found.sort();
    let mut listed = list.skills.clone();
    listed.sort();
    if found != listed {
        return Err(format!("set.skills names {listed:?}, the folder has {found:?}"));
    }
    Ok(list)
}

fn text_only(folder: &Path, at: &str) -> Result<(), String> {
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            text_only(&path, &format!("{at}/{name}"))?;
            continue;
        }
        let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default();
        if !TEXT.contains(&extension.to_ascii_lowercase().as_str()) {
            return Err(format!("{at}/{name}: a skill of a set holds text only"));
        }
    }
    Ok(())
}

// What a set brought: `catalog_set_members`.

/// A member a set brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// `app` or `connection`.
    pub kind: String,
    pub id: String,
}

fn note_member(db: &Db, set: &str, kind: &str, id: &str) -> Result<(), ApiError> {
    db.with(|c| {
        c.execute(
            "INSERT OR IGNORE INTO catalog_set_members (set_id, member_kind, member_id, brought, added_at)
             VALUES (?1, ?2, ?3, 1, ?4)",
            rusqlite::params![set, kind, id, now_iso()],
        )
    })
    .map_err(ApiError::internal)?;
    Ok(())
}

fn members(db: &Db, set: &str) -> Vec<Member> {
    db.with(|c| {
        let mut statement = c.prepare(
            "SELECT member_kind, member_id FROM catalog_set_members WHERE set_id = ?1 AND brought = 1
             ORDER BY added_at, member_id",
        )?;
        let rows = statement.query_map([set], |row| Ok(Member { kind: row.get(0)?, id: row.get(1)? }))?;
        rows.collect::<Result<Vec<_>, _>>()
    })
    .unwrap_or_default()
}

fn forget_members(db: &Db, set: &str) {
    let _ = db.with(|c| c.execute("DELETE FROM catalog_set_members WHERE set_id = ?1", [set]));
}

/// `set.change` (rule 4): what happened to a set, who did it, and what it brought or took away.
pub fn note_change(db: &Db, set: &str, version: &str, what: &str, actor: Option<&Actor>, more: Value) {
    use crate::course::{self, kinds, Event, How};
    let (who, how) = match actor {
        Some(actor) => (course::person(&actor.id), How::Said),
        None => (course::DUOWAVE.to_string(), How::Seen),
    };
    let mut data = json!({ "set": set, "version": version, "what": what });
    if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
        data.extend(more);
    }
    let event = Event::new(course::course_or_new(course::current().as_deref()), kinds::SET_CHANGE, who, how).data(data);
    db.course().write(event);
}

// The sets of this home.

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetView {
    pub id: String,
    pub version: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `catalog`, or `person` for a set a person put in (a Claude plugin, §5).
    pub source: &'static str,
    /// Every skill of it on.
    pub on: bool,
    pub skills: Vec<SetSkill>,
    pub apps: Vec<SetApp>,
    pub works_with: Vec<SetWorks>,
    /// «Свой сервер» offers: a program only on a computer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<OwnServer>,
    /// It brought an app or a connection: the second removal button is shown.
    pub brought: bool,
    /// Where a person's set came from (§5): `{from, repo?, path?, commit?, plugin, notTaken}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetSkill {
    pub name: String,
    pub description: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetApp {
    pub id: String,
    pub installed: bool,
    /// This set installed it.
    pub brought: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetWorks {
    pub category: String,
    pub cards: Vec<String>,
    /// The connections of this home in that category: `{id, title, agents}`, `agents` when «Агенту можно» is on.
    pub connected: Vec<Value>,
}

/// What each removal button takes away and what stays, and why.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Removal {
    pub skills: Vec<String>,
    pub goes: Vec<Value>,
    pub stays: Vec<Value>,
}

/// The home's sets: their views, the members they brought, the two removals, switching their skills together.
pub struct SetsService {
    db: Arc<Db>,
    host: Arc<PluginHost>,
    catalog: Arc<PackageCatalog>,
    mcp: Arc<McpService>,
    skills: OnceLock<Weak<SkillStore>>,
    /// Where a GitHub link's plugin is read: GitHub, or a test's.
    github: std::sync::RwLock<import::GitHub>,
}

impl SetsService {
    pub fn new(
        db: Arc<Db>,
        host: Arc<PluginHost>,
        catalog: Arc<PackageCatalog>,
        mcp: Arc<McpService>,
    ) -> Arc<SetsService> {
        let github = std::sync::RwLock::new(import::GitHub::default());
        Arc::new(SetsService { db, host, catalog, mcp, skills: OnceLock::new(), github })
    }

    pub fn set_skills(&self, store: &Arc<SkillStore>) {
        let _ = self.skills.set(Arc::downgrade(store));
    }

    fn skills(&self) -> Option<Arc<SkillStore>> {
        self.skills.get().and_then(Weak::upgrade)
    }

    /// Another GitHub: a test's.
    pub fn set_github(&self, github: import::GitHub) {
        *self.github.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = github;
    }

    /// A plugin made for Claude, in as a set the person added (§5): the set with what was not taken, or a
    /// marketplace's list to pick from. The same plugin again replaces the person's earlier set of it.
    pub async fn import(
        &self,
        from: import::From,
        pick: import::Pick,
        actor: Option<Actor>,
    ) -> Result<Value, ApiError> {
        let github = self.github.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let fetched = import::fetch(from, &pick, &github, self.host.on_station()).await?;
        let cards = self.mcp.cards();
        let picked = pick.clone();
        let found = tokio::task::spawn_blocking(move || import::read(fetched, &picked, &cards))
            .await
            .map_err(ApiError::internal)?
            .map_err(ApiError::bad_request)?;
        let (built, not_taken, mut source, key) = match found {
            import::Found::Choose(list) => return Ok(list),
            import::Found::Set { built, not_taken, source, key } => (built, not_taken, source, key),
        };
        let earlier = self.installed().into_iter().find(|(package, _, origin)| {
            let known = imported_of(&package.dir).and_then(|imported| imported.get("key").cloned());
            *origin == Origin::User && known.as_ref().and_then(Value::as_str) == Some(key.as_str())
        });
        let id = earlier
            .as_ref()
            .map(|(package, _, _)| package.manifest.id.clone())
            .unwrap_or_else(crate::plugins::manifest::new_package_id);
        let change = if earlier.is_some() { "updated" } else { "installed" };
        source["key"] = json!(key);
        let manifest = import::manifest_of(&id, &built, &source);
        let (root, place, version, skills) =
            (self.host.packages_dir().to_path_buf(), id.clone(), built.version.clone(), built.list.skills.len());
        tokio::task::spawn_blocking(move || import::write(&root, &place, &manifest, &built.files))
            .await
            .map_err(ApiError::internal)?
            .map_err(|why| ApiError::bad_request(crate::tr!(plugins::plugin_did_not, why = why)))?;
        self.host.note_installed(&id, crate::plugins::registry::SOURCE_LOCAL, actor.clone())?;
        self.host.announce(&id, change, Some(version.clone()), actor.clone());
        let mut more = json!({ "source": "person", "from": source["from"], "skills": skills });
        for field in ["repo", "path", "commit"] {
            if let Some(value) = source.get(field) {
                more[field] = value.clone();
            }
        }
        more["notTaken"] = json!(not_taken.lines().len());
        note_change(&self.db, &id, &version, change, actor.as_ref(), more);
        let (package, list, origin) = self.one(&id)?;
        let set = self.view_of(&package, &list, origin);
        Ok(json!({ "status": "imported", "set": set, "notTaken": not_taken.lines(), "commit": source.get("commit") }))
    }

    /// The sets installed here, each with its list: from the catalog, or put in by a person.
    fn installed(&self) -> Vec<(Arc<Package>, SetList, Origin)> {
        self.host
            .installed_all()
            .into_iter()
            .filter(|package| package.manifest.kind == PackageKind::Set)
            .filter_map(|package| {
                let list = list_of(&package.dir)?;
                let origin = self.host.origin_of(&package.manifest.id);
                matches!(origin, Origin::Catalog | Origin::User).then_some((package, list, origin))
            })
            .collect()
    }

    fn one(&self, id: &str) -> Result<(Arc<Package>, SetList, Origin), ApiError> {
        self.installed()
            .into_iter()
            .find(|(package, _, _)| package.manifest.id == id)
            .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_set)))
    }

    pub fn list(&self) -> Vec<SetView> {
        self.installed().into_iter().map(|(package, list, origin)| self.view_of(&package, &list, origin)).collect()
    }

    fn view_of(&self, package: &Package, list: &SetList, origin: Origin) -> SetView {
        let id = &package.manifest.id;
        let store = self.skills();
        let skills: Vec<SetSkill> = list
            .skills
            .iter()
            .map(|name| {
                let info = store.as_ref().and_then(|store| store.info(name));
                SetSkill {
                    name: name.clone(),
                    description: info.as_ref().map(|info| info.description.clone()).unwrap_or_default(),
                    on: info.is_some_and(|info| info.on),
                }
            })
            .collect();
        let brought = members(&self.db, id);
        let apps = list
            .apps
            .iter()
            .map(|app| SetApp {
                id: app.clone(),
                installed: self.host.installed(app).is_some(),
                brought: brought.iter().any(|member| member.kind == "app" && member.id == *app),
            })
            .collect();
        let connected = self.mcp.connected();
        let (works_with, servers) = self.offers(list);
        let works_with = works_with
            .into_iter()
            .map(|works| SetWorks {
                connected: connected
                    .iter()
                    .filter(|one| one.category == works.category)
                    .map(|one| json!({ "id": one.server, "title": one.title, "agents": one.agents }))
                    .collect(),
                category: works.category,
                cards: works.cards,
            })
            .collect();
        SetView {
            id: id.clone(),
            version: package.version(),
            title: package.manifest.title.clone(),
            description: package.manifest.description.clone(),
            source: if origin == Origin::Catalog { "catalog" } else { "person" },
            on: !skills.is_empty() && skills.iter().all(|skill| skill.on),
            skills,
            apps,
            works_with,
            servers,
            brought: !brought.is_empty(),
            imported: (origin != Origin::Catalog).then(|| imported_of(&package.dir)).flatten(),
        }
    }

    /// What a set offers here: its «работает с», and its «Свой сервер» offers. An offer whose service has a card on
    /// this hub by now is that card, in the card's category: the set may be older than the card.
    fn offers(&self, list: &SetList) -> (Vec<WorksWith>, Vec<OwnServer>) {
        let on_station = self.host.on_station();
        let cards = self.mcp.cards();
        let mut works_with = list.works_with.clone();
        let mut servers = Vec::new();
        for server in list.servers.iter().filter(|server| server.url.is_some() || !on_station) {
            let Some(card) = server.url.as_deref().and_then(|url| import::card_at(&cards, url)) else {
                servers.push(server.clone());
                continue;
            };
            match works_with.iter_mut().find(|works| works.category == card.category()) {
                Some(works) if works.cards.contains(&card.id) => {}
                Some(works) => works.cards.push(card.id.clone()),
                None => {
                    works_with.push(WorksWith { category: card.category().to_string(), cards: vec![card.id.clone()] })
                }
            }
        }
        (works_with, servers)
    }

    /// Whether another set of this home names this member: its apps, or a card of its «работает с».
    fn named_elsewhere(&self, set: &str, member: &Member) -> Option<String> {
        let card = (member.kind == "connection").then(|| self.mcp.card_of(&member.id)).flatten();
        self.installed().into_iter().find_map(|(package, list, _)| {
            if package.manifest.id == set {
                return None;
            }
            let names = match member.kind.as_str() {
                "app" => list.apps.contains(&member.id),
                _ => card
                    .as_ref()
                    .is_some_and(|card| self.offers(&list).0.iter().any(|works| works.cards.contains(card))),
            };
            names.then(|| package.manifest.title.clone())
        })
    }

    /// What «Удалить набор» and «Удалить набор и его приложения» take away (§4): the set's skills; what the set
    /// brought that goes with the second button; what stays, each with its reason.
    pub fn removal(&self, id: &str) -> Result<Removal, ApiError> {
        let (_, list, _) = self.one(id)?;
        let mut removal = Removal { skills: list.skills.clone(), ..Removal::default() };
        let brought = members(&self.db, id);
        for member in &brought {
            let Some((title, built_in)) = self.member_now(member) else { continue };
            let item = |why: Option<&str>, by: Option<String>| {
                let mut item = json!({ "kind": member.kind, "id": member.id, "title": title });
                if let Some(why) = why {
                    item["why"] = json!(why);
                }
                if let Some(by) = by {
                    item["by"] = json!(by);
                }
                item
            };
            if built_in {
                removal.stays.push(item(Some("built_in"), None));
            } else if let Some(other) = self.named_elsewhere(id, member) {
                removal.stays.push(item(Some("needed"), Some(other)));
            } else {
                removal.goes.push(item(None, None));
            }
        }
        // Named by the set but there before it: stays.
        for app in &list.apps {
            let member = Member { kind: "app".into(), id: app.clone() };
            if brought.contains(&member) {
                continue;
            }
            if let Some((title, _)) = self.member_now(&member) {
                removal.stays.push(json!({ "kind": "app", "id": app, "title": title, "why": "before" }));
            }
        }
        // And the connections of its kinds of services that it did not bring.
        let (works_with, _) = self.offers(&list);
        for one in self.mcp.connected() {
            let card = self.mcp.card_of(&one.server);
            let named = works_with.iter().any(|works| {
                works.category == one.category || card.as_ref().is_some_and(|card| works.cards.contains(card))
            });
            let member = Member { kind: "connection".into(), id: one.server.clone() };
            if named && !brought.contains(&member) {
                removal
                    .stays
                    .push(json!({ "kind": "connection", "id": one.server, "title": one.title, "why": "before" }));
            }
        }
        Ok(removal)
    }

    /// A member as it is here now: its title, and whether it is built in; none when it is gone.
    fn member_now(&self, member: &Member) -> Option<(String, bool)> {
        match member.kind.as_str() {
            "app" => {
                let package = self.host.installed(&member.id)?;
                let built_in = !self.host.origin_of(&member.id).removable();
                Some((package.manifest.title.clone(), built_in))
            }
            _ => self.mcp.title_of(&member.id).map(|title| (title, false)),
        }
    }

    /// Removes the set and its skills; with `apps`, also what it brought that goes (the second button).
    pub async fn remove(&self, id: &str, apps: bool, actor: Option<Actor>) -> Result<Removal, ApiError> {
        let (package, _, _) = self.one(id)?;
        let mut removal = self.removal(id)?;
        let mut gone = Vec::new();
        if apps {
            for item in &removal.goes {
                let (kind, member) =
                    (item["kind"].as_str().unwrap_or_default(), item["id"].as_str().unwrap_or_default());
                let removed = match kind {
                    "app" => self.catalog.remove(member, actor.clone()).await,
                    _ => self.mcp.remove(member, actor.clone()).await,
                };
                match removed {
                    Ok(()) => gone.push(item.clone()),
                    Err(error) => {
                        tracing::warn!(target: "plugins", "set {id}: {kind} {member} stays: {}", error.message)
                    }
                }
            }
        }
        self.catalog.remove(id, actor.clone()).await?;
        forget_members(&self.db, id);
        let button = if apps { "set_and_apps" } else { "set" };
        let more = json!({ "button": button, "skills": removal.skills.len(), "gone": gone });
        note_change(&self.db, id, &package.version(), "removed", actor.as_ref(), more);
        if !apps {
            removal.goes.clear();
        } else {
            removal.goes = gone;
        }
        Ok(removal)
    }

    /// Switches every skill of the set on or off.
    pub fn switch(&self, id: &str, on: bool, actor: Option<Actor>) -> Result<SetView, ApiError> {
        let (package, list, origin) = self.one(id)?;
        let store = self.skills().ok_or_else(|| ApiError::internal("no skills here"))?;
        for name in &list.skills {
            if store.info(name).is_some_and(|skill| skill.on != on) {
                store.switch(name, on).map_err(ApiError::bad_request)?;
            }
        }
        let what = if on { "switched_on" } else { "switched_off" };
        note_change(&self.db, id, &package.version(), what, actor.as_ref(), json!({ "skills": list.skills.len() }));
        Ok(self.view_of(&package, &list, origin))
    }

    /// The panel installed an app or added a connection for this set (the install wizard, «работает с»): the set
    /// brought it. Only what the set names, and only what is here now.
    pub fn brought(&self, id: &str, kind: &str, member: &str, actor: Option<Actor>) -> Result<SetView, ApiError> {
        let (package, list, origin) = self.one(id)?;
        let named = match kind {
            "app" => list.apps.iter().any(|app| app == member) && self.host.installed(member).is_some(),
            "connection" => {
                let card = self.mcp.card_of(member);
                let category = self.mcp.category_of(member);
                // One of its «Свой сервер» offers, added as the set named it: the same address or program.
                let offered = self.mcp.place_of(member).is_some_and(|(url, command, args)| {
                    list.servers.iter().any(|server| match (&server.url, &server.command) {
                        (Some(address), _) => url.as_deref() == Some(address.as_str()),
                        (None, Some(program)) => command.as_deref() == Some(program.as_str()) && args == server.args,
                        (None, None) => false,
                    })
                });
                offered
                    || self.offers(&list).0.iter().any(|works| {
                        card.as_ref().is_some_and(|card| works.cards.contains(card))
                            || category.as_deref() == Some(works.category.as_str())
                    })
            }
            _ => false,
        };
        if !named {
            return Err(ApiError::bad_request(crate::tr!(plugins::set_does_not)));
        }
        note_member(&self.db, id, kind, member)?;
        let more = json!({ "brought": { "kind": kind, "id": member } });
        note_change(&self.db, id, &package.version(), "brought", actor.as_ref(), more);
        Ok(self.view_of(&package, &list, origin))
    }
}

/// «Наборы» for whoever may change the settings (the second removal button: the admin, as apps are theirs):
///
/// - `GET /api/v1/sets` → `{sets: [SetView]}`;
/// - `PUT /api/v1/sets/{id}` `{on}` → the set: every skill of it on or off;
/// - `GET /api/v1/sets/{id}/removal` → what each button takes away and what stays;
/// - `DELETE /api/v1/sets/{id}?apps=true` → what went;
/// - `POST /api/v1/sets/{id}/members` `{kind: app | connection, id}` → the set: it brought that;
/// - `POST /api/v1/sets/import` `{github, plugin?, commit?}` or, for the admin, `{folder}` → a Claude plugin in (§5):
///   `{status: imported, set, notTaken, commit?}` or `{status: choose, plugins, commit?}`;
/// - `POST /api/v1/sets/import/zip?plugin=` with the `.zip` as the body → the same.
pub fn routes<S>() -> axum::Router<S>
where
    S: crate::platform::http::RouteState + crate::platform::http::Provides<Arc<SetsService>>,
{
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/v1/sets", get(list_route))
        .route("/api/v1/sets/{id}", axum::routing::put(switch_route).delete(remove_route))
        .route("/api/v1/sets/{id}/removal", get(removal_route))
        .route("/api/v1/sets/{id}/members", post(member_route))
        .route("/api/v1/sets/import", post(import_route))
        .route(
            "/api/v1/sets/import/zip",
            post(import_zip_route).layer(axum::extract::DefaultBodyLimit::max(import::ARCHIVE_MAX + 1024)),
        )
}

use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::platform::http::{ok, ApiResult, Body, Caller, Uses};
use axum::extract::{Path as UrlPath, Query};

async fn list_route(Uses(sets): Uses<Arc<SetsService>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(json!({ "sets": sets.list() })))
}

async fn switch_route(
    Uses(sets): Uses<Arc<SetsService>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult<SetView> {
    caller.permitted(SETTINGS_EDIT)?;
    let on = body
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| ApiError::field("on", crate::tr!(plugins::on_true_or)))?;
    Ok(ok(sets.switch(&id, on, caller.actor())?))
}

async fn removal_route(
    Uses(sets): Uses<Arc<SetsService>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Removal> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(sets.removal(&id)?))
}

async fn remove_route(
    Uses(sets): Uses<Arc<SetsService>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Removal> {
    let apps = query.get("apps").is_some_and(|value| value == "true" || value == "1");
    let actor = if apps {
        crate::plugins::routes::admin_anywhere(&caller)?
    } else {
        caller.permitted(SETTINGS_EDIT)?;
        caller.actor()
    };
    Ok(ok(sets.remove(&id, apps, actor).await?))
}

async fn member_route(
    Uses(sets): Uses<Arc<SetsService>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult<SetView> {
    caller.permitted(SETTINGS_EDIT)?;
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or_default();
    let member = body.get("id").and_then(Value::as_str).unwrap_or_default();
    Ok(ok(sets.brought(&id, kind, member, caller.actor())?))
}

async fn import_route(Uses(sets): Uses<Arc<SetsService>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let pick = import::Pick { plugin: text("plugin").map(str::to_string), commit: text("commit").map(str::to_string) };
    let (from, actor) = match (text("github"), text("folder")) {
        (Some(link), None) => {
            caller.permitted(SETTINGS_EDIT)?;
            (import::From::GitHub(link.to_string()), caller.actor())
        }
        // A folder of this computer: the admin's.
        (None, Some(folder)) => {
            let actor = crate::plugins::routes::admin(&caller)?;
            (import::From::Folder(std::path::PathBuf::from(folder)), actor)
        }
        _ => return Err(ApiError::bad_request(crate::tr!(plugins::github_link_or))),
    };
    Ok(ok(sets.import(from, pick, actor).await?))
}

async fn import_zip_route(
    Uses(sets): Uses<Arc<SetsService>>,
    caller: Caller,
    Query(query): Query<std::collections::HashMap<String, String>>,
    bytes: axum::body::Bytes,
) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let pick = import::Pick { plugin: query.get("plugin").cloned(), commit: None };
    Ok(ok(sets.import(import::From::Zip(bytes.to_vec()), pick, caller.actor()).await?))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::core::availability::Placement;
    use crate::mcp::mcp_cards::{Card, Source};
    use crate::mcp::mcp_service::tests::{input, setup};
    use crate::plugins::catalog::tests::{fixture, site};
    use crate::plugins::catalog::FeedSource;
    use crate::plugins::install::tests::{archive, vgp, Item};

    const SET: &str = "p-5e7000000001";
    const SKILL: &str = "---\nname: call-prep\ndescription: Prepare a sales call\n---\n\n\
Find the account in ~~CRM and the last notes in ~~notes. Never in ~~chat.\n";

    fn set_manifest() -> Value {
        json!({
            "schema": 1, "kind": "set", "id": SET, "version": "1.0.0", "title": "Продажи", "api": "^1",
            "runs": ["pc", "station", "stationServer"], "license": "Apache-2.0",
            "set": {
                "skills": ["call-prep"], "apps": ["arthur", "bublik"],
                "worksWith": [{ "category": "notes", "cards": ["p-0123456789ab"] }],
                "connectors": [
                    { "placeholder": "~~CRM", "category": "sales" },
                    { "placeholder": "~~notes", "category": "notes" },
                    { "placeholder": "~~calendar", "category": "calendar" }
                ],
                "servers": [{ "name": "deals", "url": "http://127.0.0.1:9/deals" }]
            }
        })
    }

    fn set_archive(manifest: &Value) -> Vec<u8> {
        let text = manifest.to_string();
        archive(&[
            Item::File("manifest.json", text.as_bytes()),
            Item::Dir("skills/"),
            Item::Dir("skills/call-prep/"),
            Item::File("skills/call-prep/SKILL.md", SKILL.as_bytes()),
        ])
    }

    fn character(id: &str) -> (Value, Vec<u8>) {
        let manifest = crate::plugins::install::tests::character_manifest(id, "1.0.0");
        let mut entry = crate::plugins::catalog::tests::arthur("1.0.0");
        entry["id"] = json!(id);
        (entry, vgp(&manifest))
    }

    #[test]
    fn a_set_is_text_only_and_lists_its_skills_as_its_folder_has_them() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write("manifest.json", &set_manifest().to_string());
        write("skills/call-prep/SKILL.md", SKILL);
        write("CONNECTORS.md", "| ~~CRM | HubSpot |");
        assert_eq!(check(dir.path()).unwrap().skills, ["call-prep"]);
        write("skills/call-prep/run.py", "print(1)");
        assert!(check(dir.path()).unwrap_err().contains("text only"));
        std::fs::remove_file(dir.path().join("skills/call-prep/run.py")).unwrap();
        write("hooks/hooks.json", "{}");
        assert!(check(dir.path()).unwrap_err().contains("no hooks"));
        std::fs::remove_dir_all(dir.path().join("hooks")).unwrap();
        write("skills/other/SKILL.md", "---\nname: other\ndescription: Another\n---\n\nText.\n");
        assert!(check(dir.path()).unwrap_err().contains("set.skills names"));
        let mut odd = set_manifest()["set"].clone();
        odd["connectors"][0]["category"] = json!("crm");
        assert!(SetList::read(&odd).is_err(), "a category of the list only");
    }

    #[tokio::test]
    async fn a_set_installs_its_skills_tells_them_the_homes_connections_and_its_two_removals_take_what_they_should() {
        let site = site().await;
        let manifest = set_manifest();
        let mut entry = manifest.clone();
        entry["description"] = json!("Звонки и сделки");
        site.publish(&[(entry, set_archive(&manifest)), character("arthur"), character("bublik")]);
        let fx = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let s = setup();
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let store = SkillStore::new(Some(dir.path().join("skills")), || None);
        let host = Arc::downgrade(&fx.host);
        store.set_catalog(move || host.upgrade().map(|host| host.skill_folders()).unwrap_or_default());
        let mcp = Arc::downgrade(&s.mcp);
        store.set_connected(move || mcp.upgrade().map(|mcp| mcp.connected()).unwrap_or_default());
        let sets = SetsService::new(db.clone(), fx.host.clone(), fx.catalog.clone(), s.mcp.clone());
        sets.set_skills(&store);

        // An app named by the set, there before it.
        fx.catalog.install("bublik", None, false, None).await.unwrap();
        fx.catalog.install(SET, None, false, None).await.unwrap();
        let skill = store.info("call-prep").expect("the set's skill");
        assert_eq!((skill.set.as_deref(), skill.on), (Some(SET), true));
        let read = store.opened("call-prep", None).unwrap();
        assert!(read.contains("- `~~CRM`: nothing connected yet"), "{read}");
        assert!(!read.contains("~~calendar`"), "only the words the skill uses");

        // A connection of the set's category, agents allowed: the block names it with its tools.
        let notes = json!({ "id": "p-0123456789ab", "version": "1.0.0", "title": "Заметки", "description": "Заметки",
            "connection": { "transport": "http", "url": "http://127.0.0.1:9/mcp", "category": "notes" } });
        let card = Card::read(&notes, Source::Main { signed: true }).unwrap();
        s.mcp.set_catalog_cards(Arc::new(move || vec![card.clone()]));
        let added = s.mcp.add(&input(json!({ "preset": "p-0123456789ab", "agents": true })), None).unwrap();
        let read = store.opened("call-prep", None).unwrap();
        assert!(read.contains(&format!("- `~~notes`: Заметки (tools `{}_*`)", added.id)), "{read}");
        // Another of that kind, without «Агенту можно»: the person sees it connected, the block does not name it.
        let quiet = s.mcp.add(&input(json!({ "preset": "p-0123456789ab", "title": "Дневник", "agents": false })), None);
        let quiet = quiet.unwrap();
        let read = store.opened("call-prep", None).unwrap();
        assert!(!read.contains("Дневник"), "{read}");
        // The set's own server, added from its «Свой сервер» offer; and one it does not name.
        let deals =
            json!({ "title": "Сделки", "transport": "http", "url": "http://127.0.0.1:9/deals", "enabled": false });
        let deals = s.mcp.add(&input(deals), None).unwrap();
        let other =
            json!({ "title": "Чужой", "transport": "http", "url": "http://127.0.0.1:9/other", "enabled": false });
        let other = s.mcp.add(&input(other), None).unwrap();

        // The panel installs the set's apps once each and says the set brought them.
        fx.catalog.install("arthur", None, false, None).await.unwrap();
        sets.brought(SET, "app", "arthur", None).unwrap();
        sets.brought(SET, "connection", &added.id, None).unwrap();
        sets.brought(SET, "connection", &deals.id, None).unwrap();
        assert!(sets.brought(SET, "app", "nobody", None).is_err(), "only what the set names");
        assert!(sets.brought(SET, "connection", &other.id, None).is_err(), "nor a server it does not offer");
        let view = &sets.list()[0];
        assert!(view.brought && view.on);
        let connected = &view.works_with[0].connected;
        assert_eq!(
            connected
                .iter()
                .map(|one| (one["title"].as_str().unwrap(), one["agents"] == json!(true)))
                .collect::<Vec<_>>(),
            [("Заметки", true), ("Дневник", false)]
        );

        let removal = sets.removal(SET).unwrap();
        let ids =
            |items: &[Value]| items.iter().map(|item| item["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&removal.goes), ["arthur".to_string(), added.id.clone(), deals.id.clone()]);
        assert_eq!(ids(&removal.stays), ["bublik".to_string(), quiet.id.clone()]);
        assert!(removal.stays.iter().all(|item| item["why"] == json!("before")), "{:?}", removal.stays);

        // Its skills switch together.
        assert!(!sets.switch(SET, false, None).unwrap().on);
        assert!(!store.info("call-prep").unwrap().on);

        sets.remove(SET, true, None).await.unwrap();
        assert!(store.info("call-prep").is_none(), "its skills went with it");
        assert!(fx.host.installed("arthur").is_none() && fx.host.installed("bublik").is_some());
        assert!(s.mcp.title_of(&added.id).is_none(), "the connection it brought went too");
        assert!(s.mcp.title_of(&deals.id).is_none() && s.mcp.title_of(&quiet.id).is_some());
        assert!(sets.list().is_empty());
        s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn an_offer_whose_service_has_a_card_by_now_is_that_card() {
        let site = site().await;
        let manifest = set_manifest();
        site.publish(&[(manifest.clone(), set_archive(&manifest)), character("arthur"), character("bublik")]);
        let fx = fixture(FeedSource::Url(site.url.clone()), Placement::Pc);
        let s = setup();
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let sets = SetsService::new(db, fx.host.clone(), fx.catalog.clone(), s.mcp.clone());
        fx.catalog.install(SET, None, false, None).await.unwrap();
        let view = &sets.list()[0];
        assert_eq!((view.servers.len(), view.works_with.len()), (1, 1), "no card for it: the person's own server");

        // The same address, written with a slash at its end.
        let deals = json!({ "id": "p-0123456789cd", "version": "1.0.0", "title": "Сделки", "description": "Сделки",
            "connection": { "transport": "http", "url": "http://127.0.0.1:9/deals/", "category": "sales" } });
        let card = Card::read(&deals, Source::Main { signed: true }).unwrap();
        s.mcp.set_catalog_cards(Arc::new(move || vec![card.clone()]));
        let view = &sets.list()[0];
        assert!(view.servers.is_empty(), "{:?}", view.servers);
        let works: Vec<_> =
            view.works_with.iter().map(|works| (works.category.as_str(), works.cards.clone())).collect();
        assert_eq!(
            works,
            [("notes", vec!["p-0123456789ab".to_string()]), ("sales", vec!["p-0123456789cd".to_string()])]
        );
        let added = s.mcp.add(&input(json!({ "preset": "p-0123456789cd" })), None).unwrap();
        assert!(sets.brought(SET, "connection", &added.id, None).unwrap().brought);
        assert_eq!(sets.removal(SET).unwrap().goes[0]["id"], json!(added.id));
        s.mcp.shutdown().await;
    }

    // Claude plugins in (§5).

    fn write_all(dir: &std::path::Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    fn zip_of(files: &[(String, String)]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (path, text) in files {
            zip.start_file(path.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    const PLUGIN_JSON: &str = r#"{"name":"sales","version":"2.1.0","author":{"name":"Anthropic"},
        "description":"Sales skills that work with the tools your team already uses - your CRM, email and chat."}"#;
    const CALL_PREP: &str = "---\nname: call-prep\ndescription: Prepare for a sales call - account context, attendees \
and an agenda. Use when the user says \"prep me for my call\".\n---\n\n# Call Prep\n\nRead the account in ~~CRM and \
the notes in ~~knowledge base.\n";

    /// A plugin as Anthropic's sales plugin is laid out, with what a set does not take.
    fn sales_plugin() -> Vec<(&'static str, &'static str)> {
        vec![
            (".claude-plugin/plugin.json", PLUGIN_JSON),
            ("skills/call-prep/SKILL.md", CALL_PREP),
            ("skills/call-prep/references/agenda.md", "An agenda."),
            ("skills/call-prep/scripts/score.py", "print(1)"),
            ("skills/dashboard.html", "<html></html>"),
            (
                "commands/brainstorm.md",
                "---\ndescription: Brainstorm a product idea, problem space, or strategic question with a sharp \
thinking partner\nargument-hint: \"<topic>\"\n---\n\n# /brainstorm\n\nThink it through with the person.\n",
            ),
            ("hooks/hooks.json", "{}"),
            ("agents/reviewer.md", "An agent."),
            ("CLAUDE.md", "Notes."),
            (".github/workflows/ci.yml", "on: push"),
            (
                "CONNECTORS.md",
                "| Category | Placeholder |\n|---|---|\n| CRM | `~~CRM` | HubSpot |\n| Docs | `~~knowledge base` | \
Notion |\n| Chat | `~~chat` | Slack |\n",
            ),
            (
                ".mcp.json",
                r#"{"mcpServers":{
                    "notion":{"type":"http","url":"https://mcp.notion.com/mcp/"},
                    "todoist":{"type":"http","url":"https://example.com/todoist"},
                    "microsoft-365":{"type":"http","url":"https://microsoft365.mcp.claude.com/mcp"},
                    "zoom":{"type":"http","url":"https://zoom.mcp.claude.com/mcp"},
                    "gong":{"type":"http","url":"https://mcp.gong.io/mcp","oauth":{"clientId":"theirs","callbackPort":3118}},
                    "local-files":{"command":"npx","args":["-y","files-mcp"],"env":{"TOKEN":"secret"}},
                    "gmail":{"type":"http","url":""}
                }}"#,
            ),
            ("LICENSE", "                                 Apache License\n                           Version 2.0\n"),
            ("README.md", "# Sales"),
        ]
    }

    struct Home {
        _fx: crate::plugins::catalog::tests::Fixture,
        host: Arc<PluginHost>,
        s: crate::mcp::mcp_service::tests::Setup,
        store: Arc<SkillStore>,
        sets: Arc<SetsService>,
        _dir: tempfile::TempDir,
    }

    fn home() -> Home {
        let fx = fixture(FeedSource::Off, Placement::Pc);
        let s = setup();
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let store = SkillStore::new(Some(dir.path().join("skills")), || None);
        let host = Arc::downgrade(&fx.host);
        store.set_catalog(move || host.upgrade().map(|host| host.skill_folders()).unwrap_or_default());
        let sets = SetsService::new(db, fx.host.clone(), fx.catalog.clone(), s.mcp.clone());
        sets.set_skills(&store);
        // The hub as it runs: Home Assistant built in, the other cards of the main feed.
        s.mcp.set_catalog_cards(Arc::new(crate::mcp::mcp_cards::feed_for_tests));
        Home { host: fx.host.clone(), _fx: fx, s, store, sets, _dir: dir }
    }

    /// A set made for the catalog (`duowave set-from-plugin`, §5): only a plugin whose licence lets anyone pass it on,
    /// and its NOTICE says where it came from and what DuoWave changed, after the plugin's own.
    #[test]
    fn a_catalog_set_from_a_plugin_keeps_its_licence_and_says_what_changed() {
        let plugin = tempfile::tempdir().unwrap();
        let unlicensed: Vec<_> = sales_plugin().into_iter().filter(|(path, _)| *path != "LICENSE").collect();
        write_all(plugin.path(), &unlicensed);
        let out = tempfile::tempdir().unwrap();
        let cards = crate::mcp::mcp_cards::with_feed_for_tests();
        let source = json!({ "from": "github", "repo": "anthropics/knowledge-work-plugins", "path": "sales",
            "commit": "f25a35d97b8f776bae5361a19172c4d23b7694d6" });
        let id = "p-0123456789ab";
        let refused = import::set_folder(plugin.path(), &out.path().join("a"), id, &cards, source.clone()).unwrap_err();
        assert!(refused.contains("licence"), "{refused}");
        assert!(!out.path().join("a").exists());

        write_all(
            plugin.path(),
            &[("LICENSE", "Apache License\nVersion 2.0, January 2004\n"), ("NOTICE", "Their notice.\n")],
        );
        import::set_folder(plugin.path(), &out.path().join("b"), id, &cards, source).unwrap();
        let set = out.path().join("b");
        let manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(set.join("manifest.json")).unwrap()).unwrap();
        assert_eq!((manifest["license"].as_str(), manifest["api"].as_str()), (Some("Apache-2.0"), Some("^1")));
        let notice = std::fs::read_to_string(set.join("NOTICE")).unwrap();
        assert!(notice.starts_with("Their notice.\n\nThis set is made from the Claude plugin"), "{notice}");
        let place =
            "https://github.com/anthropics/knowledge-work-plugins/tree/f25a35d97b8f776bae5361a19172c4d23b7694d6/sales";
        assert!(notice.contains(place) && notice.contains("by Anthropic") && notice.contains("DuoWave changed it"));
        assert!(check(&set).is_ok(), "the catalog's check takes it");
    }

    #[tokio::test]
    async fn a_claude_plugin_comes_in_as_a_persons_set_with_its_skills_cards_and_offers_and_without_its_code() {
        let home = home();
        let plugin = tempfile::tempdir().unwrap();
        write_all(plugin.path(), &sales_plugin());
        let answer = home.sets.import(import::From::Folder(plugin.path().into()), import::Pick::default(), None).await;
        let answer = answer.unwrap();
        assert_eq!(answer["status"], json!("imported"));
        let set = &answer["set"];
        let id = set["id"].as_str().unwrap().to_string();
        assert!(crate::plugins::manifest::random_id(&id), "{id}");
        assert_eq!(
            (set["title"].as_str(), set["version"].as_str(), set["source"].as_str()),
            (Some("Sales"), Some("2.1.0"), Some("person"))
        );
        let names: Vec<&str> =
            set["skills"].as_array().unwrap().iter().map(|skill| skill["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["call-prep", "brainstorm"]);

        // The descriptions fit the store; the whole one opens the text.
        assert_eq!(home.store.info("call-prep").unwrap().description, "Prepare for a sales call");
        let brainstorm = home.store.info("brainstorm").unwrap().description;
        assert_eq!(brainstorm, "Brainstorm a product idea, problem space, or strategic…");
        let read = home.store.opened("call-prep", None).unwrap();
        assert!(read.contains("**When to use:** Prepare for a sales call - account context"), "{read}");
        let files = home.store.files("call-prep").unwrap();
        assert!(files.iter().any(|(path, _)| path == "references/agenda.md"));
        assert!(!files.iter().any(|(path, _)| path.ends_with(".py")));

        // Its servers: cards by address and by name, offers for the rest, nothing of Claude's or of a sign-in.
        let works: Vec<(String, Vec<String>)> = set["worksWith"]
            .as_array()
            .unwrap()
            .iter()
            .map(|works| {
                (
                    works["category"].as_str().unwrap().to_string(),
                    serde_json::from_value(works["cards"].clone()).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            works,
            [
                ("sales".to_string(), vec![]),
                ("notes".to_string(), vec!["p-1619444c0c30".to_string()]),
                ("chat".to_string(), vec![]),
                // Claude's own Microsoft 365 server: DuoWave's, inside the hub, stands in for it.
                ("mail".to_string(), vec!["p-c81017585685".to_string()]),
                ("tasks".to_string(), vec!["p-979a0882c6ce".to_string()]),
            ]
        );
        assert_eq!(
            set["servers"],
            json!([{ "name": "gong", "url": "https://mcp.gong.io/mcp" },
                   { "name": "local-files", "command": "npx", "args": ["-y", "files-mcp"] }])
        );
        let not_taken: Vec<&str> =
            answer["notTaken"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
        for line in ["skills/call-prep/scripts/score.py", "skills/dashboard.html", "hooks/", "agents/", "CLAUDE.md"] {
            assert!(not_taken.contains(&line), "{line}: {not_taken:?}");
        }
        assert!(not_taken.iter().any(|line| line.contains("zoom (Claude's own server)")), "{not_taken:?}");
        assert!(!not_taken.iter().any(|line| line.contains("microsoft-365")), "DuoWave's card took it");
        assert!(!not_taken.iter().any(|line| line.starts_with(".github")));
        let manifest = std::fs::read_to_string(home.host.installed(&id).unwrap().dir.join("manifest.json")).unwrap();
        assert!(!manifest.contains("theirs") && !manifest.contains("secret"), "no sign-in detail is kept");
        assert!(manifest.contains("Apache-2.0"));
        assert_eq!(set["imported"]["from"], json!("folder"));

        // The same plugin again: the same set, updated.
        let again = home.sets.import(import::From::Folder(plugin.path().into()), import::Pick::default(), None).await;
        assert_eq!(again.unwrap()["set"]["id"], json!(id));
        assert_eq!(home.sets.list().len(), 1);
        assert_eq!(home.store.info("call-prep").unwrap().set.as_deref(), Some(id.as_str()));
        home.s.mcp.shutdown().await;
    }

    #[tokio::test]
    async fn a_marketplace_asks_which_plugin_and_a_github_link_is_read_at_one_commit() {
        let home = home();
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let top = format!("kwp-{commit}");
        let market = r#"{"name":"kwp","plugins":[
            {"name":"sales","displayName":"Sales","source":"./sales","description":"Sales skills."},
            {"name":"noibu","source":{"source":"git-subdir","url":"https://github.com/Noibu/ai-plugin.git","path":"src",
             "sha":"9fa2eddc3a86937b7956dedfaab32fac6cabf868"}}]}"#;
        let mut files = vec![(format!("{top}/.claude-plugin/marketplace.json"), market.to_string())];
        files.extend(sales_plugin().into_iter().map(|(path, text)| (format!("{top}/sales/{path}"), text.to_string())));
        let archive = zip_of(&files);

        let pick = |plugin: Option<&str>| import::Pick { plugin: plugin.map(str::to_string), commit: None };
        let list = home.sets.import(import::From::Zip(archive.clone()), pick(None), None).await.unwrap();
        assert_eq!(list["status"], json!("choose"));
        assert_eq!(list["plugins"][0]["name"], json!("sales"));
        assert_eq!(
            list["plugins"][1]["link"],
            json!("https://github.com/Noibu/ai-plugin/tree/9fa2eddc3a86937b7956dedfaab32fac6cabf868/src")
        );
        let elsewhere = home.sets.import(import::From::Zip(archive.clone()), pick(Some("noibu")), None).await;
        assert!(elsewhere.unwrap_err().message.contains("https://github.com/Noibu/ai-plugin"));
        let set = home.sets.import(import::From::Zip(archive.clone()), pick(Some("sales")), None).await.unwrap();
        assert_eq!(
            (set["set"]["title"].as_str(), set["set"]["imported"]["from"].as_str()),
            (Some("Sales"), Some("zip"))
        );

        // From GitHub: the branch's commit, then that commit's archive; the commit is kept.
        let served = archive.clone();
        let router = axum::Router::new()
            .route("/repos/o/kwp/commits/main", axum::routing::get(move || async move { commit }))
            .route(
                &format!("/o/kwp/zip/{commit}"),
                axum::routing::get(move || {
                    let served = served.clone();
                    async move { served }
                }),
            );
        let base = crate::mcp::fixtures::spawn(router).await;
        home.sets.set_github(import::GitHub { api: base.clone(), archives: base });
        let link = "https://github.com/o/kwp/tree/main/sales".to_string();
        let got = home.sets.import(import::From::GitHub(link), pick(None), None).await.unwrap();
        assert_eq!(got["commit"], json!(commit));
        let imported = &got["set"]["imported"];
        assert_eq!((imported["repo"].as_str(), imported["path"].as_str()), (Some("o/kwp"), Some("sales")));
        assert_eq!(home.sets.list().len(), 2, "a GitHub plugin is another source than a .zip's");
        let wrong = home.sets.import(import::From::GitHub("https://gitlab.com/o/kwp".into()), pick(None), None).await;
        assert_eq!(wrong.unwrap_err().status, axum::http::StatusCode::BAD_REQUEST);
        home.s.mcp.shutdown().await;
    }
}
