//! The app in front: what «Что можно на экране» is checked against before each batch (docs/plans/touch.md, «Права»). On a
//! Mac macOS's own `lsappinfo` tells it without any permission; nothing here reads the screen. And the apps by name, for
//! `open_app`: the app folders first, then Spotlight, which knows a name only in the Mac's own language, then the names
//! the apps themselves carry in every language («Заметки» on an English Mac).
//!
//! On Windows and Linux DuoWave's app says all of it (`TouchPort::front`, `find_app`, `open_app`;
//! crates/duowave-screen).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;

use super::port::by_app;

/// An app as the rules name it: its id on its system (programs.rs), and its name as people see it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct App {
    pub bundle: String,
    pub name: String,
}

/// How long `lsappinfo` may take: it answers in a few milliseconds.
const ASK_FOR: Duration = Duration::from_secs(2);

/// The app in front now; None when the system does not say.
pub async fn front() -> Option<App> {
    if !cfg!(target_os = "macos") {
        return by_app(|port| port.front()).await.flatten();
    }
    let asn = run(LSAPPINFO, &["front"]).await?;
    let asn = asn.trim();
    if asn.is_empty() {
        return None;
    }
    parse(&run(LSAPPINFO, &["info", "-only", "name", "-only", "bundleid", asn]).await?)
}

const LSAPPINFO: &str = "/usr/bin/lsappinfo";
/// Where macOS keeps its own helpers.
const HELPERS: &str = "/System/Library/CoreServices";
/// Where macOS keeps its apps and the person's.
const APP_FOLDERS: [&str; 5] =
    ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", HELPERS];

/// How many apps are asked for their names at once.
const ASKED_AT_ONCE: usize = 8;
/// A name not found reads the apps again when they were read longer ago than this: an app may have come since.
const NAMES_KEPT: Duration = Duration::from_secs(60);

/// The apps by the names they carry in every language, folded; the paths under one name are different apps.
type Names = HashMap<String, Vec<PathBuf>>;
type Table = serde_json::Map<String, serde_json::Value>;

static NAMES: tokio::sync::Mutex<Option<(Instant, Arc<Names>)>> = tokio::sync::Mutex::const_new(None);

fn app_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = APP_FOLDERS.iter().map(PathBuf::from).collect();
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(PathBuf::from(home).join("Applications"));
    }
    folders
}

/// An app of this computer by its name (Mail, Notes, «Заметки») or its id; None when there is none.
pub async fn resolve(name: &str) -> Option<App> {
    let name = name.trim().trim_end_matches(".app").trim();
    if !askable(name) {
        return None;
    }
    if !cfg!(target_os = "macos") {
        let name = name.to_string();
        return by_app(move |port| port.find_app(&name)).await.flatten();
    }
    let folders = app_folders();
    for folder in &folders {
        let path = folder.join(format!("{name}.app"));
        if path.is_dir() {
            if let Some(bundle) = bundle_of(&path).await {
                return Some(App { bundle, name: name.to_string() });
            }
        }
    }
    let query = if bundle_like(name) {
        format!("kMDItemCFBundleIdentifier == \"{name}\"c")
    } else {
        format!(
            "kMDItemContentType == \"com.apple.application-bundle\" && (kMDItemDisplayName == \"{name}\"cd || \
             kMDItemAlternateNames == \"{name}\"cd)"
        )
    };
    let found = run("/usr/bin/mdfind", &[&query]).await.unwrap_or_default();
    let path = match found.lines().map(str::trim).find(|line| line.ends_with(".app")) {
        Some(path) => PathBuf::from(path),
        None if bundle_like(name) => return None,
        None => named(name, &folders).await?,
    };
    let bundle = bundle_of(&path).await?;
    Some(App { bundle, name: name.to_string() })
}

/// The app that carries the name in some language.
async fn named(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    let mut kept = NAMES.lock().await;
    if let Some((read, names)) = kept.as_ref() {
        if names.contains_key(&fold(name)) || read.elapsed() < NAMES_KEPT {
            return only(names, name);
        }
    }
    let names = Arc::new(read_names(folders).await);
    *kept = Some((Instant::now(), names.clone()));
    only(&names, name)
}

/// The one app of the name. A helper of macOS under the same name steps back for the app («Игры»); a name two apps
/// carry says neither: whoever asked chooses.
fn only(names: &Names, name: &str) -> Option<PathBuf> {
    let apps = names.get(&fold(name))?;
    if let [app] = apps.as_slice() {
        return Some(app.clone());
    }
    let mut apps = apps.iter().filter(|app| !app.starts_with(HELPERS));
    apps.next().filter(|_| apps.next().is_none()).cloned()
}

async fn read_names(folders: &[PathBuf]) -> Names {
    let apps: Vec<PathBuf> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "app"))
        .collect();
    let mut read = futures::stream::iter(apps)
        .map(|app| async move {
            let names = names_of(&app).await;
            (app, names)
        })
        .buffered(ASKED_AT_ONCE);
    let mut all = Names::new();
    while let Some((app, names)) = read.next().await {
        for name in names {
            all.entry(name).or_default().push(app.clone());
        }
    }
    all
}

/// An app's names in every language, folded: one table of all of them (`InfoPlist.loctable`, Apple's own apps), or a
/// file in each language's folder (`ru.lproj/InfoPlist.strings`). macOS itself reads them, all in one call: a file it
/// cannot read is left out.
async fn names_of(app: &Path) -> HashSet<String> {
    let resources = app.join("Contents/Resources");
    let languages = std::fs::read_dir(&resources).into_iter().flatten().flatten().map(|entry| entry.path());
    let tables: Vec<PathBuf> = languages
        .filter(|path| path.extension().is_some_and(|kind| kind == "lproj"))
        .map(|folder| folder.join("InfoPlist.strings"))
        .chain([resources.join("InfoPlist.loctable")])
        .filter(|path| path.is_file())
        .collect();
    if tables.is_empty() {
        return HashSet::new();
    }
    let mut read = tokio::process::Command::new("/usr/bin/plutil");
    read.args(["-convert", "json", "-o", "-"]).args(&tables).kill_on_drop(true);
    let Ok(Ok(output)) = tokio::time::timeout(ASK_FOR, read.output()).await else { return HashSet::new() };
    let mut names = HashSet::new();
    for table in serde_json::Deserializer::from_slice(&output.stdout).into_iter::<Table>().map_while(Result::ok) {
        names.extend(names_in(&table));
        names.extend(table.values().filter_map(|language| language.as_object()).flat_map(names_in));
    }
    names
}

fn names_in(table: &Table) -> Vec<String> {
    ["CFBundleDisplayName", "CFBundleName"]
        .iter()
        .filter_map(|key| table.get(*key)?.as_str())
        .map(fold)
        .filter(|name| !name.is_empty())
        .collect()
}

/// A name as it is compared: its case and «ё» do not matter.
fn fold(name: &str) -> String {
    name.trim().to_lowercase().replace('ё', "е")
}

/// Brings the app to the front, starting it when it does not run.
pub async fn open(app: &App) -> Result<(), String> {
    let did_not = || crate::tr!(touch::app_did_not_open, app = app.name);
    if !cfg!(target_os = "macos") {
        let wanted = app.clone();
        let opened = by_app(move |port| port.open_app(&wanted)).await;
        return opened.unwrap_or_else(|| Err("no app".into())).map_err(|why| {
            tracing::warn!(target: "touch", "{} did not open: {why}", app.bundle);
            did_not()
        });
    }
    let opened = tokio::time::timeout(
        Duration::from_secs(15),
        tokio::process::Command::new("/usr/bin/open").args(["-b", &app.bundle]).status(),
    )
    .await;
    match opened {
        Ok(Ok(status)) if status.success() => Ok(()),
        _ => Err(did_not()),
    }
}

/// A name that goes into a query as it is: no quotes, no paths.
fn askable(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 80 && !name.contains(['"', '\\', '\'', '/', '\n', '*'])
}

/// `com.apple.Notes`: two dots, no spaces.
fn bundle_like(name: &str) -> bool {
    name.matches('.').count() >= 2 && valid_bundle(name)
}

fn valid_bundle(bundle: &str) -> bool {
    !bundle.is_empty()
        && bundle.len() <= 255
        && bundle.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}

/// The bundle id in an app's Info.plist.
async fn bundle_of(app: &Path) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    let bundle = run("/usr/bin/plutil", &["-extract", "CFBundleIdentifier", "raw", "-o", "-", plist.to_str()?]).await?;
    let bundle = bundle.trim().to_string();
    valid_bundle(&bundle).then_some(bundle)
}

async fn run(program: &str, args: &[&str]) -> Option<String> {
    let output =
        tokio::time::timeout(ASK_FOR, crate::utils::process::quiet(program).args(args).output()).await.ok()?.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `lsappinfo info -only name -only bundleid` as it prints: `"Заметки" ASN:… (in front)` and `bundleID="…"`.
fn parse(text: &str) -> Option<App> {
    let name = text.lines().next().and_then(|line| {
        let line = line.trim_start();
        let rest = line.strip_prefix('"')?;
        Some(rest[..rest.find('"')?].to_string())
    });
    let bundle = text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("bundleID=\"")?;
        Some(rest[..rest.find('"')?].to_string())
    })?;
    if bundle.is_empty() {
        return None;
    }
    Some(App { name: name.filter(|name| !name.is_empty()).unwrap_or_else(|| bundle.clone()), bundle })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_name_and_the_bundle_as_lsappinfo_prints_them() {
        let printed =
            "\"Заметки\" ASN:0x0-0x9cb9cb: (in front) \n    bundleID=\"com.apple.Notes\"\n    bundle path=[ NULL ] \n";
        assert_eq!(parse(printed), Some(App { bundle: "com.apple.Notes".into(), name: "Заметки".into() }));
    }

    #[test]
    fn an_app_without_a_bundle_is_not_named() {
        let printed = "[ NULL ]  ASN:0x0-0x1: (in front) \n    bundleID=[ NULL ] \n";
        assert_eq!(parse(printed), None);
    }

    #[test]
    fn names_with_quotes_or_paths_never_reach_a_query() {
        assert!(askable("Notes") && askable("Заметки") && askable("Visual Studio Code"));
        for bad in ["", "a\"b", "../x", "x'y", "x\\y", "a*"] {
            assert!(!askable(bad), "{bad}");
        }
        assert!(bundle_like("com.apple.Notes") && !bundle_like("Notes") && !bundle_like("a b.c.d"));
    }

    /// Finding 45 of docs/plans/continuous-talk-b9-fixes.md: «Открой Заметки» on an English Mac.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn an_app_is_found_by_its_name_in_any_language() {
        let folder = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let table = |name: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>ru</key><dict>\
                 <key>CFBundleName</key><string>{name}</string></dict></dict></plist>"
            )
        };
        write("Notes.app/Contents/Resources/InfoPlist.loctable", &table("Заметки"));
        write("Chess.app/Contents/Resources/ru.lproj/InfoPlist.strings", "\"CFBundleDisplayName\" = \"Самолёт\";");
        write("Chess.app/Contents/Resources/xx.lproj/InfoPlist.strings", "{{{");
        write("One.app/Contents/Resources/InfoPlist.loctable", &table("Двойник"));
        write("Two.app/Contents/Resources/InfoPlist.loctable", &table("Двойник"));
        let names = read_names(&[folder.path().to_path_buf()]).await;
        assert_eq!(only(&names, "заметки"), Some(folder.path().join("Notes.app")));
        assert_eq!(only(&names, "Самолет"), Some(folder.path().join("Chess.app")));
        assert_eq!(only(&names, "Двойник"), None, "two apps carry it");
        assert_eq!(only(&names, "Почта"), None);
    }

    /// The real apps of this Mac, by hand: `cargo test -p duowave-pc --features pc the_real_apps -- --ignored`.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore]
    async fn the_real_apps_answer_to_their_names() {
        for (name, bundle) in [
            ("Заметки", "com.apple.Notes"),
            ("Калькулятор", "com.apple.calculator"),
            ("Системные настройки", "com.apple.systempreferences"),
            ("Нотатки", "com.apple.Notes"),
            ("Notes", "com.apple.Notes"),
        ] {
            let began = Instant::now();
            let app = resolve(name).await;
            println!("{name}: {app:?} in {:?}", began.elapsed());
            assert_eq!(app.map(|app| app.bundle).as_deref(), Some(bundle), "{name}");
        }
    }

    #[test]
    fn a_nameless_app_goes_by_its_bundle() {
        let printed = "[ NULL ]  ASN:0x0-0x1: (in front) \n    bundleID=\"com.example.tool\"\n";
        assert_eq!(parse(printed), Some(App { bundle: "com.example.tool".into(), name: "com.example.tool".into() }));
    }
}
