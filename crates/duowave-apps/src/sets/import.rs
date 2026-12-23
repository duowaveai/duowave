//! Claude plugins in (docs/plans/connections.md, §5): a plugin made for Claude becomes a set a person added. It comes
//! from a folder (a computer hub), a `.zip`, or a public GitHub repository, whose archive of one commit is read and
//! whose commit is kept.
//!
//! - `.claude-plugin/plugin.json` gives the title, description, version and author. A marketplace's list
//!   (`.claude-plugin/marketplace.json`) is answered with its plugins, and the person picks one.
//! - `skills/*` and `commands/*.md` become skills, text only. A description longer than the skill store's is cut to
//!   its first clause, and the whole one opens the skill's text as «When to use».
//! - `.mcp.json` servers become the cards they match: by address, or a DuoWave card by the server's name. Another
//!   server is a «Свой сервер» offer the person sees and adds or not; a program only on a computer. Claude's own
//!   servers and every sign-in detail (`oauth`, `headers`, `env`) are not taken.
//! - `CONNECTORS.md` gives the `~~` words, each mapped to one of our categories.
//! - Hooks, agents, scripts and anything else are not taken, and the answer lists them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::{Connector, OwnServer, SetList, WorksWith, MAX_CARDS, MAX_CONNECTORS, MAX_SERVERS, MAX_WORKS_WITH, SKILLS};
use crate::agent_skills::{self, DESCRIPTION_MAX, SKILL_MD};
use crate::mcp::mcp_cards::{Card, Cards};
use crate::platform::http::ApiError;

/// GitHub's API, where a link's branch becomes its commit.
pub const GITHUB_API: &str = "https://api.github.com";
/// GitHub's archives of one commit.
pub const GITHUB_ARCHIVES: &str = "https://codeload.github.com";
/// The largest archive read on a computer.
pub const ARCHIVE_MAX: usize = 32 * 1024 * 1024;
/// The station has little memory: a smaller archive.
const ARCHIVE_MAX_STATION: usize = 8 * 1024 * 1024;
const NAMES_MAX: usize = 20_000;
const FILES_MAX: usize = 1_500;
const BYTES_MAX: usize = 16 * 1024 * 1024;
const FILE_MAX: u64 = 1024 * 1024;
const NOT_TAKEN_MAX: usize = 50;
/// A set's description, cut at a clause.
const DESCRIPTION: usize = 300;
const PLUGIN_JSON: &str = ".claude-plugin/plugin.json";
const MARKETPLACE_JSON: &str = ".claude-plugin/marketplace.json";

/// Where a plugin comes from.
pub enum From {
    /// A folder on this computer.
    Folder(PathBuf),
    /// A `.zip` the person gave.
    Zip(Vec<u8>),
    /// A link to a public GitHub repository, or to a folder of it (`/tree/<branch or commit>/<path>`).
    GitHub(String),
}

impl From {
    fn name(&self) -> &'static str {
        match self {
            From::Folder(_) => "folder",
            From::Zip(_) => "zip",
            From::GitHub(_) => "github",
        }
    }
}

/// What the person asked for beside the place: one plugin of a list, at the commit the list was read at.
#[derive(Debug, Clone, Default)]
pub struct Pick {
    pub plugin: Option<String>,
    pub commit: Option<String>,
}

/// The GitHub addresses: GitHub's own, or a test's.
#[derive(Debug, Clone)]
pub struct GitHub {
    pub api: String,
    pub archives: String,
}

impl Default for GitHub {
    fn default() -> GitHub {
        GitHub { api: GITHUB_API.into(), archives: GITHUB_ARCHIVES.into() }
    }
}

/// A GitHub link: the repository, a branch or commit, and a folder in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub owner: String,
    pub repo: String,
    pub reference: Option<String>,
    pub path: String,
}

/// `https://github.com/<owner>/<repo>` or `…/tree/<branch or commit>/<folder>`; none for any other address.
pub fn link_of(link: &str) -> Option<Link> {
    let url = reqwest::Url::parse(link.trim()).ok()?;
    if url.scheme() != "https" || url.host_str() != Some("github.com") || url.query().is_some() {
        return None;
    }
    let parts: Vec<&str> = url.path_segments()?.filter(|part| !part.is_empty()).collect();
    let owner = *parts.first()?;
    let repo = parts.get(1)?.trim_end_matches(".git");
    let plain = |part: &str, max: usize| {
        !part.is_empty()
            && part.len() <= max
            && !part.starts_with('.')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if !plain(owner, 100) || !plain(repo, 100) {
        return None;
    }
    let (reference, path) = match parts.get(2) {
        None => (None, String::new()),
        Some(&"tree") => {
            let reference = parts.get(3)?;
            let path = &parts[4..];
            if !plain(reference, 100) || !path.iter().all(|part| plain(part, 100)) {
                return None;
            }
            (Some(reference.to_string()), path.join("/"))
        }
        Some(_) => return None,
    };
    Some(Link { owner: owner.into(), repo: repo.into(), reference, path })
}

fn commit_like(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// The commit a link's branch is at now, from GitHub's API.
async fn commit_of(client: &reqwest::Client, github: &GitHub, link: &Link) -> Result<String, ApiError> {
    let reference = link.reference.as_deref().unwrap_or("HEAD");
    let url = format!("{}/repos/{}/{}/commits/{reference}", github.api, link.owner, link.repo);
    let answer = client.get(url).header("Accept", "application/vnd.github.sha").send().await;
    let answer = answer.map_err(|_| ApiError::bad_gateway(crate::tr!(plugins::github_did_not)))?;
    if matches!(answer.status().as_u16(), 404 | 422) {
        return Err(ApiError::not_found(crate::tr!(plugins::github_did_not_find)));
    }
    if !answer.status().is_success() {
        return Err(ApiError::bad_gateway(crate::tr!(plugins::github_did_not)));
    }
    let text = answer.text().await.unwrap_or_default();
    let commit = text.trim().to_ascii_lowercase();
    if !commit_like(&commit) {
        return Err(ApiError::bad_gateway(crate::tr!(plugins::github_did_not)));
    }
    Ok(commit)
}

/// The archive of one commit, at most `max` bytes.
async fn archive_of(
    client: &reqwest::Client,
    github: &GitHub,
    link: &Link,
    commit: &str,
    max: usize,
) -> Result<Vec<u8>, ApiError> {
    let url = format!("{}/{}/{}/zip/{commit}", github.archives, link.owner, link.repo);
    let unreachable = || ApiError::bad_gateway(crate::tr!(plugins::github_did_not));
    let mut answer = client.get(url).send().await.map_err(|_| unreachable())?;
    if !answer.status().is_success() {
        return Err(unreachable());
    }
    let too_big = || ApiError::bad_request(crate::tr!(plugins::archive_is_larger_than, max = max / (1024 * 1024)));
    if answer.content_length().is_some_and(|length| length > max as u64) {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(|_| unreachable())? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > max {
            return Err(too_big());
        }
    }
    Ok(bytes)
}

/// A plugin's place as read: the names of its files and a way to read each.
enum Place {
    Zip { archive: zip::ZipArchive<Cursor<Vec<u8>>>, names: BTreeMap<String, usize> },
    Folder { dir: PathBuf, names: BTreeSet<String> },
}

impl Place {
    fn zip(bytes: Vec<u8>) -> Result<Place, String> {
        let unreadable = || crate::tr!(plugins::archive_does_not);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| unreadable())?;
        let mut names = BTreeMap::new();
        for index in 0..archive.len() {
            let Ok(entry) = archive.by_index_raw(index) else { continue };
            if !entry.is_file() || entry.is_symlink() {
                continue;
            }
            let Some(path) = entry.enclosed_name() else { continue };
            let Some(path) = path.to_str().map(|path| path.replace('\\', "/")) else { continue };
            if names.len() >= NAMES_MAX {
                return Err(crate::tr!(plugins::archive_has_more_than, max = NAMES_MAX));
            }
            names.insert(path, index);
        }
        Ok(Place::Zip { archive, names })
    }

    fn folder(dir: &Path) -> Result<Place, String> {
        if !dir.is_absolute() || !dir.is_dir() {
            return Err(crate::tr!(plugins::there_is_no_such_folder));
        }
        let mut names = BTreeSet::new();
        walk(dir, dir, &mut names)?;
        Ok(Place::Folder { dir: dir.to_path_buf(), names })
    }

    fn names(&self) -> Vec<&str> {
        match self {
            Place::Zip { names, .. } => names.keys().map(String::as_str).collect(),
            Place::Folder { names, .. } => names.iter().map(String::as_str).collect(),
        }
    }

    fn has(&self, name: &str) -> bool {
        match self {
            Place::Zip { names, .. } => names.contains_key(name),
            Place::Folder { names, .. } => names.contains(name),
        }
    }

    /// A file, at most 1 MB.
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        let read = match self {
            Place::Zip { archive, names } => {
                let index = *names.get(name).ok_or_else(|| format!("{name}: no such file"))?;
                let entry = archive.by_index(index).map_err(|error| error.to_string())?;
                entry.take(FILE_MAX + 1).read_to_end(&mut data)
            }
            Place::Folder { dir, .. } => {
                let file = std::fs::File::open(dir.join(name)).map_err(|error| error.to_string())?;
                file.take(FILE_MAX + 1).read_to_end(&mut data)
            }
        };
        read.map_err(|error| error.to_string())?;
        if data.len() as u64 > FILE_MAX {
            return Err(format!("{name}: bigger than 1 MB"));
        }
        Ok(data)
    }
}

/// A folder's files, without links, `.git` and `node_modules`.
fn walk(root: &Path, dir: &Path, names: &mut BTreeSet<String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|error| error.to_string())?.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let path = entry.path();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if name != ".git" && name != "node_modules" {
                walk(root, &path, names)?;
            }
        } else if kind.is_file() {
            if names.len() >= NAMES_MAX {
                return Err(crate::tr!(plugins::folder_has_more, max = NAMES_MAX));
            }
            if let Some(relative) = path.strip_prefix(root).ok().and_then(Path::to_str) {
                names.insert(relative.replace('\\', "/"));
            }
        }
    }
    Ok(())
}

/// Where a plugin is in its place: its folder (`""` or `a/b/`), or a marketplace's.
#[derive(Debug, PartialEq, Eq)]
enum Root {
    Plugin(String),
    Market(String),
}

/// The shallowest plugin or marketplace at or under `under`; a marketplace above its plugins wins.
fn root_of(names: &[&str], under: &str) -> Option<Root> {
    let depth = |prefix: &str| prefix.matches('/').count();
    let shallowest = |suffix: &str| {
        names
            .iter()
            .filter_map(|name| name.strip_suffix(suffix))
            .filter(|prefix| prefix.starts_with(under) && (prefix.is_empty() || prefix.ends_with('/')))
            .min_by_key(|prefix| depth(prefix))
            .map(str::to_string)
    };
    match (shallowest(PLUGIN_JSON), shallowest(MARKETPLACE_JSON)) {
        (Some(plugin), Some(market)) if depth(&market) < depth(&plugin) => Some(Root::Market(market)),
        (Some(plugin), _) => Some(Root::Plugin(plugin)),
        (None, Some(market)) => Some(Root::Market(market)),
        (None, None) => None,
    }
}

/// One plugin of a marketplace's list: in this place (`path`), or in another repository (`link`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    name: String,
    title: String,
    description: Option<String>,
    path: Option<String>,
    link: Option<String>,
}

impl Choice {
    fn view(&self) -> Value {
        let mut view = json!({ "name": self.name, "title": self.title });
        if let Some(description) = &self.description {
            view["description"] = json!(description);
        }
        if let Some(link) = &self.link {
            view["link"] = json!(link);
        }
        view
    }
}

/// A marketplace's plugins: those of this place, and those in another GitHub repository with their link.
fn market(place: &mut Place, prefix: &str) -> Result<Vec<Choice>, String> {
    let text = place.read(&format!("{prefix}{MARKETPLACE_JSON}"))?;
    let value: Value = serde_json::from_slice(&text).map_err(|error| format!("marketplace.json: {error}"))?;
    let mut choices = Vec::new();
    for plugin in value.get("plugins").and_then(Value::as_array).into_iter().flatten().take(200) {
        let Some(name) = plugin.get("name").and_then(Value::as_str).filter(|name| line(name, 64)) else { continue };
        let title = plugin.get("displayName").and_then(Value::as_str).filter(|title| line(title, 80)).unwrap_or(name);
        let description = plugin.get("description").and_then(Value::as_str).map(|text| short(text, 200));
        let (path, link) = match plugin.get("source") {
            Some(Value::String(source)) => {
                let folder = source.trim().trim_start_matches("./").trim_end_matches('/');
                let fits = folder.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
                if !fits {
                    continue;
                }
                (Some(format!("{prefix}{folder}/")), None)
            }
            Some(Value::Object(source)) => match elsewhere(source) {
                Some(link) => (None, Some(link)),
                None => continue,
            },
            _ => continue,
        };
        choices.push(Choice {
            name: name.to_string(),
            title: title.to_string(),
            description: description.filter(|text| !text.is_empty()),
            path,
            link,
        });
    }
    Ok(choices)
}

/// A marketplace's plugin kept in another GitHub repository, as a link this importer reads.
fn elsewhere(source: &serde_json::Map<String, Value>) -> Option<String> {
    let text = |key: &str| source.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let repo = match (text("repo"), text("url")) {
        (Some(repo), _) => repo.to_string(),
        (None, Some(url)) => {
            let rest = url.strip_prefix("https://github.com/")?;
            rest.trim_end_matches('/').trim_end_matches(".git").to_string()
        }
        _ => return None,
    };
    let reference = text("sha").or_else(|| text("ref"));
    let mut link = format!("https://github.com/{repo}");
    match (reference, text("path")) {
        (Some(reference), Some(path)) => link.push_str(&format!("/tree/{reference}/{}", path.trim_matches('/'))),
        (Some(reference), None) => link.push_str(&format!("/tree/{reference}")),
        (None, Some(path)) => link.push_str(&format!("/tree/HEAD/{}", path.trim_matches('/'))),
        (None, None) => {}
    }
    link_of(&link).map(|_| link)
}

/// The files the set may take from a plugin's folder, by their path in it; the rest is listed as not taken.
fn wanted(path: &str) -> bool {
    path == PLUGIN_JSON
        || path == ".mcp.json"
        || path.starts_with("skills/")
        || path.starts_with("commands/")
        || (!path.contains('/') && super::TOP.contains(&path) && path != "manifest.json")
}

/// A plugin's files, read below its folder, and what is not taken.
fn collect(place: &mut Place, prefix: &str, not_taken: &mut NotTaken) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let names: Vec<String> = place
        .names()
        .into_iter()
        .filter_map(|name| name.strip_prefix(prefix))
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    let mut files = BTreeMap::new();
    let mut bytes = 0;
    for path in names {
        if !wanted(&path) {
            not_taken.outside(&path);
            continue;
        }
        if files.len() >= FILES_MAX {
            return Err(crate::tr!(plugins::plugin_has_more, max = FILES_MAX));
        }
        match place.read(&format!("{prefix}{path}")) {
            Ok(data) => {
                bytes += data.len();
                if bytes > BYTES_MAX {
                    return Err(crate::tr!(plugins::plugin_is_larger, max = BYTES_MAX / (1024 * 1024)));
                }
                files.insert(path, data);
            }
            Err(_) => not_taken.push(format!("{path} (bigger than 1 MB)")),
        }
    }
    Ok(files)
}

/// What a plugin had that the set does not take: the answer lists it, as the plan asks.
#[derive(Debug, Default)]
pub struct NotTaken(Vec<String>);

impl NotTaken {
    fn push(&mut self, line: String) {
        if !self.0.contains(&line) {
            self.0.push(line);
        }
    }

    /// A file outside what a set takes: its top folder (`hooks/`) or the file; hidden ones (`.github/`) quietly.
    fn outside(&mut self, path: &str) {
        if path.starts_with('.') {
            return;
        }
        match path.split_once('/') {
            Some((top, _)) => self.push(format!("{top}/")),
            None => self.push(path.to_string()),
        }
    }

    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.0.iter().take(NOT_TAKEN_MAX).cloned().collect();
        if self.0.len() > NOT_TAKEN_MAX {
            lines.push(format!("+{}", self.0.len() - NOT_TAKEN_MAX));
        }
        lines
    }
}

/// A set made from a plugin, before its id and folder.
#[derive(Debug)]
pub struct Built {
    /// `plugin.json` `name`.
    pub name: String,
    pub title: String,
    pub description: Option<String>,
    pub version: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub list: SetList,
    /// The set's files but its manifest.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// The set a plugin's files make (§5): its list, its skills rewritten for the skill store, its texts.
pub fn build(
    files: &BTreeMap<String, Vec<u8>>,
    title: Option<&str>,
    cards: &Cards,
    not_taken: &mut NotTaken,
) -> Result<Built, String> {
    let unreadable = |why: String| crate::tr!(plugins::plugin_does_not, why = why);
    let plugin = files.get(PLUGIN_JSON).ok_or_else(|| unreadable(format!("no {PLUGIN_JSON}")))?;
    let plugin: Value = serde_json::from_slice(plugin).map_err(|error| unreadable(format!("plugin.json: {error}")))?;
    let text = |key: &str| plugin.get(key).and_then(Value::as_str).map(one_line).filter(|text| !text.is_empty());
    let name =
        text("name").filter(|name| line(name, 64)).ok_or_else(|| unreadable("plugin.json has no name".into()))?;
    let title = title.map(str::to_string).or_else(|| text("displayName")).unwrap_or_else(|| title_of(&name));
    let version = text("version")
        .filter(|version| semver::Version::parse(version).is_ok())
        .unwrap_or_else(|| "1.0.0".to_string());
    let author = match plugin.get("author") {
        Some(Value::String(author)) => Some(one_line(author)),
        Some(Value::Object(author)) => author.get("name").and_then(Value::as_str).map(one_line),
        _ => None,
    }
    .filter(|author| line(author, 100));
    let license = text("license").filter(|license| line(license, 64)).or_else(|| licence_of(files));

    let mut out = BTreeMap::new();
    let mut skills = Vec::new();
    // skills/<folder>/…: each folder with a SKILL.md, its text files.
    let mut folders: BTreeMap<&str, Vec<(&str, &Vec<u8>)>> = BTreeMap::new();
    for (path, data) in files.iter().filter(|(path, _)| path.starts_with("skills/")) {
        match path["skills/".len()..].split_once('/') {
            Some((folder, inner)) => folders.entry(folder).or_default().push((inner, data)),
            None => not_taken.push(path.clone()),
        }
    }
    for (folder, entries) in folders {
        let Some((_, text)) = entries.iter().find(|(inner, _)| *inner == SKILL_MD) else {
            not_taken.push(format!("skills/{folder}/ (no SKILL.md)"));
            continue;
        };
        let Ok(text) = std::str::from_utf8(text) else {
            not_taken.push(format!("skills/{folder}/"));
            continue;
        };
        let fields = agent_skills::front_matter(text);
        let name =
            fields.get("name").map(|name| slug(name)).filter(|name| !name.is_empty()).unwrap_or_else(|| slug(folder));
        let Some(skill) = skill_md(&name, fields.get("description"), agent_skills::body(text)) else {
            not_taken.push(format!("skills/{folder}/ (no text)"));
            continue;
        };
        if name.is_empty() || skills.contains(&name) {
            not_taken.push(format!("skills/{folder}/ (its name is taken)"));
            continue;
        }
        let mut taken = vec![(SKILL_MD.to_string(), skill.into_bytes())];
        for (inner, data) in entries.iter().filter(|(inner, _)| *inner != SKILL_MD) {
            let extension = inner.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase());
            let text = extension.is_some_and(|extension| super::TEXT.contains(&extension.as_str()));
            if text && agent_skills::plain_path(inner) && std::str::from_utf8(data).is_ok() {
                taken.push((inner.to_string(), data.to_vec()));
            } else {
                not_taken.push(format!("skills/{folder}/{inner}"));
            }
        }
        let size: usize = taken.iter().map(|(_, data)| data.len()).sum();
        if taken.len() > agent_skills::FILES_MAX || size > agent_skills::BYTES_MAX {
            not_taken.push(format!("skills/{folder}/ (more than 40 files or 512 KB)"));
            continue;
        }
        for (inner, data) in taken {
            out.insert(format!("{SKILLS}/{name}/{inner}"), data);
        }
        skills.push(name);
    }
    // commands/<name>.md: a skill each, its name from the file.
    for (path, data) in files.iter().filter(|(path, _)| path.starts_with("commands/")) {
        let file = &path["commands/".len()..];
        let (Some(stem), false) = (file.strip_suffix(".md"), file.contains('/')) else {
            not_taken.push(path.clone());
            continue;
        };
        let name = slug(stem);
        let text = std::str::from_utf8(data).ok();
        let skill = text.and_then(|text| {
            let fields = agent_skills::front_matter(text);
            skill_md(&name, fields.get("description"), agent_skills::body(text))
        });
        match skill {
            Some(skill) if !name.is_empty() && !skills.contains(&name) => {
                out.insert(format!("{SKILLS}/{name}/{SKILL_MD}"), skill.into_bytes());
                skills.push(name);
            }
            _ => not_taken.push(path.clone()),
        }
    }
    if skills.is_empty() {
        return Err(crate::tr!(plugins::plugin_has_no));
    }
    skills.truncate(super::MAX_SKILLS);
    out.retain(|path, _| {
        let skill = path[SKILLS.len() + 1..].split('/').next().unwrap_or_default();
        skills.iter().any(|name| name == skill)
    });

    let connectors = files
        .get("CONNECTORS.md")
        .and_then(|text| std::str::from_utf8(text).ok())
        .map(connectors_of)
        .unwrap_or_default();
    let mut servers = Vec::new();
    let mut cards_by_category: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(text) = files.get(".mcp.json") {
        servers_of(text, cards, &mut cards_by_category, &mut servers, not_taken);
    }
    let mut works_with: Vec<WorksWith> = Vec::new();
    let categories =
        connectors.iter().map(|connector| connector.category.clone()).chain(cards_by_category.keys().cloned());
    for category in categories {
        let cards = cards_by_category.get(&category).cloned().unwrap_or_default();
        if works_with.iter().any(|works| works.category == category) || (category == "other" && cards.is_empty()) {
            continue;
        }
        if works_with.len() < MAX_WORKS_WITH {
            works_with.push(WorksWith { category, cards: cards.into_iter().take(MAX_CARDS).collect() });
        }
    }
    for top in super::TOP.iter().filter(|top| **top != "manifest.json") {
        if let Some(data) = files.get(*top) {
            out.insert(top.to_string(), data.clone());
        }
    }
    let list = SetList { skills, apps: Vec::new(), works_with, connectors, servers };
    Ok(Built {
        name,
        title,
        description: text("description").map(|text| short(&text, DESCRIPTION)),
        version,
        author,
        license,
        list,
        files: out,
    })
}

/// A skill's `SKILL.md` for the skill store: its name, a description it may hold, and when the description was cut,
/// the whole one first in its text. None when there is nothing to read.
fn skill_md(name: &str, description: Option<&String>, body: &str) -> Option<String> {
    let full = description.map(|text| one_line(text)).unwrap_or_default();
    let body = body.trim();
    let first = body.lines().map(|line| line.trim_start_matches('#').trim()).find(|line| !line.is_empty());
    let described = if full.is_empty() { first.map(one_line).unwrap_or_default() } else { full.clone() };
    let short = short(&described, DESCRIPTION_MAX);
    if short.is_empty() || (body.is_empty() && full.is_empty()) {
        return None;
    }
    let mut text = format!("---\nname: {name}\ndescription: {short}\n---\n\n");
    if !full.is_empty() && short != full {
        text.push_str(&format!("**When to use:** {full}\n\n"));
    }
    text.push_str(body);
    text.push('\n');
    Some(text)
}

/// The `~~` words of a plugin's CONNECTORS.md table, each with the category it means here.
fn connectors_of(text: &str) -> Vec<Connector> {
    let mut connectors: Vec<Connector> = Vec::new();
    for row in text.lines().filter(|row| row.trim_start().starts_with('|')) {
        for piece in row.split('`').skip(1).step_by(2) {
            let words = piece.trim().trim_end_matches([':', '.', ',', ';']).trim();
            let Some(bare) = words.strip_prefix("~~").map(str::trim) else { continue };
            if bare.eq_ignore_ascii_case("category") || !super::plain_placeholder(bare) {
                continue;
            }
            let placeholder = format!("~~{bare}");
            if connectors.iter().any(|known| known.placeholder.eq_ignore_ascii_case(&placeholder)) {
                continue;
            }
            if connectors.len() < MAX_CONNECTORS {
                connectors.push(Connector { placeholder, category: category_of(bare).to_string() });
            }
        }
    }
    connectors
}

/// Our category for a plugin's word for a kind of service; `other` when none fits.
pub fn category_of(words: &str) -> &'static str {
    const MAP: [(&str, &str); 45] = [
        // Where the cards of such services are; before the shorter words in them («email»).
        ("email marketing", "sales"),
        ("marketing automation", "sales"),
        ("marketing analytics", "sales"),
        ("analytics", "code"),
        ("warehouse", "code"),
        ("support platform", "chat"),
        ("user feedback", "chat"),
        ("project tracker", "tasks"),
        ("itsm", "tasks"),
        ("task", "tasks"),
        ("knowledge base", "notes"),
        ("notebook", "notes"),
        ("wiki", "notes"),
        ("notes", "notes"),
        ("docs", "notes"),
        ("email", "mail"),
        ("mail", "mail"),
        ("calendar", "calendar"),
        ("office suite", "files"),
        ("cloud storage", "files"),
        ("e-signature", "files"),
        ("clm", "files"),
        ("storage", "files"),
        ("files", "files"),
        ("chat", "chat"),
        ("design", "design"),
        ("source control", "code"),
        ("ci/cd", "code"),
        ("monitoring", "code"),
        ("incident", "code"),
        ("code", "code"),
        ("crm", "sales"),
        ("sales", "sales"),
        ("data enrichment", "sales"),
        ("conversation intelligence", "meetings"),
        ("meeting", "meetings"),
        ("call recorder", "meetings"),
        ("competitive intelligence", "search"),
        ("seo", "sales"),
        ("literature", "search"),
        ("journal", "search"),
        ("research", "search"),
        ("search", "search"),
        ("music", "music"),
        ("smart home", "home"),
    ];
    let words = words.to_lowercase();
    MAP.iter().find(|(key, _)| words.contains(key)).map(|(_, category)| *category).unwrap_or("other")
}

/// A plugin's `.mcp.json`: each server the card it matches, else a «Свой сервер» offer; never a sign-in detail.
fn servers_of(
    text: &[u8],
    cards: &Cards,
    by_category: &mut BTreeMap<String, Vec<String>>,
    servers: &mut Vec<OwnServer>,
    not_taken: &mut NotTaken,
) {
    let Ok(value) = serde_json::from_slice::<Value>(text) else {
        not_taken.push(".mcp.json (does not read)".into());
        return;
    };
    let Some(list) = value.get("mcpServers").and_then(Value::as_object) else { return };
    for (name, server) in list.iter().take(64) {
        let url = server.get("url").and_then(Value::as_str).map(str::trim).filter(|url| !url.is_empty());
        let command =
            server.get("command").and_then(Value::as_str).map(str::trim).filter(|command| !command.is_empty());
        if let Some((card, category)) = card_for(cards, name, url) {
            let cards = by_category.entry(category).or_default();
            if !cards.contains(&card) {
                cards.push(card);
            }
            continue;
        }
        let name = one_line(name);
        let offer = match (url, command) {
            (Some(url), _) if claudes(url) => {
                not_taken.push(format!(".mcp.json: {name} (Claude's own server)"));
                continue;
            }
            (Some(url), _) => OwnServer { name, url: Some(url.to_string()), command: None, args: Vec::new() },
            (None, Some(command)) => {
                let args = server.get("args").and_then(Value::as_array).into_iter().flatten();
                let args: Vec<String> = args.filter_map(Value::as_str).map(str::to_string).collect();
                OwnServer { name, url: None, command: Some(command.to_string()), args }
            }
            // Listed without an address: a connector the person turns on in Claude.
            (None, None) => continue,
        };
        let fits = SetList { servers: vec![offer.clone()], ..SetList::default() }.check_servers().is_ok();
        if fits && servers.len() < MAX_SERVERS {
            servers.push(offer);
        } else {
            not_taken.push(format!(".mcp.json: {}", offer.name));
        }
    }
}

/// The card at a server's address, a `/` at its end or not.
pub fn card_at<'a>(cards: &'a Cards, url: &str) -> Option<&'a Arc<Card>> {
    let wanted = plain_address(url)?;
    cards.all().iter().find(|card| card.body.url.as_deref().and_then(plain_address).as_ref() == Some(&wanted))
}

/// The card for a plugin's server: one at the same address, else a DuoWave card by the server's name.
fn card_for(cards: &Cards, name: &str, url: Option<&str>) -> Option<(String, String)> {
    if let Some(card) = url.and_then(|url| card_at(cards, url)) {
        return Some((card.id.clone(), card.category().to_string()));
    }
    let key = squash(name);
    if key.is_empty() {
        return None;
    }
    cards
        .all()
        .iter()
        .filter(|card| card.source.by_duowave())
        .find(|card| {
            card.body.brand.as_deref().map(squash).as_deref() == Some(key.as_str()) || squash(&card.title) == key
        })
        .map(|card| (card.id.clone(), card.category().to_string()))
}

/// Claude's own servers: they answer Claude only.
fn claudes(url: &str) -> bool {
    let host = reqwest::Url::parse(url).ok().and_then(|url| url.host_str().map(str::to_ascii_lowercase));
    host.is_some_and(|host| {
        ["claude.com", "claude.ai", "anthropic.com"]
            .iter()
            .any(|own| host == *own || host.ends_with(&format!(".{own}")))
    })
}

/// An address as a card or a plugin may write it: scheme, lowercased host, port, path without a trailing `/`.
fn plain_address(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let port = parsed.port().map(|port| format!(":{port}")).unwrap_or_default();
    Some(format!("{}://{host}{port}{}", parsed.scheme(), parsed.path().trim_end_matches('/')))
}

fn squash(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The licence a plugin's LICENSE file names, for the two it most often is.
fn licence_of(files: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    let text = ["LICENSE", "LICENSE.md", "LICENSE.txt"].iter().find_map(|name| files.get(*name))?;
    let head: String = String::from_utf8_lossy(&text[..text.len().min(2000)]).to_string();
    if head.contains("Apache License") && head.contains("Version 2.0") {
        Some("Apache-2.0".into())
    } else if head.contains("MIT License") || head.contains("Permission is hereby granted, free of charge") {
        Some("MIT".into())
    } else {
        None
    }
}

fn line(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A skill's name: lowercase letters, digits and hyphens, at most 64.
fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(64).collect();
    slug.trim_end_matches('-').to_string()
}

/// `product-management` → `Product Management`.
fn title_of(name: &str) -> String {
    name.split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A text of at most `max` characters: whole when it fits, else its first clause, else cut at a word with «…». A comma
/// ends a clause only past three fifths of `max`: an earlier one is mostly inside a list («Check grammar, logic, and
/// flow»), and the words before it say nothing.
pub fn short(text: &str, max: usize) -> String {
    let text = one_line(text);
    if text.chars().count() <= max {
        return text;
    }
    let marks = [" - ", " — ", " – ", ". ", "; ", ": ", " ("].map(|mark| (mark, 12));
    let first = marks
        .into_iter()
        .chain([(", ", max * 3 / 5)])
        .filter_map(|(mark, least)| text.find(mark).filter(|at| text[..*at].chars().count() >= least))
        .min()
        .map(|at| text[..at].trim_end_matches(['.', ',', ';', ':']).to_string());
    if let Some(first) = first.filter(|first| first.chars().count() <= max) {
        return first;
    }
    let mut cut = String::new();
    for word in text.split(' ') {
        if cut.chars().count() + word.chars().count() + 2 > max {
            break;
        }
        if !cut.is_empty() {
            cut.push(' ');
        }
        cut.push_str(word);
    }
    if cut.is_empty() {
        cut = text.chars().take(max.saturating_sub(1)).collect();
    }
    format!("{}…", cut.trim_end_matches(['.', ',', ';', ':', ' ']))
}

/// The plugin's place and where it came from, read.
pub struct Fetched {
    place: Place,
    from: &'static str,
    link: Option<Link>,
    commit: Option<String>,
}

/// Reads the place a plugin comes from: a folder, a `.zip`, or GitHub's archive of one commit.
pub async fn fetch(from: From, pick: &Pick, github: &GitHub, on_station: bool) -> Result<Fetched, ApiError> {
    let max = if on_station { ARCHIVE_MAX_STATION } else { ARCHIVE_MAX };
    let too_big = || ApiError::bad_request(crate::tr!(plugins::archive_is_larger_than, max = max / (1024 * 1024)));
    let name = from.name();
    let bad = |why: String| ApiError::bad_request(why);
    match from {
        From::Folder(dir) => {
            if on_station {
                return Err(ApiError::bad_request(crate::tr!(plugins::plugin_folder_can)));
            }
            let place = tokio::task::spawn_blocking(move || Place::folder(&dir)).await.map_err(ApiError::internal)?;
            Ok(Fetched { place: place.map_err(bad)?, from: name, link: None, commit: None })
        }
        From::Zip(bytes) => {
            if bytes.len() > max {
                return Err(too_big());
            }
            let place = tokio::task::spawn_blocking(move || Place::zip(bytes)).await.map_err(ApiError::internal)?;
            Ok(Fetched { place: place.map_err(bad)?, from: name, link: None, commit: None })
        }
        From::GitHub(text) => {
            let link = link_of(&text).ok_or_else(|| ApiError::field("github", crate::tr!(plugins::link_to_public)))?;
            let client = crate::utils::http::client_builder()
                .timeout(Duration::from_secs(60))
                .build()
                .map_err(ApiError::internal)?;
            let commit = match pick.commit.as_deref().map(str::to_ascii_lowercase) {
                Some(commit) if commit_like(&commit) => commit,
                _ => match link.reference.as_deref().filter(|reference| commit_like(reference)) {
                    Some(commit) => commit.to_ascii_lowercase(),
                    None => commit_of(&client, github, &link).await?,
                },
            };
            let bytes = archive_of(&client, github, &link, &commit, max).await?;
            let place = tokio::task::spawn_blocking(move || Place::zip(bytes)).await.map_err(ApiError::internal)?;
            Ok(Fetched { place: place.map_err(bad)?, from: name, link: Some(link), commit: Some(commit) })
        }
    }
}

/// What a fetched place gives: a set built from one plugin, or a marketplace's list to pick from.
pub enum Found {
    Set { built: Box<Built>, not_taken: NotTaken, source: Value, key: String },
    Choose(Value),
}

/// Finds the plugin in a fetched place and builds its set; a marketplace without a pick answers its list.
pub fn read(fetched: Fetched, pick: &Pick, cards: &Cards) -> Result<Found, String> {
    let Fetched { mut place, from, link, commit } = fetched;
    // A GitHub archive holds one folder, `<repo>-<commit>/`: the link's folder is inside it.
    let top = match &link {
        Some(link) => {
            let names = place.names();
            let top = names.first().and_then(|name| name.split_once('/')).map(|(top, _)| format!("{top}/"));
            let top = top.unwrap_or_default();
            if link.path.is_empty() {
                top
            } else {
                format!("{top}{}/", link.path)
            }
        }
        None => String::new(),
    };
    let names = place.names();
    let root = root_of(&names, &top);
    drop(names);
    let no_plugin = || crate::tr!(plugins::there_is_no_claude);
    let (prefix, title) = match root.ok_or_else(no_plugin)? {
        Root::Plugin(prefix) => (prefix, None),
        Root::Market(prefix) => {
            let choices = market(&mut place, &prefix)?;
            let Some(wanted) = pick.plugin.as_deref() else {
                let list: Vec<Value> = choices.iter().map(Choice::view).collect();
                return Ok(Found::Choose(json!({ "status": "choose", "plugins": list, "commit": commit })));
            };
            let choice = choices.into_iter().find(|choice| choice.name == wanted).ok_or_else(no_plugin)?;
            match (choice.path, choice.link) {
                (Some(path), _) if place.has(&format!("{path}{PLUGIN_JSON}")) => (path, Some(choice.title)),
                (_, Some(link)) => {
                    return Err(crate::tr!(plugins::this_plugin_lives, link = link));
                }
                _ => return Err(no_plugin()),
            }
        }
    };
    let mut not_taken = NotTaken::default();
    let files = collect(&mut place, &prefix, &mut not_taken)?;
    let built = build(&files, title.as_deref(), cards, &mut not_taken)?;
    let path = prefix.strip_prefix(&top).map(|inner| inner.trim_end_matches('/')).unwrap_or_default();
    let path = match &link {
        Some(link) if !link.path.is_empty() && path.is_empty() => link.path.clone(),
        Some(link) if !link.path.is_empty() => format!("{}/{path}", link.path),
        _ => path.to_string(),
    };
    let repo = link.as_ref().map(|link| format!("{}/{}", link.owner, link.repo));
    let key = match &repo {
        Some(repo) => format!("github:{repo}/{path}#{}", built.name),
        None => format!("plugin:{}", built.name),
    };
    let mut source = json!({ "from": from, "plugin": built.name, "notTaken": not_taken.lines() });
    if let Some(repo) = repo {
        source["repo"] = json!(repo);
        source["path"] = json!(path);
        source["commit"] = json!(commit);
    }
    Ok(Found::Set { built: Box::new(built), not_taken, source, key })
}

/// A set's files and manifest into a folder of their own, checked as the catalog's sets are.
fn write_folder(dir: &Path, manifest: &Value, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    for (path, data) in files {
        let file = dir.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&file, data).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string_pretty(manifest).map_err(|error| error.to_string())?;
    std::fs::write(dir.join("manifest.json"), format!("{text}\n")).map_err(|error| error.to_string())?;
    crate::plugins::manifest::check(manifest).map_err(|error| error.problems.join("; "))?;
    super::check(dir).map(|_| ())
}

/// A plugin's folder as a catalog set's folder (`duowave set-from-plugin`, docs/plans/connections.md, §6): read as a
/// person's import is, with the set's id and its source given. What was not taken.
pub fn set_folder(plugin: &Path, out: &Path, id: &str, cards: &Cards, source: Value) -> Result<Vec<String>, String> {
    if out.exists() {
        return Err(format!("{} is there already", out.display()));
    }
    let fetched = Fetched { place: Place::folder(plugin)?, from: "folder", link: None, commit: None };
    let Found::Set { mut built, not_taken, .. } = read(fetched, &Pick::default(), cards)? else {
        return Err("a marketplace: name one plugin's folder".into());
    };
    // The catalog gives it to everyone: only what its licence lets anyone pass on, with the changes said.
    if built.license.is_none() || !built.files.keys().any(|path| path.starts_with("LICENSE")) {
        return Err("the plugin names no licence with its text: DuoWave passes on only what it may".into());
    }
    let notice = notice_of(&built, &source);
    let own = built.files.remove("NOTICE").map(|text| String::from_utf8_lossy(&text).trim_end().to_string());
    let notice = match own {
        Some(own) if !own.is_empty() => format!("{own}\n\n{notice}"),
        _ => notice,
    };
    built.files.insert("NOTICE".into(), notice.into_bytes());
    let manifest = manifest_of(id, &built, &source);
    let written = write_folder(out, &manifest, &built.files);
    if written.is_err() {
        let _ = std::fs::remove_dir_all(out);
    }
    written.map(|()| not_taken.lines())
}

/// Writes a set's folder at `<root>/<id>/<version>`, checked as the catalog's sets are: the folder of the person's
/// earlier set of the same plugin, if any, goes.
pub fn write(root: &Path, id: &str, manifest: &Value, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let version = manifest.get("version").and_then(Value::as_str).unwrap_or("1.0.0");
    let partial = root.join(format!(".partial-{id}-{version}"));
    let _ = std::fs::remove_dir_all(&partial);
    let written = (|| -> Result<(), String> {
        write_folder(&partial, manifest, files)?;
        let place = root.join(id);
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).map_err(|error| error.to_string())?;
        std::fs::rename(&partial, place.join(version)).map_err(|error| error.to_string())
    })();
    if written.is_err() {
        let _ = std::fs::remove_dir_all(&partial);
    }
    written
}

/// What a set made for the catalog says of its plugin and of what DuoWave changed in it: the Apache License asks that
/// changed files say so, and the set's skills are changed to fit the skill store.
fn notice_of(built: &Built, source: &Value) -> String {
    let field = |name: &str| source.get(name).and_then(Value::as_str).filter(|text| !text.is_empty());
    let place = match (field("repo"), field("path"), field("commit")) {
        (Some(repo), Some(path), Some(commit)) => format!("https://github.com/{repo}/tree/{commit}/{path}"),
        (Some(repo), None, Some(commit)) => format!("https://github.com/{repo}/tree/{commit}"),
        (Some(repo), _, _) => format!("https://github.com/{repo}"),
        _ => "its folder".to_string(),
    };
    let by = built.author.as_deref().map(|author| format!(" by {author}")).unwrap_or_default();
    let license = built.license.as_deref().unwrap_or("its licence");
    format!(
        "This set is made from the Claude plugin \"{title}\" {version}{by},\n{place}\nunder {license} (see LICENSE).\n\n\
         DuoWave changed it to fit DuoWave's skills:\n\
         - Each skill's description is cut to {max} characters. Where it was cut, the full description opens the \
         skill's text as \"When to use\".\n\
         - A command of the plugin's commands/ folder is a skill of skills/ with the same name.\n\
         - The rest of the plugin is not taken: hooks, agents, scripts, and the sign-in settings of its servers.\n",
        title = built.title,
        version = built.version,
        max = crate::agent_skills::DESCRIPTION_MAX,
    )
}

/// A set's manifest from what a plugin gave.
pub fn manifest_of(id: &str, built: &Built, source: &Value) -> Value {
    let mut manifest = json!({
        "schema": 1, "kind": "set", "id": id, "version": built.version, "title": built.title,
        // A set is data: any Host API reads it, and the catalog keeps data at `^1` for the gateways of before.
        "api": "^1", "runs": ["pc", "station", "stationServer"],
        "set": built.list, "imported": source,
    });
    if let Some(description) = &built.description {
        manifest["description"] = json!(description);
    }
    if let Some(author) = &built.author {
        manifest["author"] = json!({ "name": author });
    }
    if let Some(license) = &built.license {
        manifest["license"] = json!(license);
    }
    manifest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_description_is_cut_to_its_first_clause_or_at_a_word() {
        let cut = short("360-degree view of an account - CRM data, recent email threads, docs.", 60);
        assert_eq!(cut, "360-degree view of an account");
        let cut =
            short("Brainstorm a product idea, problem space, or strategic question with a sharp thinking partner", 60);
        assert_eq!(cut, "Brainstorm a product idea, problem space, or strategic…", "a comma of a list ends nothing");
        let cut = short("Check grammar, logic, and flow in any text. Use when a draft is ready for a last look.", 60);
        assert_eq!(cut, "Check grammar, logic, and flow in any text");
        let cut = short("Runs the week's payroll check from end to end, then hands the numbers to the owner.", 60);
        assert_eq!(cut, "Runs the week's payroll check from end to end");
        let cut = short("Summarizeeverythingthatwassaidinthemeetingandthenwritethenotesdownforlater please", 60);
        assert!(cut.ends_with('…') && cut.chars().count() <= 60, "{cut}");
        assert_eq!(short("Fits", 60), "Fits");
    }

    #[test]
    fn a_description_over_several_lines_comes_in_whole() {
        let files = [
            (PLUGIN_JSON, r#"{"name":"payroll"}"#),
            (
                "skills/payroll-prep/SKILL.md",
                "---\nname: payroll-prep\ndescription: >\n  Gets payroll ready to run: pulls the timesheets\n  and flags the \
                 gaps.\n---\n\n# Payroll\n",
            ),
        ];
        let files = files.map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())).into();
        let cards = crate::mcp::mcp_cards::with_feed_for_tests();
        let built = build(&files, None, &cards, &mut NotTaken::default()).unwrap();
        assert_eq!(
            std::str::from_utf8(&built.files["skills/payroll-prep/SKILL.md"]).unwrap(),
            "---\nname: payroll-prep\ndescription: Gets payroll ready to run\n---\n\n**When to use:** Gets payroll ready to \
             run: pulls the timesheets and flags the gaps.\n\n# Payroll\n"
        );
    }

    #[test]
    fn a_link_is_a_public_repository_or_a_folder_of_it() {
        let link = link_of("https://github.com/anthropics/knowledge-work-plugins/tree/main/sales").unwrap();
        assert_eq!((link.owner.as_str(), link.repo.as_str()), ("anthropics", "knowledge-work-plugins"));
        assert_eq!((link.reference.as_deref(), link.path.as_str()), (Some("main"), "sales"));
        assert_eq!(link_of("https://github.com/a/b.git").unwrap().path, "");
        // The address is read as a browser reads it: `..` stays inside the repository.
        assert_eq!(link_of("https://github.com/a/b/tree/main/x/../y").unwrap().path, "y");
        for bad in [
            "http://github.com/a/b",
            "https://gitlab.com/a/b",
            "https://github.com/a",
            "https://github.com/a/b/blob/main/x",
            "https://github.com/a/b/tree/main/.claude",
            "https://github.com/a/b?x=1",
        ] {
            assert!(link_of(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_words_of_a_plugin_map_to_our_categories() {
        for (words, category) in [
            ("project tracker", "tasks"),
            ("CRM", "sales"),
            ("knowledge base", "notes"),
            ("email", "mail"),
            ("conversation intelligence", "meetings"),
            ("design tool", "design"),
            ("CI/CD", "code"),
            ("email marketing", "sales"),
            ("SEO", "sales"),
            ("product analytics", "code"),
            ("marketing analytics", "sales"),
            ("data warehouse", "code"),
            ("support platform", "chat"),
            ("HRIS", "other"),
        ] {
            assert_eq!(category_of(words), category, "{words}");
        }
        let table =
            "| CRM | `~~CRM` | HubSpot |\n| Chat | `~~chat:` | Slack |\nSee `~~category`.\n| Odd | `~~a(b)` | x |";
        let words: Vec<String> = connectors_of(table).into_iter().map(|connector| connector.placeholder).collect();
        assert_eq!(words, ["~~CRM", "~~chat"]);
    }
}
