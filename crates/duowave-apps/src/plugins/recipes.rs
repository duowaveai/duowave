//! «Рецепты» (docs/plans/widgets-apps.md, §3): the design principles, the recipes and the examples every builder
//! reads — the Workshop's `docs` tool, the built-in «Агент»'s skill. A system package of data, built in and always
//! on: what is installed is read (a signed newer version from the catalog, stage 6), the build's own files where the
//! installed one has none.
//!
//! - `principles.md`: how a look starts from the task and the home;
//! - `recipes/<id>.md`: a recipe a kind of thing («Рабочая панель», «Трекер», …);
//! - `examples/<name>/`: a draft's files (`manifest.json`, `backend.js`) with the card it returns;
//! - `cards.json`: a line a recipe, for «Чутьё» to pick from (stage 3).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::bundled;
use super::controller::PluginHost;
use super::manifest::{self, PackageKind};

/// The package's id (`packages/bundled.json`).
pub const ID: &str = "p-bbf7a007b6cb";
/// Its folder in `packages/`: the build's own files.
const FOLDER: &str = "recipes";
/// A file of it read at most this big.
const FILE_MOST: u64 = 256 * 1024;
/// The most recipes and examples listed, and the most files of one example.
const LISTED_MOST: usize = 40;
const EXAMPLE_FILES_MOST: usize = 12;
/// A version of it on disk at most this big, all its files together.
const FOLDER_MOST: u64 = 2 * 1024 * 1024;

/// The verdicts of `check` by version folder: a folder is written once, beside, and renamed into place, never
/// rewritten in place, so its verdict stands.
fn verdicts() -> &'static Mutex<HashMap<PathBuf, bool>> {
    static VERDICTS: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    VERDICTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a version of «Рецепты» on disk is whole and readable (stage 6, the shelf): its manifest names it as
/// «Рецепты», it has principles, at least one recipe, cards each with a recipe, examples whose manifests read; no
/// links, every file text, all of it at most 2 MB. The reason is English, for the log. The verdict is kept for `at`.
pub fn check(dir: &Path) -> Result<(), String> {
    let verdict = check_now(dir);
    verdicts().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(dir.to_path_buf(), verdict.is_ok());
    verdict
}

fn check_now(dir: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    let mut total = 0;
    every_file(dir, dir, &mut files, &mut total)?;
    if total > FOLDER_MOST {
        return Err(format!("{total} bytes, more than {FOLDER_MOST}"));
    }
    let text = |path: &str| -> Option<&String> { files.iter().find(|(at, _)| at == path).map(|(_, text)| text) };
    let manifest = manifest::parse(text("manifest.json").ok_or("no manifest.json")?)
        .map_err(|error| format!("manifest.json: {}", error.problems.join("; ")))?;
    if manifest.id != ID {
        return Err(format!("manifest.json names {}, not {ID}", manifest.id));
    }
    if manifest.kind != PackageKind::Recipes {
        return Err(format!("manifest.json says kind {}, not recipes", manifest.kind.as_str()));
    }
    if text("principles.md").is_none_or(|principles| principles.trim().is_empty()) {
        return Err("no principles.md".into());
    }
    let recipes: Vec<&str> = files
        .iter()
        .filter_map(|(path, _)| path.strip_prefix("recipes/")?.strip_suffix(".md"))
        .filter(|id| plain_name(id))
        .collect();
    if recipes.is_empty() {
        return Err("no recipes/<id>.md".into());
    }
    let cards: Vec<RecipeCard> = serde_json::from_str(text("cards.json").ok_or("no cards.json")?)
        .map_err(|error| format!("cards.json: {error}"))?;
    if let Some(card) = cards.iter().find(|card| !recipes.contains(&card.id.as_str())) {
        return Err(format!("cards.json: the card {} has no recipe", card.id));
    }
    for (path, text) in &files {
        let Some((name, "manifest.json")) = path.strip_prefix("examples/").and_then(|rest| rest.split_once('/')) else {
            continue;
        };
        if plain_name(name) {
            manifest::parse(text).map_err(|error| format!("{path}: {}", error.problems.join("; ")))?;
        }
    }
    Ok(())
}

/// Every file under `at` by its path inside `root`, as text: a link, a file too big or not UTF-8 refuses the whole.
fn every_file(root: &Path, at: &Path, files: &mut Vec<(String, String)>, total: &mut u64) -> Result<(), String> {
    let entries = std::fs::read_dir(at).map_err(|error| format!("{}: {error}", at.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let inside = path.strip_prefix(root).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/");
        let kind = entry.file_type().map_err(|error| format!("{inside}: {error}"))?;
        if kind.is_symlink() {
            return Err(format!("{inside}: a link"));
        }
        if kind.is_dir() {
            every_file(root, &path, files, total)?;
            continue;
        }
        let size = entry.metadata().map_err(|error| format!("{inside}: {error}"))?.len();
        *total += size;
        if size > FILE_MOST || *total > FOLDER_MOST {
            return Err(format!("{inside}: too big"));
        }
        let text = std::fs::read_to_string(&path).map_err(|_| format!("{inside}: not UTF-8 text"))?;
        files.push((inside, text));
    }
    Ok(())
}

/// A recipe's or an example's name: small latin letters, digits and «-», 40 characters at most.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

/// A recipe's card: its id, its title in Russian and in English, what it is for, the shapes it makes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct RecipeCard {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub en: String,
    #[serde(rename = "for", default)]
    pub good_for: String,
    #[serde(default)]
    pub shapes: Vec<String>,
}

/// Where «Рецепты» are read from: the installed package's folder, and the build's files where it has none.
#[derive(Debug, Clone, Default)]
pub struct Recipes {
    dir: Option<PathBuf>,
}

impl Recipes {
    /// The installed «Рецепты» of this home, the build's where it has none.
    pub fn of(host: &PluginHost) -> Recipes {
        Recipes::at(host.packages_dir())
    }

    /// The newest version under `packages/<ID>/` that passes `check` (the shelf: a newer signed one from the
    /// catalog, else the build's laid out); none, the build's own files.
    pub fn at(packages: &Path) -> Recipes {
        let mut versions: Vec<(semver::Version, PathBuf)> = std::fs::read_dir(packages.join(ID))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| {
                let version = semver::Version::parse(entry.file_name().to_str()?).ok()?;
                Some((version, entry.path()))
            })
            .collect();
        versions.sort_by(|a, b| b.0.cmp(&a.0));
        let passes = |dir: &Path| {
            let known = verdicts().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(dir).copied();
            known.unwrap_or_else(|| match check(dir) {
                Ok(()) => true,
                Err(why) => {
                    tracing::warn!(target: "plugins", "recipes {}: not read: {why}", dir.display());
                    false
                }
            })
        };
        let dir = versions.into_iter().map(|(_, dir)| dir).find(|dir| passes(dir));
        Recipes { dir }
    }

    /// The build's own files only.
    pub fn built_in() -> Recipes {
        Recipes { dir: None }
    }

    /// The design principles.
    pub fn principles(&self) -> Option<String> {
        self.text("principles.md")
    }

    /// A recipe by its id (`tracker`); none for a name that is not one.
    pub fn recipe(&self, id: &str) -> Option<String> {
        plain_name(id).then(|| self.text(&format!("recipes/{id}.md"))).flatten()
    }

    /// The recipes' ids, sorted.
    pub fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .names_in("recipes")
            .into_iter()
            .filter_map(|name| name.strip_suffix(".md").map(str::to_string))
            .filter(|id| plain_name(id))
            .collect();
        ids.sort();
        ids.dedup();
        ids.truncate(LISTED_MOST);
        ids
    }

    /// The recipes' cards (`cards.json`), for «Чутьё» `shape` to pick from (docs/plans/widgets-apps.md, stage 3): only
    /// those with a recipe to read, at most `LISTED_MOST`.
    pub fn cards(&self) -> Vec<RecipeCard> {
        let Some(text) = self.text("cards.json") else { return Vec::new() };
        let mut cards: Vec<RecipeCard> = serde_json::from_str(&text).unwrap_or_default();
        cards.retain(|card| self.recipe(&card.id).is_some());
        cards.truncate(LISTED_MOST);
        cards
    }

    /// The examples' names (`examples/<name>/`), sorted.
    pub fn examples(&self) -> Vec<String> {
        let mut names: Vec<String> = match self.installed("examples") {
            Some(folder) => std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| !self.example_files(name).is_empty())
                .collect(),
            None => bundled::embedded_paths(&format!("{FOLDER}/examples/"))
                .iter()
                .filter_map(|path| path.strip_prefix(&format!("{FOLDER}/examples/"))?.split_once('/'))
                .map(|(name, _)| name.to_string())
                .collect(),
        };
        names.retain(|name| plain_name(name));
        names.sort();
        names.dedup();
        names.truncate(LISTED_MOST);
        names
    }

    /// An example's files by their path inside it (`manifest.json`, `backend.js`), sorted; none for a name that is
    /// not one.
    pub fn example_files(&self, name: &str) -> Vec<(String, String)> {
        if !plain_name(name) {
            return Vec::new();
        }
        let mut files = Vec::new();
        match self.installed(&format!("examples/{name}")) {
            Some(folder) => walk(&folder, &folder, &mut files),
            None => {
                let prefix = format!("{FOLDER}/examples/{name}/");
                for path in bundled::embedded_paths(&prefix) {
                    let Some(inside) = path.strip_prefix(&prefix) else { continue };
                    if let Some(text) = bundled::embedded_text(&path).filter(|text| text.len() as u64 <= FILE_MOST) {
                        files.push((inside.to_string(), text));
                    }
                }
            }
        }
        files.retain(|(path, _)| !path.split('/').any(|part| part.is_empty() || part.starts_with('.')));
        files.sort();
        files.truncate(EXAMPLE_FILES_MOST);
        files
    }

    /// What an example shows, from its manifest: «title»: description, on one line.
    pub fn example_about(&self, name: &str) -> Option<String> {
        if !plain_name(name) {
            return None;
        }
        let path = format!("examples/{name}/manifest.json");
        let text = match self.installed(&format!("examples/{name}")) {
            Some(folder) => small_text(&folder.join("manifest.json")),
            None => bundled::embedded_text(&format!("{FOLDER}/{path}")).filter(|text| text.len() as u64 <= FILE_MOST),
        }?;
        let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
        let line = |key: &str, most: usize| {
            let text = manifest.get(key).and_then(serde_json::Value::as_str)?;
            let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect();
            (!line.is_empty()).then_some(line)
        };
        let title = line("title", 60)?;
        Some(match line("description", 200) {
            Some(description) => format!("«{title}»: {description}"),
            None => format!("«{title}»"),
        })
    }

    /// A folder of the installed package, when it has one.
    fn installed(&self, path: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(path)).filter(|folder| folder.is_dir())
    }

    /// The names of the files in a folder of it: the installed package's, else the build's.
    fn names_in(&self, folder: &str) -> Vec<String> {
        match self.installed(folder) {
            Some(found) => std::fs::read_dir(found)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect(),
            None => {
                let prefix = format!("{FOLDER}/{folder}/");
                bundled::embedded_paths(&prefix)
                    .iter()
                    .filter_map(|path| path.strip_prefix(&prefix))
                    .filter(|name| !name.contains('/'))
                    .map(str::to_string)
                    .collect()
            }
        }
    }

    /// A text file of it: the installed package's, else the build's.
    fn text(&self, path: &str) -> Option<String> {
        self.dir.as_ref().and_then(|dir| small_text(&dir.join(path))).or_else(|| {
            bundled::embedded_text(&format!("{FOLDER}/{path}")).filter(|text| text.len() as u64 <= FILE_MOST)
        })
    }
}

/// A file's text when it is a small text file.
fn small_text(file: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > FILE_MOST {
        return None;
    }
    std::fs::read_to_string(file).ok()
}

/// The text files under `at`, by their path inside `root`; links are not followed.
fn walk(root: &Path, at: &Path, files: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    for entry in entries.flatten() {
        if files.len() >= EXAMPLE_FILES_MOST {
            return;
        }
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(root, &path, files),
            Ok(kind) if kind.is_file() => {
                if let (Ok(inside), Some(text)) = (path.strip_prefix(root), small_text(&path)) {
                    files.push((inside.to_string_lossy().replace('\\', "/"), text));
                }
            }
            _ => {}
        }
    }
}

/// The tests, and the build's «Рецепты» as a version on disk for the catalog's (feature `testing`).
#[cfg(any(test, feature = "testing"))]
pub mod tests {
    use super::*;

    /// The build's «Рецепты» written as version `version` into `dir`, its manifest saying so.
    pub fn lay_build(dir: &Path, version: &str) {
        for path in bundled::embedded_paths(&format!("{FOLDER}/")) {
            let inside = path.strip_prefix(&format!("{FOLDER}/")).unwrap();
            let file = dir.join(inside);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            let mut text = bundled::embedded_text(&path).unwrap();
            if inside == "manifest.json" {
                let mut manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
                manifest["version"] = serde_json::json!(version);
                text = manifest.to_string();
            }
            std::fs::write(file, text).unwrap();
        }
    }

    /// The shelf: the newest version on disk that passes the check is read; a broken newer one is passed over, a gone
    /// one falls back to the one below, nothing at all to the build's. The check refuses what is not whole.
    #[test]
    fn the_newest_shelf_that_passes_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let packages = dir.path();
        let at = |version: &str| packages.join(ID).join(version);
        assert!(Recipes::at(packages).dir.is_none(), "nothing there: the build's");
        lay_build(&at("1.0.0"), "1.0.0");
        lay_build(&at("1.1.0"), "1.1.0");
        std::fs::write(at("1.1.0").join("recipes/kitchen.md"), "# Recipe: kitchen\n").unwrap();
        assert!(Recipes::at(packages).ids().contains(&"kitchen".to_string()));
        lay_build(&at("1.2.0"), "1.2.0");
        std::fs::write(at("1.2.0").join("cards.json"), "[{").unwrap();
        assert_eq!(Recipes::at(packages).dir.as_deref(), Some(at("1.1.0").as_path()), "a broken newer one is passed");
        std::fs::remove_dir_all(at("1.1.0")).unwrap();
        let recipes = Recipes::at(packages);
        assert_eq!(recipes.dir.as_deref(), Some(at("1.0.0").as_path()));
        assert!(!recipes.ids().contains(&"kitchen".to_string()));
        std::fs::remove_dir_all(packages.join(ID)).unwrap();
        assert!(Recipes::at(packages).dir.is_none());

        // What the check refuses.
        let refused = |change: &dyn Fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            lay_build(dir.path(), "1.1.0");
            change(dir.path());
            check(dir.path()).unwrap_err()
        };
        let manifest = |dir: &Path, key: &str, value: serde_json::Value| {
            let path = dir.join("manifest.json");
            let mut manifest: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            manifest[key] = value;
            std::fs::write(path, manifest.to_string()).unwrap();
        };
        let fine = tempfile::tempdir().unwrap();
        lay_build(fine.path(), "1.1.0");
        assert_eq!(check(fine.path()), Ok(()));
        assert!(refused(&|dir| manifest(dir, "id", serde_json::json!("p-000000000000"))).contains("names"));
        assert!(refused(&|dir| manifest(dir, "kind", serde_json::json!("theme"))).contains("kind"));
        assert!(refused(&|dir| std::fs::remove_file(dir.join("principles.md")).unwrap()).contains("principles"));
        let card = |dir: &Path| {
            std::fs::write(dir.join("cards.json"), r#"[{"id": "no-such", "title": "Нет"}]"#).unwrap();
        };
        assert!(refused(&card).contains("no recipe"));
        #[cfg(unix)]
        {
            let link = |dir: &Path| std::os::unix::fs::symlink("/etc/hosts", dir.join("recipes/hosts.md")).unwrap();
            assert!(refused(&link).contains("a link"));
        }
    }

    /// The build's «Рецепты» read without an installed package: whatever principles, recipes and examples its folder
    /// has, each recipe by its id; a name with a path in it is none.
    #[test]
    fn the_builds_recipes_read_by_their_names() {
        let recipes = Recipes::built_in();
        for id in recipes.ids() {
            assert!(plain_name(&id), "{id}");
            assert!(recipes.recipe(&id).is_some_and(|text| !text.trim().is_empty()), "{id}");
        }
        for name in recipes.examples() {
            assert!(!recipes.example_files(&name).is_empty(), "{name}");
            assert!(recipes.example_about(&name).is_some(), "{name}: its manifest has a title");
        }
        assert_eq!(recipes.recipe("../principles"), None);
        assert_eq!(recipes.recipe("Tracker"), None);
        assert!(recipes.example_files("../recipes").is_empty());
    }

    /// The cards «Чутьё» `shape` picks a recipe from: each with a recipe to read, «Рабочая панель» among them for a desk.
    #[test]
    fn the_cards_name_recipes_there_are() {
        let recipes = Recipes::built_in();
        let cards = recipes.cards();
        assert!(cards.iter().all(|card| recipes.recipe(&card.id).is_some()));
        let panel = cards.iter().find(|card| card.id == "work-panel").expect("«Рабочая панель»");
        assert!(panel.shapes.iter().any(|shape| shape == "desk") && !panel.good_for.is_empty());
    }

    /// An installed «Рецепты» is read first: its own recipes and examples; a file it lacks comes from the build.
    #[test]
    fn an_installed_package_is_read_first_and_the_build_fills_what_it_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("recipes")).unwrap();
        std::fs::write(root.join("recipes/kitchen.md"), "# Recipe: kitchen\n").unwrap();
        std::fs::write(root.join("recipes/notes.txt"), "not a recipe").unwrap();
        std::fs::create_dir_all(root.join("examples/orders/assets")).unwrap();
        std::fs::write(root.join("examples/orders/manifest.json"), r#"{"title": "Заказы"}"#).unwrap();
        std::fs::write(root.join("examples/orders/assets/a.txt"), "a").unwrap();
        std::fs::create_dir_all(root.join("examples/empty")).unwrap();
        std::fs::write(root.join("principles.md"), "# Own principles\n").unwrap();
        let recipes = Recipes { dir: Some(root.to_path_buf()) };
        assert_eq!(recipes.ids(), ["kitchen"]);
        assert_eq!(recipes.recipe("kitchen").as_deref(), Some("# Recipe: kitchen\n"));
        assert_eq!(recipes.principles().as_deref(), Some("# Own principles\n"));
        assert_eq!(recipes.examples(), ["orders"]);
        let files: Vec<String> = recipes.example_files("orders").into_iter().map(|(path, _)| path).collect();
        assert_eq!(files, ["assets/a.txt", "manifest.json"]);
        assert_eq!(recipes.example_about("orders").as_deref(), Some("«Заказы»"));
        assert_eq!(recipes.example_about("../orders"), None);
        std::fs::write(root.join("principles.md"), "x".repeat(FILE_MOST as usize + 1)).unwrap();
        assert_eq!(recipes.principles(), Recipes::built_in().principles(), "too big: the build's");
    }
}
