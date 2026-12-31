//! The texts of an app that come out apart from it (docs/plugins/AUTHORING.md, «Тексты, которые обновляются сами»):
//! stories, rules a model writes by, lists of words. An app is updated by a person's press, while its texts grow more
//! often and need no new code: they update without a question, as «Рецепты» do (`PackageCatalog::update_shelf`).
//!
//! - They are a package of their own of the kind `content`: `manifest.json` and text files under `content/`. Data:
//!   no rights, no settings, nothing on the desk or for the voice, and the hub never runs anything of it.
//! - The app's manifest names them and the versions it can read: `"content": { "id": "p-…", "version": "^1" }`.
//! - The catalog brings them as soon as the app is on, and looks for newer ones as often as it reads its feed: only from
//!   the signed main feed, for a model may read them as its instructions, and only whole ones (`check`). The version
//!   before stays beside, the way back.
//! - The app asks where they lie (`GET /api/v1/apps/host/content`, apps/host_http.rs), looks at them itself and may
//!   keep to the version before or to the copy it came with.
//! - They come where the app's program runs: a face on a station has none.
//! - To people they are a part of the app: neither the store nor the list of what is installed shows them, and they go
//!   with the last app that names them. A person may hold them as they are (`PACKAGES_CONTENT_HELD`).
//!
//! Another program of ours brings the texts of an app by the same rules: a change here is made there too.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

use super::controller::PluginHost;
use super::manifest::{self, ContentNeed, PackageKind};
use super::registry::Origin;
use crate::agent_skills::plain_path;
use crate::core::events::Actor;
use crate::platform::http::ApiError;
use crate::settings::definitions::PACKAGES_CONTENT_HELD;

/// The folder of the texts in the package: what the app is given.
pub const FOLDER: &str = "content";
/// The files at most, one of them at most this big, all of them together at most this much.
const FILES_MOST: usize = 400;
const FILE_MOST: u64 = 1024 * 1024;
const WHOLE_MOST: u64 = 8 * 1024 * 1024;
/// What a text's name ends with.
const TEXTS: [&str; 7] = ["json", "md", "txt", "csv", "tsv", "yaml", "yml"];
/// What may stand beside the folder.
const BESIDE: [&str; 4] = ["manifest.json", "LICENSE", "NOTICE", "README.md"];

/// The texts of an app as they stand here: the answer to the app, and the line on its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Texts {
    /// The package they come in.
    pub id: String,
    /// They update by themselves; false, a person holds the ones that are here.
    pub auto: bool,
    /// The newest version here that the app can read, and its folder; none, nothing came yet.
    pub version: Option<String>,
    pub dir: Option<PathBuf>,
    /// The version before it, while it is kept.
    pub before: Option<Former>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Former {
    pub version: String,
    pub dir: PathBuf,
}

/// The verdicts of `check` by version folder: a folder is written once, beside, and renamed into place, never
/// rewritten in place, so its verdict stands.
fn verdicts() -> &'static Mutex<HashMap<PathBuf, bool>> {
    static VERDICTS: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    VERDICTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a version on disk is whole: its manifest is the texts' own, everything in it is a text of plain name, every
/// `.json` reads, and there is something to read. The reason is English, for the log.
pub fn check(dir: &Path) -> Result<(), String> {
    let verdict = check_now(dir);
    verdicts().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(dir.to_path_buf(), verdict.is_ok());
    verdict
}

/// The same, by the verdict of an earlier look when there was one.
fn whole(dir: &Path) -> bool {
    let known = verdicts().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(dir).copied();
    known.unwrap_or_else(|| check(dir).is_ok())
}

fn check_now(dir: &Path) -> Result<(), String> {
    let mut found = Found::default();
    walk(dir, dir, &mut found)?;
    let text = found.manifest.ok_or("no manifest.json")?;
    let manifest = manifest::parse(&text).map_err(|error| format!("manifest.json: {}", error.problems.join("; ")))?;
    if manifest.kind != PackageKind::Content {
        return Err(format!("manifest.json says kind {}, not content", manifest.kind.as_str()));
    }
    if found.texts == 0 {
        return Err(format!("nothing in {FOLDER}/"));
    }
    Ok(())
}

/// What a walk over a version's folder counted.
#[derive(Default)]
struct Found {
    files: usize,
    bytes: u64,
    /// The files under `content/`.
    texts: usize,
    manifest: Option<String>,
}

fn walk(root: &Path, at: &Path, found: &mut Found) -> Result<(), String> {
    let entries = std::fs::read_dir(at).map_err(|error| format!("{}: {error}", at.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let inside = path.strip_prefix(root).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/");
        let kind = entry.file_type().map_err(|error| format!("{inside}: {error}"))?;
        if kind.is_symlink() {
            return Err(format!("{inside}: a link"));
        }
        if !plain_path(&inside) {
            return Err(format!("{inside}: not a plain name"));
        }
        if kind.is_dir() {
            if at == root && inside != FOLDER {
                return Err(format!("{inside}: only {FOLDER}/ stands beside the manifest"));
            }
            walk(root, &path, found)?;
            continue;
        }
        let size = entry.metadata().map_err(|error| format!("{inside}: {error}"))?.len();
        found.files += 1;
        found.bytes += size;
        if size > FILE_MOST || found.bytes > WHOLE_MOST || found.files > FILES_MOST {
            return Err(format!(
                "{inside}: too much (a file up to {FILE_MOST} bytes, {FILES_MOST} files, {WHOLE_MOST})"
            ));
        }
        let beside = at == root;
        if beside && !BESIDE.contains(&inside.as_str()) {
            return Err(format!("{inside}: not a file of the texts"));
        }
        let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default();
        if !beside && !TEXTS.contains(&extension) {
            return Err(format!("{inside}: only {} here", TEXTS.join(", ")));
        }
        let text = std::fs::read_to_string(&path).map_err(|_| format!("{inside}: not UTF-8 text"))?;
        if text.contains('\0') {
            return Err(format!("{inside}: not a text"));
        }
        if beside {
            if inside == "manifest.json" {
                found.manifest = Some(text);
            }
            continue;
        }
        found.texts += 1;
        if extension == "json" {
            serde_json::from_str::<serde::de::IgnoredAny>(&text).map_err(|error| format!("{inside}: {error}"))?;
        }
    }
    Ok(())
}

/// The texts the home's apps want kept up to date: by their package, what each app that names them can read. Only of the
/// apps that are on and whose program runs here, and not the ones a person holds.
pub fn wanted(host: &PluginHost) -> BTreeMap<String, Vec<ContentNeed>> {
    let held = held(host);
    let here = host.placement_now();
    let mut wanted: BTreeMap<String, Vec<ContentNeed>> = BTreeMap::new();
    for package in host.installed_all() {
        // The version in force: while a newer one of the app does not start, the one before it runs and reads.
        let Some(package) = host.package(&package.manifest.id) else { continue };
        let Some(need) = package.manifest.content.as_ref().filter(|need| !held.contains(&need.id)) else { continue };
        if package.manifest.runs_at(here) {
            wanted.entry(need.id.clone()).or_default().push(need.clone());
        }
    }
    wanted
}

/// Whether an installed app names this package as its texts, by any version of the app that is here.
pub fn named(host: &PluginHost, id: &str) -> bool {
    host.installed_all().iter().any(|package| {
        host.versions_of(&package.manifest.id)
            .iter()
            .any(|version| version.manifest.content.as_ref().is_some_and(|need| need.id == id))
    })
}

/// The packages of texts here that no app names any more.
pub fn orphans(host: &PluginHost) -> Vec<String> {
    host.installed_all()
        .iter()
        .filter(|package| package.manifest.kind == PackageKind::Content)
        .map(|package| package.manifest.id.clone())
        .filter(|id| host.origin_of(id).removable() && !named(host, id))
        .collect()
}

/// The texts of an app as they stand here; none, its manifest names none.
pub fn of(host: &PluginHost, app: &str) -> Option<Texts> {
    let package = host.package(app).or_else(|| host.installed(app))?;
    let need = package.manifest.content.as_ref()?;
    // Only what the catalog brought: a model reads them, as it does a skill (`PluginHost::skill_folders`).
    let vouched = host.origin_of(&need.id) == Origin::Catalog;
    let mut here = host
        .versions_of(&need.id)
        .into_iter()
        .filter(|_| vouched)
        .filter(|version| {
            version.manifest.kind == PackageKind::Content && need.version.matches(&version.manifest.version)
        })
        .filter(|version| whole(&version.dir))
        .map(|version| Former { version: version.version(), dir: version.dir.join(FOLDER) });
    let (newest, before) = (here.next(), here.next());
    let (version, dir) = newest.map(|newest| (newest.version, newest.dir)).unzip();
    Some(Texts { id: need.id.clone(), auto: !held(host).contains(&need.id), version, dir, before })
}

fn held(host: &PluginHost) -> Vec<String> {
    host.settings().get(&PACKAGES_CONTENT_HELD, None).unwrap_or_default()
}

/// The person's word on the texts of an app: `auto`, they update by themselves, and what came out meanwhile is taken at
/// once; else the ones that are here stay. Not found, the app names none.
pub fn set_auto(host: &PluginHost, app: &str, auto: bool, actor: Option<Actor>) -> Result<Texts, ApiError> {
    let texts = of(host, app).ok_or_else(|| ApiError::not_found(crate::tr!(plugins::app_has_no_texts)))?;
    if texts.auto != auto {
        let mut held = held(host);
        held.retain(|id| *id != texts.id);
        if !auto {
            held.push(texts.id.clone());
        }
        host.settings().set(&PACKAGES_CONTENT_HELD, &held, actor.clone())?;
        host.announce(app, "settings", None, actor);
        if auto {
            host.ask_for_texts();
        }
    }
    Ok(Texts { auto, ..texts })
}

/// The texts went with their app: a person's word on them is not kept for another time.
pub fn forget(host: &PluginHost, id: &str) {
    let mut held = held(host);
    let before = held.len();
    held.retain(|known| known != id);
    if held.len() < before {
        if let Err(error) = host.settings().set(&PACKAGES_CONTENT_HELD, &held, None) {
            tracing::warn!(target: "plugins", "{id}: the word that held its texts stays: {error:?}");
        }
    }
}

/// A version of texts laid out in `dir`, a manifest and `files`: for the tests, the catalog's too.
#[cfg(any(test, feature = "testing"))]
pub fn lay(dir: &Path, id: &str, version: &str, files: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    let manifest = serde_json::json!({ "schema": 1, "kind": "content", "id": id, "version": version, "title": "Stories",
        "api": "^2", "runs": ["pc", "station", "stationServer"] });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    for (path, text) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "p-f5e4d3c2b1a0";

    #[test]
    fn texts_pass_only_whole() {
        let good: &[(&str, &str)] = &[
            ("content/stories/ru.json", "[{\"title\": \"Маяк\"}]"),
            ("content/rules.md", "# Правила\n"),
            ("LICENSE", "MIT"),
        ];
        let checked = |more: &[(&str, &str)]| {
            let dir = tempfile::tempdir().unwrap();
            lay(dir.path(), ID, "1.0.0", &[good, more].concat());
            check(dir.path())
        };
        assert_eq!(checked(&[]), Ok(()));
        for (path, text, why) in [
            ("content/stories/en.json", "[{", "content/stories/en.json"),
            ("content/run.js", "1", "only json, md"),
            ("content/.hidden.md", "x", "not a plain name"),
            ("content/два слова.md", "x", "not a plain name"),
            ("content/zero.txt", "a\0b", "not a text"),
            ("panel.js", "1", "not a file of the texts"),
            ("assets/x.md", "x", "only content/"),
        ] {
            let refused = checked(&[(path, text)]).unwrap_err();
            assert!(refused.contains(why), "{path}: {refused}");
        }
        let many: Vec<(String, String)> = (0..FILES_MOST).map(|n| (format!("content/{n}.md"), "x".into())).collect();
        let many: Vec<(&str, &str)> = many.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
        assert!(checked(&many).unwrap_err().contains("too much"));

        // Nothing to read, and a package of another kind.
        let empty = tempfile::tempdir().unwrap();
        lay(empty.path(), ID, "1.0.0", &[]);
        assert_eq!(check(empty.path()), Err("nothing in content/".to_string()));
        let theme = tempfile::tempdir().unwrap();
        lay(theme.path(), ID, "1.0.0", good);
        let text = std::fs::read_to_string(theme.path().join("manifest.json")).unwrap();
        std::fs::write(theme.path().join("manifest.json"), text.replace("\"content\"", "\"theme\"")).unwrap();
        assert!(check(theme.path()).unwrap_err().contains("kind theme"));
        // Not UTF-8, and a link out of the folder.
        let bytes = tempfile::tempdir().unwrap();
        lay(bytes.path(), ID, "1.0.0", good);
        std::fs::write(bytes.path().join("content/odd.txt"), [0xff, 0xfe, 0x41]).unwrap();
        assert!(check(bytes.path()).unwrap_err().contains("not UTF-8"));
        #[cfg(unix)]
        {
            let linked = tempfile::tempdir().unwrap();
            lay(linked.path(), ID, "1.0.0", good);
            std::os::unix::fs::symlink("/etc/hosts", linked.path().join("content/hosts.txt")).unwrap();
            assert!(check(linked.path()).unwrap_err().contains("a link"));
        }
    }
}
