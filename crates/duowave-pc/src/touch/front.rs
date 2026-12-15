//! The app in front of the Mac: what «Что можно на экране» is checked against before each batch (docs/plans/touch.md,
//! «Права»). macOS's own `lsappinfo` tells it without any permission; nothing here reads the screen. And the apps by
//! name, for `open_app`: the app folders first, Spotlight for a name in the person's language («Заметки»).

use std::path::{Path, PathBuf};
use std::time::Duration;

/// An app as the rules name it: its bundle id, and its name as people see it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct App {
    pub bundle: String,
    pub name: String,
}

/// How long `lsappinfo` may take: it answers in a few milliseconds.
const ASK_FOR: Duration = Duration::from_secs(2);

/// The app in front now; None off a Mac, or when macOS does not say.
pub async fn front() -> Option<App> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let asn = run(LSAPPINFO, &["front"]).await?;
    let asn = asn.trim();
    if asn.is_empty() {
        return None;
    }
    parse(&run(LSAPPINFO, &["info", "-only", "name", "-only", "bundleid", asn]).await?)
}

const LSAPPINFO: &str = "/usr/bin/lsappinfo";
/// Where macOS keeps its apps and the person's.
const APP_FOLDERS: [&str; 5] = [
    "/Applications",
    "/Applications/Utilities",
    "/System/Applications",
    "/System/Applications/Utilities",
    "/System/Library/CoreServices",
];

/// An app of this Mac by its name (Mail, Notes, «Заметки») or its bundle id; None when there is none.
pub async fn resolve(name: &str) -> Option<App> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let name = name.trim().trim_end_matches(".app").trim();
    if !askable(name) {
        return None;
    }
    let mut folders: Vec<PathBuf> = APP_FOLDERS.iter().map(PathBuf::from).collect();
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(PathBuf::from(home).join("Applications"));
    }
    for folder in folders {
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
    let found = run("/usr/bin/mdfind", &[&query]).await?;
    let path = found.lines().map(str::trim).find(|line| line.ends_with(".app"))?;
    let bundle = bundle_of(Path::new(path)).await?;
    Some(App { bundle, name: name.to_string() })
}

/// Brings the app to the front, starting it when it does not run.
pub async fn open(app: &App) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err(crate::tr!("Открывать приложения может только Mac."));
    }
    let opened = tokio::time::timeout(
        Duration::from_secs(15),
        tokio::process::Command::new("/usr/bin/open").args(["-b", &app.bundle]).status(),
    )
    .await;
    match opened {
        Ok(Ok(status)) if status.success() => Ok(()),
        _ => Err(crate::tr!("macOS не открыл «{app}».", app = app.name)),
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
        tokio::time::timeout(ASK_FOR, tokio::process::Command::new(program).args(args).output()).await.ok()?.ok()?;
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

    #[test]
    fn a_nameless_app_goes_by_its_bundle() {
        let printed = "[ NULL ]  ASN:0x0-0x1: (in front) \n    bundleID=\"com.example.tool\"\n";
        assert_eq!(parse(printed), Some(App { bundle: "com.example.tool".into(), name: "com.example.tool".into() }));
    }
}
